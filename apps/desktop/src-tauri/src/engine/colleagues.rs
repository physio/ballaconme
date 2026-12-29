//! The colleagues' server, as the engine uses it (ADR 0033): a lookup while preparing a video,
//! the analyses a preparation extracts offered in the background, and the server access the
//! game menu's dialog changes.

use std::io;

use choreography::{
    AnalysisKey, AnalysisProfile, Cancellation, CommunityPage, CommunityQuery, DownloadProgress,
    FrameRate, ModelIdentity, Sha256Digest, Shared, SharedAnalyses, SharedAnalysesError,
    SharedAnalysis,
};
use media::ModelArchive;
use sharing::{ColleaguesClient, ConnectError, Connection, ServerInvitation, SwitchError};

use crate::ipc::IpcError;

/// Port: the colleagues' server of this computer. It never makes the game wait: a lookup is only
/// offered when the server may be asked now, and sharing happens in the background.
pub trait Colleagues: Send + Sync {
    /// The shared analyses of the server for one preparation, telling `on_download` how much of
    /// an analysis came; `None` without an access key, or while the server is left alone after
    /// a failure.
    fn lookup<'a>(
        &'a self,
        on_download: &'a dyn Fn(DownloadProgress),
    ) -> Option<Box<dyn SharedAnalyses + 'a>>;

    /// The shared analyses of the server for browsing the community library: as the server's
    /// health allows, or asking it even if it failed a moment ago when the teacher asked again
    /// (`retry`). Without an access key, every request fails as unreachable.
    fn community(&self, retry: bool) -> Box<dyn SharedAnalyses + '_>;

    /// Whether analysis sharing is on: an access key and the switch on.
    fn shares(&self) -> bool;

    /// Queues `analysis` for the server and sends the sharing queue, in the background.
    fn offer(&self, analysis: SharedAnalysis);

    /// Sends the sharing queue in the background, when sharing is on.
    fn send_queue(&self);

    /// The server of this computer, or `None` without one.
    fn connection(&self) -> Option<Connection>;

    /// Connects to the server of `invitation`, which must answer with the key's label.
    ///
    /// # Errors
    ///
    /// As [`ColleaguesClient::connect`].
    fn connect(&self, invitation: ServerInvitation) -> Result<Connection, ConnectError>;

    /// Forgets the server, its access key and the sharing queue.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the access file cannot be deleted.
    fn disconnect(&self) -> io::Result<()>;

    /// Turns analysis sharing on or off; off empties the sharing queue.
    ///
    /// # Errors
    ///
    /// As [`ColleaguesClient::set_sharing`].
    fn set_sharing(&self, sharing: bool) -> Result<Connection, SwitchError>;
}

impl Colleagues for ColleaguesClient {
    fn lookup<'a>(
        &'a self,
        on_download: &'a dyn Fn(DownloadProgress),
    ) -> Option<Box<dyn SharedAnalyses + 'a>> {
        self.available().then(|| {
            Box::new(ReportingLookup {
                client: self,
                on_download,
            }) as Box<dyn SharedAnalyses + 'a>
        })
    }

    fn community(&self, retry: bool) -> Box<dyn SharedAnalyses + '_> {
        Box::new(Browsing {
            client: self,
            retry,
        })
    }

    fn shares(&self) -> bool {
        Self::shares(self)
    }

    fn offer(&self, analysis: SharedAnalysis) {
        self.offer_in_background(analysis);
    }

    fn send_queue(&self) {
        self.send_queue_in_background();
    }

    fn connection(&self) -> Option<Connection> {
        Self::connection(self)
    }

    fn connect(&self, invitation: ServerInvitation) -> Result<Connection, ConnectError> {
        Self::connect(self, invitation)
    }

    fn disconnect(&self) -> io::Result<()> {
        Self::disconnect(self)
    }

    fn set_sharing(&self, sharing: bool) -> Result<Connection, SwitchError> {
        Self::set_sharing(self, sharing)
    }
}

/// The client's shared analyses, telling the progress of a download.
struct ReportingLookup<'a> {
    client: &'a ColleaguesClient,
    on_download: &'a dyn Fn(DownloadProgress),
}

impl SharedAnalyses for ReportingLookup<'_> {
    fn find(
        &self,
        key: &AnalysisKey,
        cancellation: &Cancellation,
    ) -> Result<Option<SharedAnalysis>, SharedAnalysesError> {
        self.client
            .find_reporting(key, cancellation, &|downloaded, total| {
                (self.on_download)(DownloadProgress::new(downloaded, total));
            })
    }

    fn share(&self, analysis: &SharedAnalysis) -> Result<Shared, SharedAnalysesError> {
        self.client.share(analysis)
    }

    fn browse(
        &self,
        profile: &AnalysisProfile,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, SharedAnalysesError> {
        self.client.browse(profile, query)
    }
}

/// The client's shared analyses for browsing the community library, asking the server even
/// during its cool-down when the teacher asked again.
struct Browsing<'a> {
    client: &'a ColleaguesClient,
    retry: bool,
}

impl SharedAnalyses for Browsing<'_> {
    fn find(
        &self,
        key: &AnalysisKey,
        cancellation: &Cancellation,
    ) -> Result<Option<SharedAnalysis>, SharedAnalysesError> {
        self.client.find(key, cancellation)
    }

    fn share(&self, analysis: &SharedAnalysis) -> Result<Shared, SharedAnalysesError> {
        self.client.share(analysis)
    }

    fn browse(
        &self,
        profile: &AnalysisProfile,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, SharedAnalysesError> {
        if self.retry {
            self.client.browse_now(profile, query)
        } else {
            self.client.browse(profile, query)
        }
    }
}

/// The identity of the pose model `model`, from the archive the model store checks.
fn identity_of(model: ModelArchive) -> Result<ModelIdentity, IpcError> {
    ModelIdentity::new(model.name(), Sha256Digest::from_bytes(model.sha256()))
        .map_err(|error| IpcError::internal(error.to_string()))
}

/// The analysis profile of this version of the app, sampling at `sampling_rate`: the cast
/// format the choreography store writes, `RTMPose`-s on the people the person detector of
/// reference videos finds (`YOLOX`-tiny).
///
/// # Errors
///
/// Returns `internal` when the profile cannot be made, which is a bug.
pub fn analysis_profile(sampling_rate: FrameRate) -> Result<AnalysisProfile, IpcError> {
    AnalysisProfile::current(
        storage::FORMAT_VERSION,
        sampling_rate,
        identity_of(ModelArchive::RTMPOSE_S)?,
        identity_of(
            media::PoseEstimatorConfig::reference_video()
                .detector()
                .model(),
        )?,
    )
    .map_err(|error| IpcError::internal(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_the_analyses_with_the_reference_video_models() {
        let rate = FrameRate::new(10.0).unwrap();
        let profile = analysis_profile(rate).unwrap();
        assert_eq!(profile.sampling_rate(), rate);
        assert_eq!(profile.pose_model().name(), "rtmpose-s");
        assert_eq!(profile.person_detector().name(), "yolox-tiny");
        assert_eq!(
            profile.person_detector(),
            &identity_of(ModelArchive::YOLOX_TINY).unwrap()
        );
        assert_ne!(profile.pose_model(), profile.person_detector());
    }

    #[test]
    fn browses_nothing_without_a_server_even_when_the_teacher_retries() {
        let folder = crate::test_support::TempFolder::new();
        let (client, problem) = ColleaguesClient::open(folder.path());
        assert!(problem.is_none());
        let profile = analysis_profile(FrameRate::new(10.0).unwrap()).unwrap();
        for retry in [false, true] {
            let browsed = client
                .community(retry)
                .browse(&profile, &CommunityQuery::first_page());
            assert!(
                matches!(browsed, Err(SharedAnalysesError::Unreachable(_))),
                "{browsed:?}"
            );
        }
        assert!(
            client
                .community(true)
                .find(
                    &profile
                        .key_of(&choreography::VideoSourceId::parse("youtube:cK-nxKOJUY8").unwrap())
                        .unwrap(),
                    &Cancellation::new()
                )
                .is_err()
        );
    }

    #[test]
    fn gives_another_profile_for_another_sampling_rate() {
        let ten = analysis_profile(FrameRate::new(10.0).unwrap()).unwrap();
        let five = analysis_profile(FrameRate::new(5.0).unwrap()).unwrap();
        assert_ne!(ten.id(), five.id());
        assert_eq!(
            ten.id(),
            analysis_profile(FrameRate::new(10.0).unwrap())
                .unwrap()
                .id()
        );
    }
}
