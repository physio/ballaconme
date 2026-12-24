//! Candidate ranking: which person tracks could be the reference dancer, best first.

use core::time::Duration;

use body::{BodyBox, Confidence, Landmark};

use crate::{FrameRate, PersonTrack};

/// What candidate ranking measures on a person track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CandidateAssessment {
    screen_time: Duration,
    body_size: f32,
    pose_variety: f32,
    score: f32,
}

impl CandidateAssessment {
    /// How long the person is on screen.
    #[must_use]
    pub const fn screen_time(self) -> Duration {
        self.screen_time
    }

    /// The median body size of the person's poses, in normalized image units.
    #[must_use]
    pub const fn body_size(self) -> f32 {
        self.body_size
    }

    /// How much the person's pose changes along the track, in body sizes.
    #[must_use]
    pub const fn pose_variety(self) -> f32 {
        self.pose_variety
    }

    /// The candidate score: higher ranks first.
    #[must_use]
    pub const fn score(self) -> f32 {
        self.score
    }
}

/// Ranks the person tracks of a reference video as candidates for the reference dancer, best
/// first, and drops those that cannot be the reference dancer.
///
/// A track is a **candidate** when the person is on screen for at least the **minimum screen
/// time** (2 s) and their median body size is at least the **minimum body size** (0.08 of the
/// frame height): shorter or tinier tracks are passers-by, the audience or false detections, and
/// keeping them would only cost memory and disk. At most the **maximum candidates** (6) best
/// are kept. When no track qualifies, the best one is kept anyway, so that a very short video
/// still has a reference dancer.
///
/// The **candidate score** is the screen time in seconds, times the median body size, times
/// the **activity**: the pose variety over the **full variety** (0.05 body sizes), between 0.05
/// and 1. The dancer on screen the longest, the largest and moving the most ranks first; a
/// static, poster-like figure, whose pose never changes, ranks low however large it is. Ties go
/// to the person who appeared first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CandidateRanking {
    threshold: Confidence,
    min_screen_time: Duration,
    min_body_size: f32,
    max_candidates: usize,
}

impl CandidateRanking {
    /// The minimum screen time used by default.
    pub const DEFAULT_MIN_SCREEN_TIME: Duration = Duration::from_secs(2);
    /// The minimum body size used by default, in normalized image units.
    pub const DEFAULT_MIN_BODY_SIZE: f32 = 0.08;
    /// The maximum candidates kept by default.
    pub const DEFAULT_MAX_CANDIDATES: usize = 6;
    /// The pose variety, in body sizes, from which a person counts as fully active.
    pub const FULL_VARIETY: f32 = 0.05;
    /// The activity of a person whose pose never changes: low, but not zero, so that among
    /// static figures the larger and longer seen still rank first.
    pub const MIN_ACTIVITY: f32 = 0.05;

    /// The ranking with the default settings, trusting only keypoints reliable under the pose
    /// model's `threshold`.
    #[must_use]
    pub const fn new(threshold: Confidence) -> Self {
        Self {
            threshold,
            min_screen_time: Self::DEFAULT_MIN_SCREEN_TIME,
            min_body_size: Self::DEFAULT_MIN_BODY_SIZE,
            max_candidates: Self::DEFAULT_MAX_CANDIDATES,
        }
    }

    /// The same ranking, keeping at most `count` candidates, at least one.
    #[must_use]
    pub fn with_max_candidates(mut self, count: usize) -> Self {
        self.max_candidates = count.max(1);
        self
    }

    /// The most candidates kept.
    #[must_use]
    pub const fn max_candidates(self) -> usize {
        self.max_candidates
    }

    /// The candidates among `tracks`, sampled at `sampling_rate`, best first. Empty only when
    /// `tracks` is.
    #[must_use]
    pub fn rank(self, tracks: Vec<PersonTrack>, sampling_rate: FrameRate) -> Vec<PersonTrack> {
        let assessed = self.assessed_in_order(tracks, sampling_rate);
        let qualifies = |assessment: &CandidateAssessment| {
            assessment.screen_time() >= self.min_screen_time
                && assessment.body_size() >= self.min_body_size
        };
        let any_qualifies = assessed.iter().any(|(assessment, _)| qualifies(assessment));
        assessed
            .into_iter()
            .enumerate()
            .filter(|(rank, (assessment, _))| {
                if any_qualifies {
                    qualifies(assessment)
                } else {
                    *rank == 0
                }
            })
            .map(|(_, (_, track))| track)
            .take(self.max_candidates)
            .collect()
    }

    /// `tracks`, sampled at `sampling_rate`, in ranking order, best first, none dropped and
    /// however many: to rank the candidates of a cast again after the teacher joined some of
    /// them or separated a joined one, when every track is a candidate already.
    #[must_use]
    pub fn order(self, tracks: Vec<PersonTrack>, sampling_rate: FrameRate) -> Vec<PersonTrack> {
        self.assessed_in_order(tracks, sampling_rate)
            .into_iter()
            .map(|(_, track)| track)
            .collect()
    }

    /// `tracks` with what ranking measures on them, best first; ties go to the person who
    /// appeared first, then to the smaller track id.
    fn assessed_in_order(
        self,
        tracks: Vec<PersonTrack>,
        sampling_rate: FrameRate,
    ) -> Vec<(CandidateAssessment, PersonTrack)> {
        let mut assessed: Vec<(CandidateAssessment, PersonTrack)> = tracks
            .into_iter()
            .map(|track| (self.assess(&track, sampling_rate), track))
            .collect();
        assessed.sort_by(|(a, first), (b, second)| {
            b.score()
                .total_cmp(&a.score())
                .then(first.first_seen().cmp(&second.first_seen()))
                .then(first.id().cmp(&second.id()))
        });
        assessed
    }

    /// What candidate ranking measures on `track`, sampled at `sampling_rate`.
    #[must_use]
    pub fn assess(self, track: &PersonTrack, sampling_rate: FrameRate) -> CandidateAssessment {
        let screen_time = track.screen_time(sampling_rate);
        let boxes: Vec<Option<BodyBox>> = track
            .poses()
            .iter()
            .map(|(_, pose)| {
                BodyBox::of(pose, self.threshold)
                    .filter(|body_box| body_box.diagonal() > 0.0 && body_box.diagonal().is_finite())
            })
            .collect();
        let body_size = median(boxes.iter().flatten().map(|body_box| body_box.diagonal()));
        let pose_variety = self.pose_variety(track, &boxes);
        let activity = (pose_variety / Self::FULL_VARIETY).clamp(Self::MIN_ACTIVITY, 1.0);
        let score = screen_time.as_secs_f32() * body_size * activity;
        CandidateAssessment {
            screen_time,
            body_size,
            pose_variety,
            score: if score.is_finite() { score } else { 0.0 },
        }
    }

    /// How much the pose changes along `track`, whatever the person's place and size: for each
    /// landmark reliable in at least two poses, the spread (root mean square distance from its
    /// mean) of its position relative to the centre of the body box, in body sizes; averaged
    /// over those landmarks. Zero when no landmark is reliable twice.
    fn pose_variety(self, track: &PersonTrack, boxes: &[Option<BodyBox>]) -> f32 {
        let mut spreads = Vec::with_capacity(Landmark::COUNT);
        for landmark in Landmark::ALL {
            let relative: Vec<(f32, f32)> = track
                .poses()
                .iter()
                .zip(boxes)
                .filter_map(|((_, pose), body_box)| {
                    let body_box = (*body_box)?;
                    let position = pose.reliable_position(landmark, self.threshold)?;
                    let centre = body_box.centre();
                    let size = body_box.diagonal();
                    Some((
                        (position.x() - centre.x()) / size,
                        (position.y() - centre.y()) / size,
                    ))
                })
                .collect();
            if relative.len() < 2 {
                continue;
            }
            #[expect(
                clippy::cast_precision_loss,
                reason = "pose counts of real videos are far below 2^24"
            )]
            let count = relative.len() as f32;
            let mean_x = relative.iter().map(|(x, _)| x).sum::<f32>() / count;
            let mean_y = relative.iter().map(|(_, y)| y).sum::<f32>() / count;
            let variance = relative
                .iter()
                .map(|(x, y)| (x - mean_x).powi(2) + (y - mean_y).powi(2))
                .sum::<f32>()
                / count;
            spreads.push(variance.sqrt());
        }
        if spreads.is_empty() {
            return 0.0;
        }
        #[expect(clippy::cast_precision_loss, reason = "at most 17 landmarks")]
        let landmarks = spreads.len() as f32;
        let variety = spreads.iter().sum::<f32>() / landmarks;
        if variety.is_finite() { variety } else { 0.0 }
    }
}

/// The median of `values`, the lower one of the middle two for an even count, or zero when
/// there are none.
fn median(values: impl Iterator<Item = f32>) -> f32 {
    let mut values: Vec<f32> = values.collect();
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f32::total_cmp);
    values[(values.len() - 1) / 2]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Timestamp;
    use crate::TrackId;
    use crate::test_support::{pose_at, pose_with_confidence, rate, threshold};
    use body::{Keypoint, Pose};

    fn ranking() -> CandidateRanking {
        CandidateRanking::new(threshold())
    }

    /// A person `height` tall at `x`, with the wrists swinging up when `phase` is odd.
    fn dancer(x: f32, height: f32, phase: u64) -> Pose {
        let pose = pose_at(x, height);
        Pose::from_fn(|landmark| {
            let keypoint = pose.keypoint(landmark);
            match landmark {
                Landmark::LeftWrist | Landmark::RightWrist if phase % 2 == 1 => {
                    Keypoint::from_raw(keypoint.position().x(), 0.05 * height, 0.9).unwrap()
                }
                _ => keypoint,
            }
        })
    }

    /// A track `id` of `count` poses, one every 100 ms from `start` (in samples), made by
    /// `pose_of` from the sample index.
    fn track(id: u32, start: u64, count: u64, pose_of: impl Fn(u64) -> Pose) -> PersonTrack {
        let poses = (start..start + count)
            .map(|index| (Timestamp::from_millis(index * 100), pose_of(index)))
            .collect();
        PersonTrack::new(TrackId::new(id), poses).unwrap()
    }

    fn ids(tracks: &[PersonTrack]) -> Vec<u32> {
        tracks.iter().map(|track| track.id().value()).collect()
    }

    #[test]
    fn ranks_a_static_poster_like_figure_below_a_smaller_dancer() {
        let poster = track(0, 0, 300, |_| pose_at(0.3, 0.9));
        let performer = track(1, 0, 300, |index| dancer(1.2, 0.5, index));
        let ranked = ranking().rank(vec![poster, performer], rate(10.0));
        assert_eq!(ids(&ranked), [1, 0]);
    }

    #[test]
    fn ranks_the_dancer_on_screen_the_longest_first() {
        let brief = track(0, 0, 50, |index| dancer(0.3, 0.8, index));
        let long = track(1, 0, 300, |index| dancer(1.2, 0.8, index));
        assert_eq!(ids(&ranking().rank(vec![brief, long], rate(10.0))), [1, 0]);
    }

    #[test]
    fn ranks_the_larger_dancer_first() {
        let small = track(0, 0, 100, |index| dancer(0.3, 0.4, index));
        let large = track(1, 0, 100, |index| dancer(1.2, 0.8, index));
        assert_eq!(ids(&ranking().rank(vec![small, large], rate(10.0))), [1, 0]);
    }

    #[test]
    fn drops_tracks_too_short_or_too_small_to_be_the_reference_dancer() {
        let performer = track(0, 0, 100, |index| dancer(0.5, 0.8, index));
        let passer_by = track(1, 0, 19, |index| dancer(1.2, 0.8, index));
        let audience = track(2, 0, 100, |index| dancer(1.5, 0.05, index));
        assert_eq!(
            ids(&ranking().rank(vec![performer, passer_by, audience], rate(10.0))),
            [0]
        );
    }

    #[test]
    fn keeps_a_track_of_exactly_the_minimum_screen_time() {
        let just_enough = track(0, 0, 20, |index| dancer(0.5, 0.8, index));
        assert_eq!(ids(&ranking().rank(vec![just_enough], rate(10.0))), [0]);
    }

    #[test]
    fn keeps_the_best_track_when_none_qualifies() {
        let short = track(0, 0, 5, |index| dancer(0.5, 0.8, index));
        let shorter = track(1, 0, 3, |index| dancer(1.2, 0.8, index));
        assert_eq!(ids(&ranking().rank(vec![shorter, short], rate(10.0))), [0]);
    }

    #[test]
    fn ranks_nobody_without_tracks() {
        assert_eq!(ranking().rank(Vec::new(), rate(10.0)), Vec::new());
        assert_eq!(ranking().order(Vec::new(), rate(10.0)), Vec::new());
    }

    #[test]
    fn orders_tracks_as_ranking_does_without_dropping_any() {
        let performer = track(0, 0, 100, |index| dancer(0.5, 0.8, index));
        let passer_by = track(1, 0, 19, |index| dancer(1.2, 0.8, index));
        let longer = track(2, 0, 200, |index| dancer(1.5, 0.8, index));
        let ordered = ranking().order(vec![performer, passer_by, longer], rate(10.0));
        assert_eq!(ids(&ordered), [2, 0, 1], "the passer-by stays, last");
    }

    #[test]
    fn orders_more_tracks_than_the_maximum_candidates() {
        let tracks: Vec<PersonTrack> = (0..8)
            .map(|id| track(id, 0, 30 + u64::from(id), |index| dancer(0.5, 0.8, index)))
            .collect();
        let ordered = ranking().with_max_candidates(2).order(tracks, rate(10.0));
        assert_eq!(ids(&ordered), [7, 6, 5, 4, 3, 2, 1, 0]);
    }

    #[test]
    fn keeps_at_most_the_maximum_candidates() {
        let tracks: Vec<PersonTrack> = (0..10)
            .map(|id| track(id, 0, 30 + u64::from(id), |index| dancer(0.5, 0.8, index)))
            .collect();
        let ranked = ranking().rank(tracks.clone(), rate(10.0));
        assert_eq!(ranked.len(), CandidateRanking::DEFAULT_MAX_CANDIDATES);
        assert_eq!(ids(&ranked), [9, 8, 7, 6, 5, 4]);
        let ranking = ranking().with_max_candidates(0);
        assert_eq!(ranking.max_candidates(), 1);
        assert_eq!(ids(&ranking.rank(tracks, rate(10.0))), [9]);
    }

    #[test]
    fn gives_ties_to_the_person_who_appeared_first() {
        let later = track(0, 10, 50, |index| dancer(0.5, 0.8, index));
        let earlier = track(1, 0, 50, |index| dancer(1.2, 0.8, index));
        assert_eq!(
            ids(&ranking().rank(vec![later, earlier], rate(10.0))),
            [1, 0]
        );
        let same = track(2, 0, 50, |index| dancer(1.2, 0.8, index));
        let other = track(3, 0, 50, |index| dancer(1.2, 0.8, index));
        assert_eq!(ids(&ranking().rank(vec![other, same], rate(10.0))), [2, 3]);
    }

    #[test]
    fn measures_screen_time_size_and_variety() {
        let still = ranking().assess(&track(0, 0, 30, |_| pose_at(0.5, 0.8)), rate(10.0));
        assert_eq!(still.screen_time(), Duration::from_secs(3));
        assert!((still.body_size() - (0.32_f32 * 0.8).hypot(0.97 * 0.8)).abs() < 1e-4);
        assert!(still.pose_variety() < 1e-6);
        let expected = 3.0 * still.body_size() * CandidateRanking::MIN_ACTIVITY;
        assert!((still.score() - expected).abs() < 1e-4);

        let moving = ranking().assess(
            &track(1, 0, 30, |index| dancer(0.5, 0.8, index)),
            rate(10.0),
        );
        assert!(moving.pose_variety() > CandidateRanking::FULL_VARIETY / 3.0);
        assert!(moving.score() > still.score() * 5.0);
    }

    #[test]
    fn variety_ignores_where_the_person_stands_and_how_big_they_look() {
        let walking = track(0, 0, 30, |index| {
            #[expect(clippy::cast_precision_loss, reason = "small test values")]
            let x = 0.2 + index as f32 * 0.03;
            pose_at(x, 0.8)
        });
        let zooming = track(1, 0, 30, |index| {
            #[expect(clippy::cast_precision_loss, reason = "small test values")]
            let height = 0.4 + index as f32 * 0.01;
            pose_at(0.5, height)
        });
        assert!(ranking().assess(&walking, rate(10.0)).pose_variety() < 1e-4);
        assert!(ranking().assess(&zooming, rate(10.0)).pose_variety() < 1e-4);
    }

    #[test]
    fn a_track_without_reliable_keypoints_scores_nothing() {
        let faint = track(0, 0, 30, |_| pose_with_confidence(0.5, 0.8, 0.1));
        let assessment = ranking().assess(&faint, rate(10.0));
        assert_eq!(assessment.body_size(), 0.0);
        assert_eq!(assessment.pose_variety(), 0.0);
        assert_eq!(assessment.score(), 0.0);
    }

    #[test]
    fn takes_the_lower_middle_value_as_the_median() {
        assert_eq!(median([3.0, 1.0, 2.0].into_iter()), 2.0);
        assert_eq!(median([4.0, 1.0, 3.0, 2.0].into_iter()), 2.0);
        assert_eq!(median(core::iter::empty()), 0.0);
    }
}
