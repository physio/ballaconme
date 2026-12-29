//! The shared analyses port, which reaches the colleagues' server, and the use cases that share
//! an analysis and look one up while preparing a video.

use core::fmt;
use core::time::Duration;

use crate::{
    AnalysisKey, AnalysisProfile, Cancellation, Cast, CommunityPage, CommunityQuery,
    ExtractionTime, FrameRate, SharedAnalysis, SharedAnalysisError, VideoSourceId, VideoTitle,
};

/// Why the colleagues' server could not be used. It never stops a preparation or a round: the
/// app goes on without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharedAnalysesError {
    /// The server could not be reached in time: no network, no name resolution, a refused
    /// certificate, a timeout, a server error. Holds the explanation.
    Unreachable(String),
    /// The server does not accept this computer's access key (revoked, or mistyped).
    KeyRefused,
    /// The server refused the request for good. Holds the stable code of its answer, such as
    /// `keyMismatch` or `unsupportedFormat`.
    Refused(String),
    /// The server's answer is not valid: a damaged or oversized document, an analysis that
    /// breaks the cast's invariants or does not fit the local copy. Holds the explanation.
    Invalid(String),
}

impl fmt::Display for SharedAnalysesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(detail) => {
                write!(f, "the colleagues' server cannot be reached: {detail}")
            }
            Self::KeyRefused => write!(
                f,
                "the colleagues' server does not accept this computer's access key"
            ),
            Self::Refused(code) => write!(f, "the colleagues' server refused it: {code}"),
            Self::Invalid(detail) => {
                write!(f, "the colleagues' server sent something invalid: {detail}")
            }
        }
    }
}

impl std::error::Error for SharedAnalysesError {}

/// What became of a shared analysis offered to the colleagues' server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shared {
    /// The server stored it: it is the first upload of its analysis key.
    Stored,
    /// The server already had an analysis under its key, which stays: the first upload wins.
    AlreadyThere,
}

/// Port: the **colleagues' server**, which keeps shared analyses for the teachers the product
/// owner invites. An adapter implements it over the network; nothing about players or rounds
/// ever goes through it.
pub trait SharedAnalyses {
    /// The shared analysis stored under `key`, or `None` when there is none. The download stops
    /// once `cancellation` is cancelled.
    ///
    /// The adapter checks what it receives as it checks a local file: the size limits, the
    /// document, the key recomputed from its profile and video, the cast's invariants and no
    /// choice of the teacher.
    ///
    /// # Errors
    ///
    /// Returns a [`SharedAnalysesError`] when the server cannot be reached, refuses the key, or
    /// sends something invalid.
    fn find(
        &self,
        key: &AnalysisKey,
        cancellation: &Cancellation,
    ) -> Result<Option<SharedAnalysis>, SharedAnalysesError>;

    /// Offers `analysis` to the server. An analysis already stored under its key stays.
    ///
    /// # Errors
    ///
    /// Returns a [`SharedAnalysesError`] when the server cannot be reached, refuses the key, or
    /// refuses the analysis.
    fn share(&self, analysis: &SharedAnalysis) -> Result<Shared, SharedAnalysesError>;

    /// One page of the community library of `profile`, as `query` asks for it.
    ///
    /// # Errors
    ///
    /// Returns a [`SharedAnalysesError`] when the server cannot be reached, refuses the key, or
    /// sends an invalid page.
    fn browse(
        &self,
        profile: &AnalysisProfile,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, SharedAnalysesError>;
}

/// Why an analysis was not shared.
#[derive(Debug, Clone, PartialEq)]
pub enum ShareAnalysisError {
    /// The analysis cannot be shared: not a youtube.com video, a choice of the teacher, no title,
    /// beyond the limits. It stays on this computer.
    NotShareable(SharedAnalysisError),
    /// The colleagues' server could not take it.
    Server(SharedAnalysesError),
}

impl fmt::Display for ShareAnalysisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotShareable(reason) => write!(f, "the analysis cannot be shared: {reason}"),
            Self::Server(problem) => problem.fmt(f),
        }
    }
}

impl std::error::Error for ShareAnalysisError {}

/// Use case: **analysis sharing**. Offers `extraction`, a cast choreography extraction just
/// made with `profile` of the video identified by `source`, to the colleagues' server through
/// `analyses`. Only what the extraction found goes: never a choice of the teacher, never when
/// the video was danced or extracted.
///
/// # Errors
///
/// Returns [`ShareAnalysisError::NotShareable`], without reaching the server, when the cast is
/// no shared analysis (see [`SharedAnalysis::of_extraction`]), and
/// [`ShareAnalysisError::Server`] when the server could not take it.
pub fn share_analysis<A>(
    analyses: &A,
    profile: &AnalysisProfile,
    source: &VideoSourceId,
    extraction: &Cast,
) -> Result<Shared, ShareAnalysisError>
where
    A: SharedAnalyses + ?Sized,
{
    let shared = SharedAnalysis::of_extraction(profile.clone(), source, extraction.clone())
        .map_err(ShareAnalysisError::NotShareable)?;
    analyses.share(&shared).map_err(ShareAnalysisError::Server)
}

/// The colleagues' server step of preparing a video: what [`obtain_cast`](crate::obtain_cast)
/// needs to ask the server for the analysis of the video, between the choreography store and
/// a local extraction.
///
/// The app gives one only when the computer has an access key and the server did not fail
/// lately; a re-analysis never gives one.
#[derive(Clone, Copy)]
pub struct ColleaguesLookup<'a> {
    analyses: &'a dyn SharedAnalyses,
    profile: &'a AnalysisProfile,
    local_copy: Duration,
    now: ExtractionTime,
    cancellation: &'a Cancellation,
}

impl<'a> ColleaguesLookup<'a> {
    /// Asks `analyses` for the analysis of this app's `profile`, which must fit the local copy
    /// of the video, lasting `local_copy`. An analysis used is dated as extracted `now`. The
    /// download stops once `cancellation` is cancelled.
    #[must_use]
    pub const fn new(
        analyses: &'a dyn SharedAnalyses,
        profile: &'a AnalysisProfile,
        local_copy: Duration,
        now: ExtractionTime,
        cancellation: &'a Cancellation,
    ) -> Self {
        Self {
            analyses,
            profile,
            local_copy,
            now,
            cancellation,
        }
    }

    /// The cast of the shared analysis of `source` that fits the local copy, as if extracted
    /// now, titled `reported_title` when the download reported one; `None` when the server has
    /// none, or `source` is not a youtube.com video, which is never asked for.
    ///
    /// # Errors
    ///
    /// Returns the failure of the server, or [`SharedAnalysesError::Invalid`] when the profile
    /// is not of `sampling_rate` or the analysis does not fit the local copy.
    pub(crate) fn cast_of(
        &self,
        source: &VideoSourceId,
        sampling_rate: FrameRate,
        reported_title: Option<&VideoTitle>,
    ) -> Result<Option<Cast>, SharedAnalysesError> {
        if self.profile.sampling_rate() != sampling_rate {
            return Err(SharedAnalysesError::Invalid(format!(
                "the analysis profile samples at {} fps, the preparation at {} fps",
                self.profile.sampling_rate().frames_per_second(),
                sampling_rate.frames_per_second()
            )));
        }
        let Ok(key) = self.profile.key_of(source) else {
            return Ok(None);
        };
        let Some(analysis) = self.analyses.find(&key, self.cancellation)? else {
            return Ok(None);
        };
        analysis
            .fit(self.profile, source, self.local_copy)
            .map_err(|misfit| SharedAnalysesError::Invalid(misfit.to_string()))?;
        Ok(Some(analysis.into_cast(reported_title, self.now)))
    }
}

impl fmt::Debug for ColleaguesLookup<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ColleaguesLookup")
            .field("profile", &self.profile)
            .field("local_copy", &self.local_copy)
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis_profile::test_support::profile;
    use crate::test_support::{FakeSharedAnalyses, extracted_cast, youtube};
    use crate::{LastDanced, TeacherChoice, TrackId, VideoUrl};

    #[test]
    fn shares_a_fresh_extraction_and_tells_when_it_was_already_there() {
        let server = FakeSharedAnalyses::default();
        assert_eq!(
            share_analysis(&server, &profile(), &youtube(), &extracted_cast()),
            Ok(Shared::Stored)
        );
        let key = profile().key_of(&youtube()).unwrap();
        let stored = server.analyses.borrow().get(&key).cloned().unwrap();
        assert_eq!(stored.cast().video_title(), None);
        assert_eq!(stored.video_title().as_str(), "Kids group dance");
        assert_eq!(
            share_analysis(&server, &profile(), &youtube(), &extracted_cast()),
            Ok(Shared::AlreadyThere)
        );
        assert_eq!(server.shares.get(), 2);
    }

    #[test]
    fn never_offers_a_cast_with_a_teacher_choice() {
        let server = FakeSharedAnalyses::default();
        let danced = extracted_cast()
            .with_last_danced(Some(LastDanced::from_unix_secs(1_799_000_000).unwrap()));
        assert_eq!(
            share_analysis(&server, &profile(), &youtube(), &danced),
            Err(ShareAnalysisError::NotShareable(
                SharedAnalysisError::TeacherChoice(TeacherChoice::LastDanced)
            ))
        );
        let mut chosen = extracted_cast();
        chosen.choose_reference_dancer(TrackId::new(1)).unwrap();
        assert!(matches!(
            share_analysis(&server, &profile(), &youtube(), &chosen),
            Err(ShareAnalysisError::NotShareable(_))
        ));
        assert_eq!(server.shares.get(), 0, "the server is never asked");
    }

    #[test]
    fn never_offers_an_address_that_is_not_a_youtube_video() {
        let server = FakeSharedAnalyses::default();
        let other =
            VideoSourceId::from_url(&VideoUrl::parse("https://school.example/v.mp4").unwrap());
        assert!(matches!(
            share_analysis(&server, &profile(), &other, &extracted_cast()),
            Err(ShareAnalysisError::NotShareable(
                SharedAnalysisError::NotShareable(_)
            ))
        ));
        assert_eq!(server.shares.get(), 0);
    }

    #[test]
    fn reports_a_server_that_cannot_take_the_analysis() {
        for failure in [
            SharedAnalysesError::Unreachable("timeout".into()),
            SharedAnalysesError::KeyRefused,
            SharedAnalysesError::Refused("unsupportedFormat".into()),
        ] {
            let server = FakeSharedAnalyses::failing(failure.clone());
            assert_eq!(
                share_analysis(&server, &profile(), &youtube(), &extracted_cast()),
                Err(ShareAnalysisError::Server(failure))
            );
        }
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            SharedAnalysesError::Unreachable("timeout".into()).to_string(),
            "the colleagues' server cannot be reached: timeout"
        );
        assert_eq!(
            SharedAnalysesError::KeyRefused.to_string(),
            "the colleagues' server does not accept this computer's access key"
        );
        assert_eq!(
            SharedAnalysesError::Refused("keyMismatch".into()).to_string(),
            "the colleagues' server refused it: keyMismatch"
        );
        assert_eq!(
            SharedAnalysesError::Invalid("bad gzip".into()).to_string(),
            "the colleagues' server sent something invalid: bad gzip"
        );
        assert_eq!(
            ShareAnalysisError::NotShareable(SharedAnalysisError::NoTitle).to_string(),
            "the analysis cannot be shared: the cast has no video title"
        );
        assert_eq!(
            ShareAnalysisError::Server(SharedAnalysesError::KeyRefused).to_string(),
            SharedAnalysesError::KeyRefused.to_string()
        );
    }

    #[test]
    fn a_lookup_shows_its_profile_but_not_the_port_in_debug() {
        let server = FakeSharedAnalyses::default();
        let profile = profile();
        let cancellation = Cancellation::new();
        let lookup = ColleaguesLookup::new(
            &server,
            &profile,
            Duration::from_secs(1),
            ExtractionTime::from_unix_secs(0),
            &cancellation,
        );
        let text = format!("{lookup:?}");
        assert!(text.starts_with("ColleaguesLookup {"), "{text}");
        assert!(text.contains("local_copy: 1s"), "{text}");
    }
}
