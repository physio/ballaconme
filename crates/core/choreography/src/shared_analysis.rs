//! The shared analysis: what choreography extraction found for one video, without any choice
//! of the teacher, as it is sent to and received from the colleagues' server.

use core::fmt;
use core::time::Duration;

use crate::{
    AnalysisKey, AnalysisProfile, CandidateRanking, Cast, ExtractionTime, FrameRate, NotShareable,
    ReferenceMirroring, TrackId, VideoSourceId, VideoTitle,
};

/// A choice of the teacher found in a cast, which a shared analysis never holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeacherChoice {
    /// The reference dancer is not the proposed candidate. Holds the track id chosen.
    ReferenceDancer(TrackId),
    /// The reference mirroring is not the default one.
    ReferenceMirroring,
    /// A candidate join made by the teacher, not by re-linking. Holds the joined candidate.
    Join(TrackId),
    /// Person tracks kept apart by the teacher.
    KeptApart,
    /// A dancer line-up.
    DancerLineup,
    /// When the video was last danced.
    LastDanced,
}

impl fmt::Display for TeacherChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReferenceDancer(id) => write!(f, "the reference dancer {id}"),
            Self::ReferenceMirroring => write!(f, "the reference mirroring"),
            Self::Join(id) => write!(f, "the candidate join {id}"),
            Self::KeptApart => write!(f, "tracks kept apart"),
            Self::DancerLineup => write!(f, "a dancer line-up"),
            Self::LastDanced => write!(f, "when the video was last danced"),
        }
    }
}

/// Why a cast cannot be a shared analysis.
#[derive(Debug, Clone, PartialEq)]
pub enum SharedAnalysisError {
    /// The video is not a youtube.com video.
    NotShareable(NotShareable),
    /// The cast holds a choice of the teacher: it is no longer what the extraction made.
    TeacherChoice(TeacherChoice),
    /// The cast has no video title, which the community library needs to show and search it.
    NoTitle,
    /// The cast was sampled at another rate than the analysis profile says.
    SamplingRateMismatch {
        /// The sampling rate of the analysis profile.
        profile: FrameRate,
        /// The sampling rate of the cast.
        cast: FrameRate,
    },
    /// The video lasts longer than [`SharedAnalysis::MAX_DURATION`]. Holds its duration.
    TooLong(Duration),
    /// The cast has more candidates than candidate ranking keeps. Holds how many.
    TooManyCandidates(usize),
}

impl fmt::Display for SharedAnalysisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotShareable(not_shareable) => not_shareable.fmt(f),
            Self::TeacherChoice(choice) => {
                write!(f, "the cast holds a choice of the teacher: {choice}")
            }
            Self::NoTitle => write!(f, "the cast has no video title"),
            Self::SamplingRateMismatch { profile, cast } => write!(
                f,
                "the cast was sampled at {} fps, the analysis profile says {} fps",
                cast.frames_per_second(),
                profile.frames_per_second()
            ),
            Self::TooLong(duration) => write!(
                f,
                "the video lasts {} s, more than the {} s a shared analysis may last",
                duration.as_secs(),
                SharedAnalysis::MAX_DURATION.as_secs()
            ),
            Self::TooManyCandidates(count) => write!(
                f,
                "the cast has {count} candidates, more than the {} candidate ranking keeps",
                SharedAnalysis::MAX_CANDIDATES
            ),
        }
    }
}

impl std::error::Error for SharedAnalysisError {}

impl From<NotShareable> for SharedAnalysisError {
    fn from(not_shareable: NotShareable) -> Self {
        Self::NotShareable(not_shareable)
    }
}

/// Why a shared analysis does not fit the local copy of a video, and is not used.
#[derive(Debug, Clone, PartialEq)]
pub enum AnalysisMisfit {
    /// The analysis is of another video.
    OtherSource {
        /// The video source id the analysis was asked for.
        expected: VideoSourceId,
        /// The video source id of the analysis.
        found: VideoSourceId,
    },
    /// The analysis has another analysis profile than this app's.
    OtherProfile,
    /// The analysis lasts more than [`SharedAnalysis::FIT_TOLERANCE`] more or less than the
    /// local copy: the video changed, or the analysis is wrong.
    OtherLength {
        /// How long the analysed video lasts.
        shared: Duration,
        /// How long the local copy lasts.
        local: Duration,
    },
}

impl fmt::Display for AnalysisMisfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherSource { expected, found } => {
                write!(f, "the shared analysis is of {found}, not {expected}")
            }
            Self::OtherProfile => write!(
                f,
                "the shared analysis has another analysis profile than this app's"
            ),
            Self::OtherLength { shared, local } => write!(
                f,
                "the shared analysis lasts {:.3} s, the local copy {:.3} s",
                shared.as_secs_f64(),
                local.as_secs_f64()
            ),
        }
    }
}

impl std::error::Error for AnalysisMisfit {}

/// A **shared analysis**: the cast of one youtube.com video as choreography extraction made it,
/// with its video title, its analysis profile and its analysis key.
///
/// Invariants, established by [`of_extraction`](Self::of_extraction):
/// - the video is a youtube.com video, and the key is the analysis key of its profile and video;
/// - the cast holds no choice of the teacher: its reference dancer is the proposed candidate,
///   its reference mirroring the default one, its joins are all automatic, no tracks are kept
///   apart, there is no dancer line-up and it was never danced;
/// - the cast keeps neither its video title (held apart) nor its extraction time;
/// - the cast was sampled at the profile's sampling rate, lasts at most
///   [`MAX_DURATION`](Self::MAX_DURATION) and has at most
///   [`MAX_CANDIDATES`](Self::MAX_CANDIDATES) candidates.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedAnalysis {
    key: AnalysisKey,
    profile: AnalysisProfile,
    source: VideoSourceId,
    video_title: VideoTitle,
    cast: Cast,
}

impl SharedAnalysis {
    /// The longest video a shared analysis may be of: 2 hours.
    pub const MAX_DURATION: Duration = Duration::from_hours(2);
    /// The most candidates a shared analysis may have: as many as candidate ranking keeps.
    pub const MAX_CANDIDATES: usize = CandidateRanking::DEFAULT_MAX_CANDIDATES;
    /// How much longer or shorter than the local copy of the video a shared analysis may be and
    /// still fit it: 1 second, inclusive.
    pub const FIT_TOLERANCE: Duration = Duration::from_secs(1);

    /// The shared analysis of `cast`, freshly extracted from the video identified by `source`
    /// with `profile`. Its video title goes with it; its extraction time does not.
    ///
    /// A freshly extracted cast holds no choice of the teacher, so this is a guard, not a filter.
    ///
    /// # Errors
    ///
    /// Returns, in this order:
    /// - [`SharedAnalysisError::NotShareable`] when `source` is not a youtube.com video;
    /// - [`SharedAnalysisError::TeacherChoice`] when the cast holds a choice of the teacher;
    /// - [`SharedAnalysisError::NoTitle`] when the cast has no video title;
    /// - [`SharedAnalysisError::SamplingRateMismatch`] when the cast was sampled at another rate
    ///   than the profile's;
    /// - [`SharedAnalysisError::TooLong`] or [`SharedAnalysisError::TooManyCandidates`] when it
    ///   is beyond the limits.
    pub fn of_extraction(
        profile: AnalysisProfile,
        source: &VideoSourceId,
        cast: Cast,
    ) -> Result<Self, SharedAnalysisError> {
        let key = profile.key_of(source)?;
        if let Some(choice) = teacher_choice(&cast) {
            return Err(SharedAnalysisError::TeacherChoice(choice));
        }
        let video_title = cast
            .video_title()
            .cloned()
            .ok_or(SharedAnalysisError::NoTitle)?;
        if cast.sampling_rate() != profile.sampling_rate() {
            return Err(SharedAnalysisError::SamplingRateMismatch {
                profile: profile.sampling_rate(),
                cast: cast.sampling_rate(),
            });
        }
        let duration = cast.video().duration();
        if duration > Self::MAX_DURATION {
            return Err(SharedAnalysisError::TooLong(duration));
        }
        if cast.candidates().len() > Self::MAX_CANDIDATES {
            return Err(SharedAnalysisError::TooManyCandidates(
                cast.candidates().len(),
            ));
        }
        Ok(Self {
            key,
            profile,
            source: source.clone(),
            video_title,
            cast: cast.with_video_title(None).with_extraction_time(None),
        })
    }

    /// The analysis key.
    #[must_use]
    pub const fn key(&self) -> AnalysisKey {
        self.key
    }

    /// The analysis profile the cast was extracted with.
    #[must_use]
    pub const fn profile(&self) -> &AnalysisProfile {
        &self.profile
    }

    /// The video source id of the analysed video.
    #[must_use]
    pub const fn source(&self) -> &VideoSourceId {
        &self.source
    }

    /// The video title, as the video source reported it to the computer that extracted it.
    #[must_use]
    pub const fn video_title(&self) -> &VideoTitle {
        &self.video_title
    }

    /// The cast as the extraction made it, without a video title or an extraction time.
    #[must_use]
    pub const fn cast(&self) -> &Cast {
        &self.cast
    }

    /// How long the analysed video lasts.
    #[must_use]
    pub const fn duration(&self) -> Duration {
        self.cast.video().duration()
    }

    /// Whether the analysis fits the local copy of the video identified by `source`, which
    /// lasts `local_copy`, for this app's `profile`: the same video and profile, and a duration
    /// within [`FIT_TOLERANCE`](Self::FIT_TOLERANCE). A video uploaded again under the same id,
    /// or a wrong analysis of another length, then does not fit. Poses are in normalized image
    /// coordinates, so another resolution of the same video fits.
    ///
    /// # Errors
    ///
    /// Returns the first [`AnalysisMisfit`] found: another video, another profile, another
    /// length.
    pub fn fit(
        &self,
        profile: &AnalysisProfile,
        source: &VideoSourceId,
        local_copy: Duration,
    ) -> Result<(), AnalysisMisfit> {
        if &self.source != source {
            return Err(AnalysisMisfit::OtherSource {
                expected: source.clone(),
                found: self.source.clone(),
            });
        }
        if &self.profile != profile {
            return Err(AnalysisMisfit::OtherProfile);
        }
        if self.duration().abs_diff(local_copy) > Self::FIT_TOLERANCE {
            return Err(AnalysisMisfit::OtherLength {
                shared: self.duration(),
                local: local_copy,
            });
        }
        Ok(())
    }

    /// The cast to keep in the choreography store, as if extracted on this computer at
    /// `extracted_at`: the proposed candidate is the reference dancer, mirrored by default, and
    /// the title is `reported_title` (the title the download reported), or the shared one
    /// without it.
    #[must_use]
    pub fn into_cast(
        self,
        reported_title: Option<&VideoTitle>,
        extracted_at: ExtractionTime,
    ) -> Cast {
        let title = reported_title.cloned().unwrap_or(self.video_title);
        self.cast
            .with_video_title(Some(title))
            .with_extraction_time(Some(extracted_at))
    }
}

/// The first choice of the teacher `cast` holds, if any.
fn teacher_choice(cast: &Cast) -> Option<TeacherChoice> {
    if cast.reference_dancer() != cast.proposed().id() {
        return Some(TeacherChoice::ReferenceDancer(cast.reference_dancer()));
    }
    if cast.reference_mirroring() != ReferenceMirroring::default() {
        return Some(TeacherChoice::ReferenceMirroring);
    }
    if let Some(join) = cast.joins().iter().find(|join| !join.is_automatic()) {
        return Some(TeacherChoice::Join(join.id()));
    }
    if !cast.kept_apart().is_empty() {
        return Some(TeacherChoice::KeptApart);
    }
    if cast.dancer_lineup().is_some() {
        return Some(TeacherChoice::DancerLineup);
    }
    if cast.last_danced().is_some() {
        return Some(TeacherChoice::LastDanced);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis_profile::test_support::{profile, rtmpose_s, yolox_tiny};
    use crate::test_support::{
        extracted_cast, rate, three_people_relinked, threshold, title, video_of_secs, youtube,
    };
    use crate::{
        CandidateJoining, DancerLineup, LastDanced, PersonTrack, Timestamp, VideoInfo, VideoUrl,
    };

    fn shared() -> SharedAnalysis {
        SharedAnalysis::of_extraction(profile(), &youtube(), extracted_cast()).unwrap()
    }

    fn refusal(cast: Cast) -> SharedAnalysisError {
        SharedAnalysis::of_extraction(profile(), &youtube(), cast).unwrap_err()
    }

    #[test]
    fn shares_a_freshly_extracted_cast_without_its_title_or_extraction_time() {
        let cast = extracted_cast().with_extraction_time(Some(ExtractionTime::from_unix_secs(7)));
        let analysis = SharedAnalysis::of_extraction(profile(), &youtube(), cast.clone()).unwrap();
        assert_eq!(analysis.key(), profile().key_of(&youtube()).unwrap());
        assert_eq!(analysis.profile(), &profile());
        assert_eq!(analysis.source(), &youtube());
        assert_eq!(analysis.video_title(), &title("Kids group dance"));
        assert_eq!(analysis.cast().video_title(), None);
        assert_eq!(analysis.cast().extraction_time(), None);
        assert_eq!(analysis.cast().candidates(), cast.candidates());
        assert_eq!(analysis.duration(), cast.video().duration());
    }

    #[test]
    fn shares_the_automatic_joins_of_re_linking() {
        let cast = three_people_relinked();
        assert!(cast.joins().iter().all(crate::CandidateJoin::is_automatic));
        let analysis = SharedAnalysis::of_extraction(profile(), &youtube(), cast.clone()).unwrap();
        assert_eq!(analysis.cast().joins(), cast.joins());
    }

    #[test]
    fn refuses_to_share_an_address_that_is_not_a_youtube_video() {
        let other = VideoSourceId::from_url(&VideoUrl::parse("https://example.com/v.mp4").unwrap());
        assert_eq!(
            SharedAnalysis::of_extraction(profile(), &other, extracted_cast()),
            Err(SharedAnalysisError::NotShareable(
                profile().key_of(&other).unwrap_err()
            ))
        );
    }

    #[test]
    fn refuses_to_share_a_cast_with_a_teacher_join() {
        let joined = CandidateJoining::new(threshold())
            .join(&extracted_cast(), &[TrackId::new(0), TrackId::new(1)])
            .unwrap();
        assert_eq!(
            refusal(joined),
            SharedAnalysisError::TeacherChoice(TeacherChoice::Join(TrackId::new(0)))
        );
    }

    #[test]
    fn refuses_to_share_a_cast_with_another_reference_dancer() {
        let mut chosen = extracted_cast();
        chosen.choose_reference_dancer(TrackId::new(1)).unwrap();
        assert_eq!(
            refusal(chosen),
            SharedAnalysisError::TeacherChoice(TeacherChoice::ReferenceDancer(TrackId::new(1)))
        );
    }

    #[test]
    fn refuses_to_share_a_cast_with_a_chosen_reference_mirroring() {
        let as_is = extracted_cast().with_reference_mirroring(ReferenceMirroring::AsIs);
        assert_eq!(
            refusal(as_is),
            SharedAnalysisError::TeacherChoice(TeacherChoice::ReferenceMirroring)
        );
    }

    #[test]
    fn refuses_to_share_a_cast_with_tracks_kept_apart() {
        let relinked = three_people_relinked();
        let join = relinked.joins()[0].id();
        let mut separated = CandidateJoining::new(threshold())
            .separate(&relinked, join)
            .unwrap();
        separated
            .choose_reference_dancer(separated.proposed().id())
            .unwrap();
        assert_ne!(separated.kept_apart(), &[]);
        assert_eq!(
            refusal(separated),
            SharedAnalysisError::TeacherChoice(TeacherChoice::KeptApart)
        );
    }

    #[test]
    fn refuses_to_share_a_cast_with_a_dancer_lineup() {
        let lineup = DancerLineup::new(vec![TrackId::new(0), TrackId::new(1)]).unwrap();
        let cast = extracted_cast().with_dancer_lineup(Some(lineup)).unwrap();
        assert_eq!(
            refusal(cast),
            SharedAnalysisError::TeacherChoice(TeacherChoice::DancerLineup)
        );
    }

    #[test]
    fn refuses_to_share_a_cast_already_danced() {
        let danced = extracted_cast()
            .with_last_danced(Some(LastDanced::from_unix_secs(1_799_000_000).unwrap()));
        assert_eq!(
            refusal(danced),
            SharedAnalysisError::TeacherChoice(TeacherChoice::LastDanced)
        );
    }

    #[test]
    fn refuses_to_share_a_cast_without_a_title() {
        assert_eq!(
            refusal(extracted_cast().with_video_title(None)),
            SharedAnalysisError::NoTitle
        );
    }

    #[test]
    fn refuses_a_cast_sampled_at_another_rate_than_the_profile() {
        let profile_at_5 =
            AnalysisProfile::new(2, 1, rate(5.0), rtmpose_s(), yolox_tiny()).unwrap();
        assert_eq!(
            SharedAnalysis::of_extraction(profile_at_5, &youtube(), extracted_cast()),
            Err(SharedAnalysisError::SamplingRateMismatch {
                profile: rate(5.0),
                cast: rate(10.0)
            })
        );
    }

    /// A cast of `count` people standing apart, seen at 0 s, of a video lasting `duration`.
    fn crowd(count: u32, duration: Duration) -> Cast {
        let tracks = (0..count)
            .map(|id| {
                let x = 0.1 + 0.1 * f32::from(u16::try_from(id).unwrap());
                PersonTrack::new(
                    TrackId::new(id),
                    vec![(Timestamp::ZERO, crate::test_support::pose_at(x, 0.5))],
                )
                .unwrap()
            })
            .collect();
        Cast::new(
            VideoInfo::new(duration, rate(25.0)),
            rate(10.0),
            vec![Timestamp::ZERO],
            tracks,
        )
        .unwrap()
        .with_video_title(Some(title("Crowd")))
    }

    #[test]
    fn shares_a_video_of_exactly_two_hours_with_six_candidates() {
        let cast = crowd(6, SharedAnalysis::MAX_DURATION);
        assert!(SharedAnalysis::of_extraction(profile(), &youtube(), cast).is_ok());
    }

    #[test]
    fn refuses_a_video_longer_than_two_hours() {
        let long = SharedAnalysis::MAX_DURATION + Duration::from_nanos(1);
        assert_eq!(refusal(crowd(1, long)), SharedAnalysisError::TooLong(long));
    }

    #[test]
    fn refuses_more_candidates_than_ranking_keeps() {
        assert_eq!(
            refusal(crowd(7, Duration::from_secs(1))),
            SharedAnalysisError::TooManyCandidates(7)
        );
    }

    #[test]
    fn fits_a_local_copy_of_the_same_length() {
        assert_eq!(
            shared().fit(&profile(), &youtube(), video_of_secs(1).duration()),
            Ok(())
        );
    }

    #[test]
    fn accepts_a_download_whose_duration_is_within_one_second() {
        let analysis = shared();
        for local in [
            Duration::ZERO,
            Duration::from_secs(2),
            Duration::from_millis(1500),
        ] {
            assert_eq!(
                analysis.fit(&profile(), &youtube(), local),
                Ok(()),
                "{local:?}"
            );
        }
    }

    #[test]
    fn refuses_a_download_longer_or_shorter_by_more_than_one_second() {
        let analysis = shared();
        let longer = Duration::from_secs(2) + Duration::from_nanos(1);
        assert_eq!(
            analysis.fit(&profile(), &youtube(), longer),
            Err(AnalysisMisfit::OtherLength {
                shared: Duration::from_secs(1),
                local: longer
            })
        );
        let long_cast = crowd(1, Duration::from_secs(10));
        let long_analysis =
            SharedAnalysis::of_extraction(profile(), &youtube(), long_cast).unwrap();
        assert!(matches!(
            long_analysis.fit(&profile(), &youtube(), Duration::from_millis(8999)),
            Err(AnalysisMisfit::OtherLength { .. })
        ));
    }

    #[test]
    fn does_not_fit_another_video_or_another_profile() {
        let analysis = shared();
        let other =
            VideoSourceId::from_url(&VideoUrl::parse("https://youtu.be/aEOgKkd-4mM").unwrap());
        assert_eq!(
            analysis.fit(&profile(), &other, Duration::from_secs(1)),
            Err(AnalysisMisfit::OtherSource {
                expected: other.clone(),
                found: youtube()
            })
        );
        let revised = AnalysisProfile::new(2, 2, rate(10.0), rtmpose_s(), yolox_tiny()).unwrap();
        assert_eq!(
            analysis.fit(&revised, &youtube(), Duration::from_secs(1)),
            Err(AnalysisMisfit::OtherProfile)
        );
    }

    #[test]
    fn becomes_a_cast_as_if_extracted_now_with_the_reported_title() {
        let now = ExtractionTime::from_unix_secs(1_800_000_000);
        let cast = shared().into_cast(Some(&title("Reported")), now);
        assert_eq!(cast.video_title(), Some(&title("Reported")));
        assert_eq!(cast.extraction_time(), Some(now));
        assert_eq!(cast.reference_dancer(), cast.proposed().id());
        assert_eq!(cast.reference_mirroring(), ReferenceMirroring::Mirrored);
        assert_eq!(cast.last_danced(), None);
        assert_eq!(cast.candidates(), extracted_cast().candidates());
    }

    #[test]
    fn keeps_the_shared_title_when_the_download_reported_none() {
        let cast = shared().into_cast(None, ExtractionTime::from_unix_secs(0));
        assert_eq!(cast.video_title(), Some(&title("Kids group dance")));
    }

    #[test]
    fn explains_each_failure() {
        let messages = [
            SharedAnalysisError::TeacherChoice(TeacherChoice::Join(TrackId::new(3))).to_string(),
            SharedAnalysisError::NoTitle.to_string(),
            SharedAnalysisError::SamplingRateMismatch {
                profile: rate(10.0),
                cast: rate(5.0),
            }
            .to_string(),
            SharedAnalysisError::TooLong(Duration::from_secs(7201)).to_string(),
            SharedAnalysisError::TooManyCandidates(7).to_string(),
            AnalysisMisfit::OtherProfile.to_string(),
            AnalysisMisfit::OtherLength {
                shared: Duration::from_secs(180),
                local: Duration::from_millis(182_500),
            }
            .to_string(),
        ];
        assert_eq!(
            messages,
            [
                "the cast holds a choice of the teacher: the candidate join #3",
                "the cast has no video title",
                "the cast was sampled at 5 fps, the analysis profile says 10 fps",
                "the video lasts 7201 s, more than the 7200 s a shared analysis may last",
                "the cast has 7 candidates, more than the 6 candidate ranking keeps",
                "the shared analysis has another analysis profile than this app's",
                "the shared analysis lasts 180.000 s, the local copy 182.500 s",
            ]
        );
        for choice in [
            TeacherChoice::ReferenceDancer(TrackId::new(1)),
            TeacherChoice::ReferenceMirroring,
            TeacherChoice::KeptApart,
            TeacherChoice::DancerLineup,
            TeacherChoice::LastDanced,
        ] {
            assert_ne!(choice.to_string(), "");
        }
    }
}
