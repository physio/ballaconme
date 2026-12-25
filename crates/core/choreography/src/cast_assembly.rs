//! Cast assembly: the part of choreography extraction after pose estimation, which turns what
//! was observed in the sampled frames of a reference video into its cast.

use body::{Confidence, Pose};

use crate::{
    CameraCuts, CandidateJoin, CandidateRanking, Cast, CastError, ClothingSample,
    ClothingSignature, CutDetection, CutLimits, ExtractionError, FrameHistogram, FrameRate,
    PersonTrack, PersonTracker, RelinkLimits, Timestamp, TrackId, TrackRelinking, TrackStitching,
    VideoInfo,
};

/// A person found in a sampled frame: their pose, and their clothing sample when it could be
/// read.
#[derive(Debug, Clone, PartialEq)]
pub struct ObservedPerson {
    pose: Pose,
    clothing: Option<ClothingSample>,
}

impl ObservedPerson {
    /// The person of pose `pose` and clothing sample `clothing`.
    #[must_use]
    pub const fn new(pose: Pose, clothing: Option<ClothingSample>) -> Self {
        Self { pose, clothing }
    }

    /// The pose.
    #[must_use]
    pub const fn pose(&self) -> &Pose {
        &self.pose
    }

    /// The clothing sample, if it could be read.
    #[must_use]
    pub const fn clothing(&self) -> Option<ClothingSample> {
        self.clothing
    }
}

/// What choreography extraction keeps of a sampled frame of a reference video: its timestamp,
/// the people found in it, and its frame histogram when it could be read. Never the frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ObservedFrame {
    timestamp: Timestamp,
    people: Vec<ObservedPerson>,
    histogram: Option<FrameHistogram>,
}

impl ObservedFrame {
    /// The frame sampled at `timestamp`, with `people` found in it and its frame histogram
    /// `histogram`.
    #[must_use]
    pub const fn new(
        timestamp: Timestamp,
        people: Vec<ObservedPerson>,
        histogram: Option<FrameHistogram>,
    ) -> Self {
        Self {
            timestamp,
            people,
            histogram,
        }
    }

    /// When the frame was sampled.
    #[must_use]
    pub const fn timestamp(&self) -> Timestamp {
        self.timestamp
    }

    /// The people found in the frame.
    #[must_use]
    pub fn people(&self) -> &[ObservedPerson] {
        &self.people
    }

    /// The frame histogram, if it could be read.
    #[must_use]
    pub const fn histogram(&self) -> Option<&FrameHistogram> {
        self.histogram.as_ref()
    }
}

/// Turns the observed frames of a reference video into its cast: cut detection, person
/// tracking (every track ending at a camera cut), track stitching (never across a camera cut),
/// the clothing signature of each person track, re-linking across the camera cuts into
/// automatic joins, and candidate ranking. The cast keeps the camera cuts and the clothing
/// signatures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CastAssembly {
    threshold: Confidence,
    sampling_rate: FrameRate,
    cut_detection: CutDetection,
    relinking: TrackRelinking,
}

impl CastAssembly {
    /// Assembly of frames sampled at `sampling_rate`, trusting only keypoints reliable under the
    /// pose model's `threshold`, with the default cut and relink limits.
    #[must_use]
    pub const fn new(threshold: Confidence, sampling_rate: FrameRate) -> Self {
        Self {
            threshold,
            sampling_rate,
            cut_detection: CutDetection::new(CutLimits::DEFAULT),
            relinking: TrackRelinking::new(RelinkLimits::DEFAULT),
        }
    }

    /// The same assembly, finding camera cuts by `limits`.
    #[must_use]
    pub const fn with_cut_limits(mut self, limits: CutLimits) -> Self {
        self.cut_detection = CutDetection::new(limits);
        self
    }

    /// The same assembly, re-linking by `limits`.
    #[must_use]
    pub const fn with_relink_limits(mut self, limits: RelinkLimits) -> Self {
        self.relinking = TrackRelinking::new(limits);
        self
    }

    /// The cast of `video` from `frames`, its sampled frames in strictly increasing timestamp
    /// order.
    ///
    /// # Errors
    ///
    /// - [`ExtractionError::EmptyVideo`] without frames;
    /// - [`ExtractionError::InconsistentFrames`] when the frames are out of order or beyond the
    ///   end of the video;
    /// - [`ExtractionError::NoDancerFound`] when nobody could be the reference dancer.
    pub fn assemble(
        &self,
        video: VideoInfo,
        frames: Vec<ObservedFrame>,
    ) -> Result<Cast, ExtractionError> {
        if frames.is_empty() {
            return Err(ExtractionError::EmptyVideo);
        }
        let histograms: Vec<(Timestamp, Option<FrameHistogram>)> = frames
            .iter()
            .map(|frame| (frame.timestamp, frame.histogram.clone()))
            .collect();
        let cuts = self.cut_detection.detect(&histograms);
        drop(histograms);

        let mut tracker = PersonTracker::new(video, self.threshold);
        let mut samples = ClothingSamples::default();
        for frame in frames {
            if cuts.is_cut(frame.timestamp) {
                tracker.cut();
            }
            let mut poses = Vec::with_capacity(frame.people.len());
            let mut dressed = Vec::new();
            for person in frame.people {
                if let Some(clothing) = person.clothing {
                    dressed.push((person.pose.clone(), clothing));
                }
                poses.push(person.pose);
            }
            tracker
                .track(frame.timestamp, poses)
                .map_err(ExtractionError::InconsistentFrames)?;
            samples.push(frame.timestamp, dressed);
        }
        let (timeline, tracks) = tracker.finish();
        let tracks = TrackStitching::new(self.threshold)
            .stitch_between_cuts(tracks, &cuts)
            .into_tracks();
        let signatures: Vec<(TrackId, ClothingSignature)> = tracks
            .iter()
            .filter_map(|track| Some((track.id(), samples.signature_of(track)?)))
            .collect();
        let (tracks, joins) = self.relinked(tracks, &signatures, &cuts);
        let candidates = CandidateRanking::new(self.threshold).rank(tracks, self.sampling_rate);
        let joins: Vec<CandidateJoin> = joins
            .into_iter()
            .filter(|join| candidates.iter().any(|track| track.id() == join.id()))
            .collect();
        let cast = Cast::new(video, self.sampling_rate, timeline, candidates)
            .and_then(|cast| cast.with_joins(joins))
            .map_err(|error| match error {
                CastError::NoCandidate => ExtractionError::NoDancerFound,
                other => ExtractionError::InvalidCast(other),
            })?;
        Ok(cast
            .with_camera_cuts(cuts)
            .with_clothing_signatures(signatures))
    }

    /// `tracks` with those re-linked across `cuts` joined into automatic joins: the tracks, the
    /// joined ones in place of their parts, and the joins.
    fn relinked(
        &self,
        tracks: Vec<PersonTrack>,
        signatures: &[(TrackId, ClothingSignature)],
        cuts: &CameraCuts,
    ) -> (Vec<PersonTrack>, Vec<CandidateJoin>) {
        let signature = |id: TrackId| {
            signatures
                .iter()
                .find(|(own, _)| *own == id)
                .map(|(_, signature)| *signature)
        };
        let groups = self.relinking.relink(&tracks, signature, cuts);
        let mut tracks: Vec<Option<PersonTrack>> = tracks.into_iter().map(Some).collect();
        let mut joins = Vec::with_capacity(groups.len());
        for group in groups {
            let parts: Vec<PersonTrack> = tracks
                .iter_mut()
                .filter(|slot| {
                    slot.as_ref()
                        .is_some_and(|track| group.contains(&track.id()))
                })
                .filter_map(Option::take)
                .collect();
            match CandidateJoin::automatic(parts) {
                Ok(join) => joins.push(join),
                Err(_) => unreachable!("re-linking gives groups of two distinct tracks or more"),
            }
        }
        let mut tracks: Vec<PersonTrack> = tracks.into_iter().flatten().collect();
        tracks.extend(joins.iter().map(|join| join.joined_track(self.threshold)));
        (tracks, joins)
    }
}

/// The clothing samples of the people found in each sampled frame, with their poses.
#[derive(Debug, Default)]
struct ClothingSamples {
    frames: Vec<(Timestamp, Vec<(Pose, ClothingSample)>)>,
}

impl ClothingSamples {
    fn push(&mut self, timestamp: Timestamp, sampled: Vec<(Pose, ClothingSample)>) {
        if !sampled.is_empty() {
            self.frames.push((timestamp, sampled));
        }
    }

    /// The clothing signature of `track`: of the samples of the people whose poses it holds.
    fn signature_of(&self, track: &PersonTrack) -> Option<ClothingSignature> {
        let samples: Vec<ClothingSample> = track
            .poses()
            .iter()
            .filter_map(|(at, pose)| {
                let index = self
                    .frames
                    .binary_search_by_key(at, |(timestamp, _)| *timestamp)
                    .ok()?;
                self.frames[index]
                    .1
                    .iter()
                    .find(|(sampled, _)| sampled == pose)
                    .map(|(_, sample)| *sample)
            })
            .collect();
        ClothingSignature::of_samples(&samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, rate, threshold, video_of_secs};
    use crate::{ChoreographyError, ClothingColour};
    use core::time::Duration;

    const YELLOW: [u8; 3] = [250, 230, 150];
    const WHITE: [u8; 3] = [240, 240, 240];
    const JEANS: [u8; 3] = [70, 100, 140];
    const RED: [u8; 3] = [180, 40, 40];
    const ORANGE: [u8; 3] = [190, 90, 40];

    fn at(index: u64) -> Timestamp {
        Timestamp::from_millis(index * 100)
    }

    fn assembly() -> CastAssembly {
        CastAssembly::new(threshold(), rate(10.0))
    }

    /// A shot showing only colour bin `bin`.
    fn shot(bin: usize) -> Option<FrameHistogram> {
        let mut counts = [0; FrameHistogram::BINS];
        counts[bin] = 1;
        FrameHistogram::from_counts(&counts).ok()
    }

    fn dressed(torso: [u8; 3], legs: Option<[u8; 3]>) -> Option<ClothingSample> {
        ClothingSample::new(
            Some(ClothingColour::of_pixel(torso)),
            legs.map(ClothingColour::of_pixel),
        )
    }

    fn person(x: f32, height: f32, clothing: Option<ClothingSample>) -> ObservedPerson {
        ObservedPerson::new(pose_at(x, height), clothing)
    }

    /// 30 s of a music video, 10 s per shot: a wide shot of a woman in yellow and orange and
    /// two children in white (one in jeans, one in red trousers), a close-up of the woman at
    /// the place of a child, and the wide shot again with everyone elsewhere.
    fn music_video() -> Vec<ObservedFrame> {
        (0..300)
            .map(|index| {
                let woman = dressed(YELLOW, Some(ORANGE));
                let jeans = dressed(WHITE, Some(JEANS));
                let red = dressed(WHITE, Some(RED));
                match index / 100 {
                    0 => ObservedFrame::new(
                        at(index),
                        vec![
                            person(0.9, 0.35, woman),
                            person(0.4, 0.3, jeans),
                            person(1.4, 0.3, red),
                        ],
                        shot(1),
                    ),
                    1 => ObservedFrame::new(
                        at(index),
                        vec![person(0.4, 0.6, dressed(YELLOW, None))],
                        shot(2),
                    ),
                    _ => ObservedFrame::new(
                        at(index),
                        vec![
                            person(0.5, 0.35, woman),
                            person(1.0, 0.3, red),
                            person(1.5, 0.3, jeans),
                        ],
                        shot(1),
                    ),
                }
            })
            .collect()
    }

    fn ids(tracks: &[PersonTrack]) -> Vec<u32> {
        tracks.iter().map(|track| track.id().value()).collect()
    }

    #[test]
    fn finds_the_cuts_and_relinks_each_person_across_them() {
        let cast = assembly()
            .assemble(video_of_secs(30), music_video())
            .unwrap();
        assert_eq!(cast.camera_cuts().timestamps(), &[at(100), at(200)]);
        assert_eq!(cast.candidates().len(), 3, "{:?}", ids(cast.candidates()));
        let woman = cast.proposed();
        assert_eq!(woman.pose_count(), 300, "seen in every shot");
        let join = cast.join_of(woman.id()).unwrap();
        assert!(join.is_automatic());
        assert_eq!(join.parts().len(), 3);
        for child in &cast.candidates()[1..] {
            assert_eq!(child.pose_count(), 200);
            assert_eq!(cast.join_of(child.id()).unwrap().parts().len(), 2);
        }
        assert_eq!(cast.clothing_signatures().len(), 7, "one for each part");
        let signature = cast.clothing_signature(woman.id()).unwrap();
        assert_eq!(signature.torso().unwrap().samples(), 300);
        assert_eq!(signature.legs().unwrap().samples(), 200);
    }

    #[test]
    fn never_follows_someone_across_a_cut_into_someone_else() {
        // The close-up of the woman stands where the child in jeans stood: without the cut,
        // the child's track would go on with her.
        let cast = assembly()
            .assemble(video_of_secs(30), music_video())
            .unwrap();
        let child = cast
            .candidates()
            .iter()
            .find(|track| {
                track
                    .pose_at(at(0))
                    .is_some_and(|pose| pose == &pose_at(0.4, 0.3))
            })
            .unwrap();
        assert!(child.pose_at(at(150)).is_none());
        assert_eq!(child.pose_at(at(250)), Some(&pose_at(1.5, 0.3)));
    }

    #[test]
    fn keeps_everyone_apart_without_clothing_samples() {
        let frames = music_video()
            .into_iter()
            .map(|frame| {
                let people = frame
                    .people()
                    .iter()
                    .map(|person| ObservedPerson::new(person.pose().clone(), None))
                    .collect();
                ObservedFrame::new(frame.timestamp(), people, frame.histogram().cloned())
            })
            .collect();
        let cast = assembly().assemble(video_of_secs(30), frames).unwrap();
        assert_eq!(cast.camera_cuts().len(), 2);
        assert_eq!(cast.joins().len(), 0);
        assert_eq!(cast.clothing_signatures().len(), 0);
        assert_eq!(cast.candidates().len(), 6, "at most the maximum candidates");
    }

    #[test]
    fn finds_no_cut_and_relinks_nothing_without_histograms() {
        let frames: Vec<ObservedFrame> = (0..50)
            .map(|index| {
                ObservedFrame::new(
                    at(index),
                    vec![person(0.5, 0.5, dressed(WHITE, Some(JEANS)))],
                    None,
                )
            })
            .collect();
        let cast = assembly().assemble(video_of_secs(5), frames).unwrap();
        assert_eq!(cast.camera_cuts().len(), 0);
        assert_eq!(cast.joins().len(), 0);
        assert_eq!(cast.candidates().len(), 1);
        assert_eq!(cast.clothing_signatures().len(), 1);
    }

    #[test]
    fn does_not_relink_two_children_dressed_alike() {
        let uniform = dressed(WHITE, Some(JEANS));
        let frames: Vec<ObservedFrame> = (0..200)
            .map(|index| {
                let people = if index < 100 {
                    vec![person(0.4, 0.3, uniform), person(1.4, 0.3, uniform)]
                } else {
                    vec![person(0.9, 0.6, uniform)]
                };
                ObservedFrame::new(at(index), people, shot(if index < 100 { 1 } else { 2 }))
            })
            .collect();
        let cast = assembly().assemble(video_of_secs(20), frames).unwrap();
        assert_eq!(cast.camera_cuts().timestamps(), &[at(100)]);
        assert_eq!(cast.joins().len(), 0);
        assert_eq!(cast.candidates().len(), 3);
    }

    #[test]
    fn refuses_no_frames_frames_out_of_order_and_nobody() {
        assert_eq!(
            assembly().assemble(video_of_secs(1), Vec::new()),
            Err(ExtractionError::EmptyVideo)
        );
        let frame = |index| ObservedFrame::new(at(index), vec![person(0.5, 0.5, None)], None);
        assert!(matches!(
            assembly().assemble(video_of_secs(1), vec![frame(2), frame(1)]),
            Err(ExtractionError::InconsistentFrames(
                ChoreographyError::NotIncreasing { .. }
            ))
        ));
        let nobody = vec![ObservedFrame::new(at(0), Vec::new(), shot(1))];
        assert_eq!(
            assembly().assemble(video_of_secs(1), nobody),
            Err(ExtractionError::NoDancerFound)
        );
    }

    #[test]
    fn follows_the_cut_and_relink_limits_it_is_given() {
        let strict = assembly()
            .with_cut_limits(CutLimits::new(1.0, 1.0, Duration::ZERO).unwrap())
            .with_relink_limits(RelinkLimits::new(0.0, 0.0, 1000).unwrap());
        let cast = strict.assemble(video_of_secs(30), music_video()).unwrap();
        // The shots change completely: still cuts, but no part is seen often enough to compare.
        assert_eq!(cast.camera_cuts().len(), 2);
        assert_eq!(cast.joins().len(), 0);
    }

    #[test]
    fn tells_what_was_observed() {
        let sample = dressed(WHITE, None);
        let observed = person(0.5, 0.5, sample);
        assert_eq!(observed.pose(), &pose_at(0.5, 0.5));
        assert_eq!(observed.clothing(), sample);
        let frame = ObservedFrame::new(at(3), vec![observed.clone()], shot(1));
        assert_eq!(frame.timestamp(), at(3));
        assert_eq!(frame.people(), &[observed]);
        assert_eq!(frame.histogram(), shot(1).as_ref());
    }
}
