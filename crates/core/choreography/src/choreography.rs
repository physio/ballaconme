//! The choreography aggregate: the time-ordered poses of a reference dancer.

use core::fmt;
use core::time::Duration;

use body::Pose;

use crate::{FrameRate, Timestamp, VideoInfo};

/// One sampled timestamp of a choreography, with the reference dancer's pose at that instant,
/// or a gap when the reference dancer was not found in that frame.
///
/// Gaps are recorded rather than left out, so that "not visible here" differs from "not
/// sampled": later stages, such as finding dance segments, need to know both.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseSample {
    timestamp: Timestamp,
    pose: Option<Pose>,
}

impl PoseSample {
    /// A sample in which the reference dancer was found with `pose`.
    #[must_use]
    pub const fn found(timestamp: Timestamp, pose: Pose) -> Self {
        Self {
            timestamp,
            pose: Some(pose),
        }
    }

    /// A gap: the frame at `timestamp` was sampled, but the reference dancer was not in it.
    #[must_use]
    pub const fn gap(timestamp: Timestamp) -> Self {
        Self {
            timestamp,
            pose: None,
        }
    }

    /// A sample with a pose, or a gap when `pose` is `None`.
    #[must_use]
    pub const fn new(timestamp: Timestamp, pose: Option<Pose>) -> Self {
        Self { timestamp, pose }
    }

    /// Where the sample sits on the video timeline.
    #[must_use]
    pub const fn timestamp(&self) -> Timestamp {
        self.timestamp
    }

    /// The reference dancer's pose, or `None` for a gap.
    #[must_use]
    pub const fn pose(&self) -> Option<&Pose> {
        self.pose.as_ref()
    }

    /// Whether the reference dancer was not found in this sample.
    #[must_use]
    pub const fn is_gap(&self) -> bool {
        self.pose.is_none()
    }
}

/// Why pose samples do not make a valid choreography.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoreographyError {
    /// A sample did not come strictly after the one before it.
    NotIncreasing {
        /// The timestamp of the earlier sample.
        previous: Timestamp,
        /// The timestamp that should have been later.
        next: Timestamp,
    },
    /// A sample lay after the end of the video.
    BeyondVideo {
        /// The timestamp of the sample.
        timestamp: Timestamp,
        /// The length of the video.
        duration: Duration,
    },
    /// No sample had a pose: there was nothing to dance along to.
    NoPose,
}

impl fmt::Display for ChoreographyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotIncreasing { previous, next } => write!(
                f,
                "choreography timestamps must strictly increase, but {:?} follows {:?}",
                next.offset(),
                previous.offset()
            ),
            Self::BeyondVideo {
                timestamp,
                duration,
            } => write!(
                f,
                "a choreography timestamp at {:?} lies beyond the end of the video at {duration:?}",
                timestamp.offset()
            ),
            Self::NoPose => write!(f, "a choreography needs at least one pose"),
        }
    }
}

impl std::error::Error for ChoreographyError {}

/// The time-ordered sequence of pose samples of a reference dancer, taken at a sampling rate,
/// with timestamps on the video timeline.
///
/// Invariants, checked on construction:
/// - timestamps strictly increase;
/// - every timestamp lies within the video duration;
/// - at least one sample has a pose.
#[derive(Debug, Clone, PartialEq)]
pub struct Choreography {
    video: VideoInfo,
    sampling_rate: FrameRate,
    samples: Vec<PoseSample>,
}

impl Choreography {
    /// A choreography of `video` made of `samples` taken at `sampling_rate`.
    ///
    /// # Errors
    ///
    /// Returns a [`ChoreographyError`] when the timestamps do not strictly increase, a
    /// timestamp lies beyond the end of the video, or no sample has a pose.
    pub fn new(
        video: VideoInfo,
        sampling_rate: FrameRate,
        samples: Vec<PoseSample>,
    ) -> Result<Self, ChoreographyError> {
        let mut builder = ChoreographyBuilder::new(video, sampling_rate);
        for sample in samples {
            builder.push(sample)?;
        }
        builder.finish()
    }

    /// What is known about the reference video: its duration and native frame rate.
    #[must_use]
    pub const fn video(&self) -> VideoInfo {
        self.video
    }

    /// How often frames were sampled from the reference video.
    #[must_use]
    pub const fn sampling_rate(&self) -> FrameRate {
        self.sampling_rate
    }

    /// Every pose sample, gaps included, in timestamp order. Never empty.
    #[must_use]
    pub fn samples(&self) -> &[PoseSample] {
        &self.samples
    }

    /// The poses of the reference dancer with their timestamps, in timestamp order, skipping
    /// gaps.
    pub fn poses(&self) -> impl Iterator<Item = (Timestamp, &Pose)> + '_ {
        self.samples
            .iter()
            .filter_map(|sample| sample.pose().map(|pose| (sample.timestamp(), pose)))
    }

    /// How many samples have a pose. Always at least one.
    #[must_use]
    pub fn pose_count(&self) -> usize {
        self.poses().count()
    }

    /// How many samples are gaps.
    #[must_use]
    pub fn gap_count(&self) -> usize {
        self.samples.len() - self.pose_count()
    }
}

/// Builds a choreography one sample at a time, checking each sample as it arrives, so that
/// choreography extraction can stop at the first inconsistent frame.
#[derive(Debug)]
pub(crate) struct ChoreographyBuilder {
    video: VideoInfo,
    sampling_rate: FrameRate,
    samples: Vec<PoseSample>,
}

impl ChoreographyBuilder {
    pub(crate) const fn new(video: VideoInfo, sampling_rate: FrameRate) -> Self {
        Self {
            video,
            sampling_rate,
            samples: Vec::new(),
        }
    }

    /// Appends `sample`, or leaves the builder unchanged when it would break an invariant.
    pub(crate) fn push(&mut self, sample: PoseSample) -> Result<(), ChoreographyError> {
        let timestamp = sample.timestamp();
        if let Some(previous) = self.samples.last().map(PoseSample::timestamp)
            && timestamp <= previous
        {
            return Err(ChoreographyError::NotIncreasing {
                previous,
                next: timestamp,
            });
        }
        if !self.video.contains(timestamp) {
            return Err(ChoreographyError::BeyondVideo {
                timestamp,
                duration: self.video.duration(),
            });
        }
        self.samples.push(sample);
        Ok(())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub(crate) fn finish(self) -> Result<Choreography, ChoreographyError> {
        if self.samples.iter().all(PoseSample::is_gap) {
            return Err(ChoreographyError::NoPose);
        }
        Ok(Choreography {
            video: self.video,
            sampling_rate: self.sampling_rate,
            samples: self.samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, rate, video_of_secs};

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    #[test]
    fn keeps_samples_in_timestamp_order_with_gaps() {
        let samples = vec![
            PoseSample::found(at(0), pose_at(0.5, 1.0)),
            PoseSample::gap(at(100)),
            PoseSample::found(at(200), pose_at(0.6, 1.0)),
        ];
        let choreography =
            Choreography::new(video_of_secs(10), rate(10.0), samples.clone()).unwrap();
        assert_eq!(choreography.samples(), samples.as_slice());
        assert_eq!(choreography.video(), video_of_secs(10));
        assert_eq!(choreography.sampling_rate(), rate(10.0));
        assert_eq!(choreography.pose_count(), 2);
        assert_eq!(choreography.gap_count(), 1);
        let timestamps: Vec<_> = choreography.poses().map(|(t, _)| t).collect();
        assert_eq!(timestamps, vec![at(0), at(200)]);
    }

    #[test]
    fn accepts_a_single_pose() {
        let choreography = Choreography::new(
            video_of_secs(1),
            rate(10.0),
            vec![PoseSample::found(at(0), pose_at(0.5, 1.0))],
        )
        .unwrap();
        assert_eq!(choreography.pose_count(), 1);
        assert_eq!(choreography.gap_count(), 0);
    }

    #[test]
    fn rejects_timestamps_that_do_not_strictly_increase() {
        for second in [at(100), at(50)] {
            let result = Choreography::new(
                video_of_secs(10),
                rate(10.0),
                vec![
                    PoseSample::found(at(100), pose_at(0.5, 1.0)),
                    PoseSample::found(second, pose_at(0.5, 1.0)),
                ],
            );
            assert_eq!(
                result,
                Err(ChoreographyError::NotIncreasing {
                    previous: at(100),
                    next: second
                })
            );
        }
    }

    #[test]
    fn rejects_repeated_timestamps_even_for_gaps() {
        let result = Choreography::new(
            video_of_secs(10),
            rate(10.0),
            vec![
                PoseSample::found(at(0), pose_at(0.5, 1.0)),
                PoseSample::gap(at(0)),
            ],
        );
        assert!(matches!(
            result,
            Err(ChoreographyError::NotIncreasing { .. })
        ));
    }

    #[test]
    fn accepts_a_sample_exactly_at_the_end_of_the_video() {
        let choreography = Choreography::new(
            video_of_secs(2),
            rate(10.0),
            vec![PoseSample::found(at(2000), pose_at(0.5, 1.0))],
        );
        assert!(choreography.is_ok());
    }

    #[test]
    fn rejects_a_sample_beyond_the_end_of_the_video() {
        let result = Choreography::new(
            video_of_secs(2),
            rate(10.0),
            vec![
                PoseSample::found(at(0), pose_at(0.5, 1.0)),
                PoseSample::gap(at(2001)),
            ],
        );
        assert_eq!(
            result,
            Err(ChoreographyError::BeyondVideo {
                timestamp: at(2001),
                duration: Duration::from_secs(2)
            })
        );
    }

    #[test]
    fn rejects_no_samples() {
        assert_eq!(
            Choreography::new(video_of_secs(2), rate(10.0), Vec::new()),
            Err(ChoreographyError::NoPose)
        );
    }

    #[test]
    fn rejects_only_gaps() {
        let result = Choreography::new(
            video_of_secs(2),
            rate(10.0),
            vec![PoseSample::gap(at(0)), PoseSample::gap(at(100))],
        );
        assert_eq!(result, Err(ChoreographyError::NoPose));
    }

    #[test]
    fn a_zero_length_video_holds_a_pose_only_at_its_start() {
        let video = video_of_secs(0);
        assert!(
            Choreography::new(
                video,
                rate(10.0),
                vec![PoseSample::found(at(0), pose_at(0.5, 1.0))]
            )
            .is_ok()
        );
        assert!(matches!(
            Choreography::new(
                video,
                rate(10.0),
                vec![PoseSample::found(at(1), pose_at(0.5, 1.0))]
            ),
            Err(ChoreographyError::BeyondVideo { .. })
        ));
    }

    #[test]
    fn builder_leaves_samples_unchanged_after_a_rejected_push() {
        let mut builder = ChoreographyBuilder::new(video_of_secs(1), rate(10.0));
        assert!(builder.is_empty());
        builder
            .push(PoseSample::found(at(500), pose_at(0.5, 1.0)))
            .unwrap();
        assert!(builder.push(PoseSample::gap(at(400))).is_err());
        assert!(builder.push(PoseSample::gap(at(1500))).is_err());
        assert!(!builder.is_empty());
        let choreography = builder.finish().unwrap();
        assert_eq!(choreography.samples().len(), 1);
    }

    #[test]
    fn describes_a_pose_sample_and_a_gap() {
        let found = PoseSample::found(at(40), pose_at(0.5, 1.0));
        assert_eq!(found.timestamp(), at(40));
        assert_eq!(found.pose(), Some(&pose_at(0.5, 1.0)));
        assert!(!found.is_gap());
        let gap = PoseSample::gap(at(80));
        assert_eq!(gap.pose(), None);
        assert!(gap.is_gap());
        assert_eq!(PoseSample::new(at(80), None), gap);
        assert_eq!(PoseSample::new(at(40), Some(pose_at(0.5, 1.0))), found);
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            ChoreographyError::NotIncreasing {
                previous: at(100),
                next: at(50)
            }
            .to_string(),
            "choreography timestamps must strictly increase, but 50ms follows 100ms"
        );
        assert_eq!(
            ChoreographyError::BeyondVideo {
                timestamp: at(2001),
                duration: Duration::from_secs(2)
            }
            .to_string(),
            "a choreography timestamp at 2.001s lies beyond the end of the video at 2s"
        );
        assert_eq!(
            ChoreographyError::NoPose.to_string(),
            "a choreography needs at least one pose"
        );
    }

    #[test]
    fn is_a_standard_error_without_a_source() {
        let error: &dyn std::error::Error = &ChoreographyError::NoPose;
        assert!(error.source().is_none());
    }
}
