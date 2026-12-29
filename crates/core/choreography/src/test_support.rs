//! Shared fixtures for the unit tests of this crate.

use core::time::Duration;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use body::{Confidence, Keypoint, Landmark, Pose, Position};

use crate::{
    AnalysisKey, AnalysisProfile, Cancellation, CandidateJoining, Cast, ChoreographyStore,
    ChoreographyStoreError, CommunityEntry, CommunityPage, CommunityQuery, FrameRate, PersonTrack,
    Shared, SharedAnalyses, SharedAnalysesError, SharedAnalysis, StoredCasts, Timestamp, TrackId,
    VideoInfo, VideoSourceId, VideoThumbnail, VideoTitle, VideoUrl,
};

/// A frame rate, for values known to be valid.
pub fn rate(frames_per_second: f64) -> FrameRate {
    FrameRate::new(frames_per_second).unwrap()
}

/// A video of whole seconds at 25 fps.
pub fn video_of_secs(seconds: u64) -> VideoInfo {
    VideoInfo::new(Duration::from_secs(seconds), rate(25.0))
}

/// The confidence threshold used by the fixtures.
pub fn threshold() -> Confidence {
    Confidence::new(0.5).unwrap()
}

/// Where each landmark of a standing person sits, as a share of the person's height, from the
/// top of the head and from the body's vertical centre line.
fn standing_offset(landmark: Landmark) -> (f32, f32) {
    match landmark {
        Landmark::Nose => (0.0, 0.05),
        Landmark::LeftEye => (0.02, 0.03),
        Landmark::RightEye => (-0.02, 0.03),
        Landmark::LeftEar => (0.04, 0.04),
        Landmark::RightEar => (-0.04, 0.04),
        Landmark::LeftShoulder => (0.12, 0.2),
        Landmark::RightShoulder => (-0.12, 0.2),
        Landmark::LeftElbow => (0.15, 0.35),
        Landmark::RightElbow => (-0.15, 0.35),
        Landmark::LeftWrist => (0.16, 0.5),
        Landmark::RightWrist => (-0.16, 0.5),
        Landmark::LeftHip => (0.08, 0.5),
        Landmark::RightHip => (-0.08, 0.5),
        Landmark::LeftKnee => (0.08, 0.75),
        Landmark::RightKnee => (-0.08, 0.75),
        Landmark::LeftAnkle => (0.08, 1.0),
        Landmark::RightAnkle => (-0.08, 1.0),
    }
}

/// A standing person centred at `x`, `height` tall from y = 0, with every keypoint reliable.
pub fn pose_at(x: f32, height: f32) -> Pose {
    pose_with_confidence(x, height, 0.9)
}

/// A standing person centred at `x`, `height` tall, with every keypoint at `confidence`.
pub fn pose_with_confidence(x: f32, height: f32, confidence: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let (dx, dy) = standing_offset(landmark);
        Keypoint::new(
            Position::new(x + dx * height, dy * height).unwrap(),
            Confidence::new(confidence).unwrap(),
        )
    })
}

/// A merged pose of the two dancers standing at `left` and `right`, both 0.8 tall: most
/// keypoints on the dancer at `left`, the right wrist and ankle on the far side of the one at
/// `right`, every keypoint at `confidence`, and the eyes and ears not found.
pub fn merged_pose(left: f32, right: f32, confidence: f32) -> Pose {
    let on_left = pose_with_confidence(left, 0.8, confidence);
    let on_right = pose_with_confidence(right, 0.8, confidence);
    Pose::from_fn(|landmark| match landmark {
        Landmark::RightWrist | Landmark::RightAnkle => on_right.keypoint(landmark.mirrored()),
        Landmark::LeftEye | Landmark::RightEye | Landmark::LeftEar | Landmark::RightEar => {
            Keypoint::new(on_left.keypoint(landmark).position(), Confidence::ZERO)
        }
        _ => on_left.keypoint(landmark),
    })
}

/// `pose` with only the landmarks `keep` reliable.
pub fn only(pose: &Pose, keep: &[Landmark]) -> Pose {
    Pose::from_fn(|landmark| {
        let keypoint = pose.keypoint(landmark);
        if keep.contains(&landmark) {
            keypoint
        } else {
            Keypoint::new(keypoint.position(), Confidence::ZERO)
        }
    })
}

/// The landmarks of a weak copy of a person: the upper body and the knees, without the wrists
/// and ankles.
pub const WEAK_COPY_LANDMARKS: [Landmark; 13] = [
    Landmark::Nose,
    Landmark::LeftEye,
    Landmark::RightEye,
    Landmark::LeftEar,
    Landmark::RightEar,
    Landmark::LeftShoulder,
    Landmark::RightShoulder,
    Landmark::LeftElbow,
    Landmark::RightElbow,
    Landmark::LeftHip,
    Landmark::RightHip,
    Landmark::LeftKnee,
    Landmark::RightKnee,
];

/// `pose` moved down by `dy`.
pub fn lowered(pose: &Pose, dy: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let keypoint = pose.keypoint(landmark);
        let position = keypoint.position();
        Keypoint::new(
            Position::new(position.x(), position.y() + dy).unwrap(),
            keypoint.confidence(),
        )
    })
}

/// A weak copy of the dancer standing at `x`, 0.8 tall, as the pose estimator reports beside
/// them: 13 landmarks, 0.1 lower, about 0.14 body sizes away and inside the dancer's body box.
pub fn weak_copy(x: f32) -> Pose {
    only(&lowered(&pose_at(x, 0.8), 0.1), &WEAK_COPY_LANDMARKS)
}

/// A video title, for texts known to be valid.
pub fn title(text: &str) -> VideoTitle {
    VideoTitle::new(text).unwrap()
}

/// The video source id of the group of kids dancing, a youtube.com video.
pub fn youtube() -> VideoSourceId {
    VideoSourceId::from_url(
        &VideoUrl::parse("https://www.youtube.com/watch?v=cK-nxKOJUY8").unwrap(),
    )
}

/// The timeline of a 1 s video sampled at 10 fps.
fn one_second_timeline() -> Vec<Timestamp> {
    (0..10)
        .map(|index| Timestamp::from_millis(index * 100))
        .collect()
}

/// The track `id` of someone standing at `x`, 0.8 tall, at the samples `samples` of a 1 s
/// timeline at 10 fps.
fn standing(id: u32, x: f32, samples: core::ops::Range<usize>) -> PersonTrack {
    let timeline = one_second_timeline();
    PersonTrack::new(
        TrackId::new(id),
        timeline[samples]
            .iter()
            .map(|&at| (at, pose_at(x, 0.8)))
            .collect(),
    )
    .unwrap()
}

/// A cast as choreography extraction makes it of a 1 s video at 10 fps titled "Kids group
/// dance": someone at 0.5 (track 0, proposed) and someone at 1.3 (track 1), no choice of the
/// teacher.
pub fn extracted_cast() -> Cast {
    Cast::new(
        video_of_secs(1),
        rate(10.0),
        one_second_timeline(),
        vec![standing(0, 0.5, 0..10), standing(1, 1.3, 0..10)],
    )
    .unwrap()
    .with_video_title(Some(title("Kids group dance")))
}

/// A cast as choreography extraction makes it of a 1 s video at 10 fps: someone at 0.5 in the
/// first half (track 0) and again in the second (track 2), someone at 1.3 throughout (track 1),
/// the two parts at 0.5 joined automatically by re-linking, the proposed candidate the
/// reference dancer.
pub fn three_people_relinked() -> Cast {
    let parted = Cast::new(
        video_of_secs(1),
        rate(10.0),
        one_second_timeline(),
        vec![
            standing(0, 0.5, 0..5),
            standing(1, 1.3, 0..10),
            standing(2, 0.5, 5..10),
        ],
    )
    .unwrap()
    .with_video_title(Some(title("Kids group dance")));
    let mut relinked = CandidateJoining::new(threshold())
        .remake_joins(parted, &[(vec![TrackId::new(0), TrackId::new(2)], true)]);
    relinked
        .choose_reference_dancer(relinked.proposed().id())
        .unwrap();
    relinked
}

/// A fake choreography store in memory, that can be told to fail.
#[derive(Default)]
pub struct FakeStore {
    /// The stored casts.
    pub entries: RefCell<HashMap<VideoSourceId, Cast>>,
    /// The stored video thumbnails.
    pub thumbnails: RefCell<HashMap<VideoSourceId, VideoThumbnail>>,
    /// The failure of every load, if any.
    pub load_error: Option<ChoreographyStoreError>,
    /// The failure of every save, if any.
    pub save_error: Option<ChoreographyStoreError>,
    /// How many saves were asked for, failed or not.
    pub saves: Cell<usize>,
}

impl ChoreographyStore for FakeStore {
    fn load(&self, source: &VideoSourceId) -> Result<Option<Cast>, ChoreographyStoreError> {
        if let Some(error) = &self.load_error {
            return Err(error.clone());
        }
        Ok(self.entries.borrow().get(source).cloned())
    }

    fn save(&self, source: &VideoSourceId, cast: &Cast) -> Result<(), ChoreographyStoreError> {
        self.saves.set(self.saves.get() + 1);
        if let Some(error) = &self.save_error {
            return Err(error.clone());
        }
        self.entries
            .borrow_mut()
            .insert(source.clone(), cast.clone());
        Ok(())
    }

    fn list(&self) -> Result<StoredCasts, ChoreographyStoreError> {
        let casts = self
            .entries
            .borrow()
            .iter()
            .map(|(source, cast)| (source.clone(), cast.clone()))
            .collect();
        Ok(StoredCasts::new(casts, Vec::new()))
    }

    fn delete(&self, source: &VideoSourceId) -> Result<(), ChoreographyStoreError> {
        self.entries.borrow_mut().remove(source);
        self.thumbnails.borrow_mut().remove(source);
        Ok(())
    }

    fn save_thumbnail(
        &self,
        source: &VideoSourceId,
        thumbnail: &VideoThumbnail,
    ) -> Result<(), ChoreographyStoreError> {
        self.thumbnails
            .borrow_mut()
            .insert(source.clone(), thumbnail.clone());
        Ok(())
    }

    fn load_thumbnail(
        &self,
        source: &VideoSourceId,
    ) -> Result<Option<VideoThumbnail>, ChoreographyStoreError> {
        Ok(self.thumbnails.borrow().get(source).cloned())
    }
}

/// A fake colleagues' server in memory, that can be told to fail, and counts what it is asked.
#[derive(Default)]
pub struct FakeSharedAnalyses {
    /// The shared analyses, by analysis key.
    pub analyses: RefCell<HashMap<AnalysisKey, SharedAnalysis>>,
    /// The community library it lists, in its order, whatever the profile.
    pub community: Vec<CommunityEntry>,
    /// The failure of every request, if any.
    pub failure: Option<SharedAnalysesError>,
    /// How many analyses were looked up.
    pub finds: Cell<usize>,
    /// How many analyses were offered.
    pub shares: Cell<usize>,
    /// How many pages were asked for.
    pub browses: Cell<usize>,
}

impl FakeSharedAnalyses {
    /// A server that fails every request with `failure`.
    pub fn failing(failure: SharedAnalysesError) -> Self {
        Self {
            failure: Some(failure),
            ..Self::default()
        }
    }

    /// A server holding `analysis` under `key`, whatever its own key.
    pub fn holding(key: AnalysisKey, analysis: SharedAnalysis) -> Self {
        let server = Self::default();
        server.analyses.borrow_mut().insert(key, analysis);
        server
    }

    fn fail(&self) -> Result<(), SharedAnalysesError> {
        self.failure.clone().map_or(Ok(()), Err)
    }
}

impl SharedAnalyses for FakeSharedAnalyses {
    fn find(
        &self,
        key: &AnalysisKey,
        _cancellation: &Cancellation,
    ) -> Result<Option<SharedAnalysis>, SharedAnalysesError> {
        self.finds.set(self.finds.get() + 1);
        self.fail()?;
        Ok(self.analyses.borrow().get(key).cloned())
    }

    fn share(&self, analysis: &SharedAnalysis) -> Result<Shared, SharedAnalysesError> {
        self.shares.set(self.shares.get() + 1);
        self.fail()?;
        let mut stored = self.analyses.borrow_mut();
        if stored.contains_key(&analysis.key()) {
            return Ok(Shared::AlreadyThere);
        }
        stored.insert(analysis.key(), analysis.clone());
        Ok(Shared::Stored)
    }

    fn browse(
        &self,
        _profile: &AnalysisProfile,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, SharedAnalysesError> {
        self.browses.set(self.browses.get() + 1);
        self.fail()?;
        let found: Vec<&CommunityEntry> = self
            .community
            .iter()
            .filter(|entry| {
                query
                    .search()
                    .is_none_or(|search| search.matches(entry.title()))
            })
            .collect();
        let page = found
            .iter()
            .skip(usize::try_from(query.offset()).unwrap())
            .take(query.per_page() as usize)
            .map(|&entry| entry.clone())
            .collect();
        CommunityPage::new(query.page(), query.per_page(), found.len() as u64, page)
            .map_err(|error| SharedAnalysesError::Invalid(error.to_string()))
    }
}
