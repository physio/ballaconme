//! The engine behind the IPC commands: preparations and rounds, one at a time.
//!
//! [`Engine`] holds the state shared by the commands and runs the application services of the
//! core crates. It reaches the outside world only through [`EnginePorts`], so that its whole
//! flow, threads included, is tested with fakes; the real adapters are wired in
//! [`crate::system`].
//!
//! Threads: the commands call the engine from Tauri's thread pool (the quick ones from the
//! main thread), and never hold its lock while working. A preparation runs on the thread of
//! its command. A round runs on its own thread (the round runner), next to the two threads of
//! the live pose pipeline; the round session is shared with the `report_playback` command
//! behind a mutex, so that round events leave in the order they happen.

mod colleagues;
mod preparation;
mod round_runner;
mod round_session;

#[cfg(test)]
mod fakes;
#[cfg(test)]
mod tests;

use core::time::Duration;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use body::{Confidence, MostProminentPerson, PoseEstimator, PoseEstimatorError};
use choreography::{
    BriefCandidates, CacheEntry, Cancellation, CandidateJoinError, CandidateJoining, Cast,
    ChoreographyStore, DanceSegmentDetector, DownloadProgress, FrameDecoder, LastDanced,
    ScreenTimeThreshold, SharedAnalysesError, SnapshotError, SnapshotTaker, TrackStitching,
    VideoSourceError, VideoSourceId, VideoThumbnail, VideoUrl, choreography_library,
    community_library, take_candidate_snapshot,
};
use media::{
    CaptureFormat, LivePosePipeline, LiveSettings, PublishedThumbnailError, SharedPlaybackClock,
    ThumbnailError,
};
use scoring::PoseComparison;
use session::{
    Camera, CameraError, FrameAspect, MonotonicClock, PlayerIdentification, PlayerSlots, Round,
    RoundSettings,
};
use sharing::{ServerHealth, ServerInvitation};

pub use colleagues::{Colleagues, analysis_profile};
pub use preparation::{LocalVideo, Prepared};
use round_runner::{RoundRunner, SharedSession, lock};
use round_session::RoundSession;

use crate::ipc::{
    BibColourDto, CameraFormatDto, CameraInfo, CandidateSnapshotDto, CandidatesChanged,
    ChoreographyLibraryDto, ColleaguesServerDto, CommunityDancesDto,
    ConnectColleaguesServerRequest, DanceSegmentDto, DeleteChoreographyRequest, ErrorCode,
    EventSink, IpcError, JoinCandidatesRequest, ListCommunityDancesRequest,
    LoadCandidateSnapshotRequest, LoadCommunityThumbnailRequest, LoadVideoThumbnailRequest,
    MoveDto, PlaybackCacheEmptied, PlaybackReport, PreparationProgress, PrepareChoreographyRequest,
    PreparedChoreography, ReanalyseChoreographyRequest, ReferenceDancerSelected,
    ReferenceMirroringSelected, RoundEventDto, RoundStarted, SelectReferenceDancerRequest,
    SelectReferenceMirroringRequest, SeparateCandidateRequest, SetAnalysisSharingRequest,
    StartRoundRequest, VideoThumbnailDto,
};

/// Port: everything the engine needs from the outside world.
pub trait EnginePorts: Send + Sync + 'static {
    /// A local copy of a reference video. Dropping it deletes the copy. It is shared with the
    /// candidate snapshots being taken from it, so that it is deleted once they are done.
    type Video: LocalVideo + Send + Sync + 'static;
    /// The pose estimator, for reference videos and the live camera.
    type Estimator: PoseEstimator + Send + 'static;
    /// The camera that films the players. It is opened and read on the capture thread.
    type Camera: Camera;

    /// Downloads the reference video at `url` (see [`choreography::VideoSource::fetch`]) and
    /// keeps it in the playback cache, last used now, replacing any earlier copy.
    ///
    /// # Errors
    ///
    /// As [`choreography::VideoSource::fetch`].
    fn fetch_video(
        &self,
        url: &VideoUrl,
        on_progress: &mut dyn FnMut(DownloadProgress),
        cancellation: &Cancellation,
    ) -> Result<Self::Video, VideoSourceError>;

    /// The reference video of `source` from the playback cache, marked as used now, when the
    /// cache holds it whole (a cache hit); `None` otherwise, a damaged copy being deleted.
    fn cached_video(&self, source: &VideoSourceId) -> Option<Self::Video>;

    /// Marks `video` as used now, a round of it having started, so that the playback cache
    /// keeps it the keep time from now.
    fn mark_video_used(&self, video: &Self::Video);

    /// The videos in the playback cache, whole, with their size.
    fn cached_videos(&self) -> Vec<CacheEntry>;

    /// Cleans the playback cache up now, as its policy decides: expired videos, then the least
    /// recently used ones past the size limit. Videos in use are kept. Failures are left for
    /// the next clean-up.
    fn clean_up_video_cache(&self);

    /// Empties the playback cache, but for the videos in use, and returns the bytes freed.
    fn empty_video_cache(&self) -> u64;

    /// Deletes the cached video of `source`, if any and not in use.
    fn forget_cached_video(&self, source: &VideoSourceId);

    /// The choreography store.
    fn choreography_store(&self) -> &dyn ChoreographyStore;

    /// The colleagues' server of this computer.
    fn colleagues(&self) -> &dyn Colleagues;

    /// Makes the picture a video site published for a video, the file `published`, into a
    /// video thumbnail.
    ///
    /// # Errors
    ///
    /// Returns a [`ThumbnailError`] when the picture cannot be made into one.
    fn make_thumbnail(
        &self,
        published: &Path,
        cancellation: &Cancellation,
    ) -> Result<VideoThumbnail, ThumbnailError>;

    /// The picture youtube.com published for the video `source`, fetched into memory, never
    /// written to a file: a tile of the community library shows it.
    ///
    /// # Errors
    ///
    /// Returns a [`PublishedThumbnailError`] when there is none, the site cannot be reached, or
    /// the picture is no video thumbnail.
    fn published_thumbnail(
        &self,
        source: &VideoSourceId,
    ) -> Result<VideoThumbnail, PublishedThumbnailError>;

    /// The wall-clock time now, to date the casts extracted and the rounds started.
    fn now(&self) -> SystemTime;

    /// The frame decoder of local reference videos.
    fn frame_decoder(&self) -> Box<dyn FrameDecoder<Video = Path> + '_>;

    /// The snapshot taker of local reference videos.
    fn snapshot_taker(&self) -> Box<dyn SnapshotTaker<Video = Path> + '_>;

    /// The pose estimator for reference videos, its models downloaded first when missing.
    ///
    /// # Errors
    ///
    /// Returns [`PoseEstimatorError::ModelUnavailable`] when a model cannot be loaded.
    fn reference_pose_estimator(&self) -> Result<Self::Estimator, PoseEstimatorError>;

    /// The pose estimator for the live camera, its models downloaded first when missing.
    ///
    /// # Errors
    ///
    /// Returns [`PoseEstimatorError::ModelUnavailable`] when a model cannot be loaded.
    fn live_pose_estimator(&self) -> Result<Self::Estimator, PoseEstimatorError>;

    /// The names of the cameras, in index order.
    ///
    /// # Errors
    ///
    /// Returns a [`CameraError`] when the cameras cannot be listed.
    fn camera_names(&self) -> Result<Vec<String>, CameraError>;

    /// Opens the camera at `index` and tells its capture format.
    ///
    /// # Errors
    ///
    /// Returns a [`CameraError`] when there is no such camera or it cannot be opened.
    fn open_camera(&self, index: u32) -> Result<(Self::Camera, CaptureFormat), CameraError>;
}

/// The last danced date of a round started at `now`: the whole seconds since the epoch, the
/// epoch itself for a clock set before it, and the latest date for one set too far ahead, so that
/// a wrong clock never stops a round.
#[must_use]
pub fn last_danced(now: SystemTime) -> LastDanced {
    LastDanced::saturating_from_unix_secs(
        now.duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    )
}

/// How the engine runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineSettings {
    /// The confidence threshold of the pose model: keypoints are reliable from it up.
    pub confidence_threshold: Confidence,
    /// The live pose pipeline's settings.
    pub live: LiveSettings,
    /// The shortest capture time between two `livePoses` events sent to the UI. Every frame
    /// is still scored.
    pub live_poses_interval: Duration,
    /// How often the round runner wakes up at least, which sets the precision of the
    /// countdown.
    pub tick: Duration,
    /// How long shutting down waits for a cancelled preparation to end.
    pub shutdown_grace: Duration,
}

impl EngineSettings {
    /// At most 25 `livePoses` events per second: smooth enough to draw skeletons, light on IPC.
    pub const LIVE_POSES_INTERVAL: Duration = Duration::from_millis(40);
    /// The countdown is announced within 10 ms.
    pub const TICK: Duration = Duration::from_millis(10);
    /// A cancelled preparation stops its tools within a few hundred milliseconds.
    pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

    /// The default settings, with the pose model's `confidence_threshold`.
    #[must_use]
    pub fn new(confidence_threshold: Confidence) -> Self {
        Self {
            confidence_threshold,
            live: LiveSettings::default(),
            live_poses_interval: Self::LIVE_POSES_INTERVAL,
            tick: Self::TICK,
            shutdown_grace: Self::SHUTDOWN_GRACE,
        }
    }

    fn assignment(&self) -> MostProminentPerson {
        MostProminentPerson::new(self.confidence_threshold)
    }
}

/// A running round: its session, shared with the playback reports, and its runner thread.
struct RunningRound {
    session: SharedSession,
    runner: RoundRunner,
}

impl RunningRound {
    /// Whether the round is over. Its thread then ends on its own, releasing the camera;
    /// dropping the round waits for it.
    fn is_over(&self) -> bool {
        lock(&self.session).is_over()
    }

    /// Stops the round, if it is not over, and waits for the camera to be released.
    fn stop(self) {
        lock(&self.session).stop();
        self.runner.stop();
    }
}

/// What the engine is busy with.
enum Activity {
    /// Nothing: a preparation or a round may start.
    Idle,
    /// Preparing a reference video, which can be cancelled.
    Preparing(Cancellation),
    /// Opening the camera and loading the pose models of a round.
    StartingRound,
    /// Running a round, or a round that ended but was not cleaned up yet.
    Round(RunningRound),
}

struct State<V> {
    activity: Activity,
    prepared: Option<Prepared<V>>,
    /// Cancels the candidate snapshots being taken from the prepared video: replaced, after
    /// cancelling it, whenever the video is discarded or a round or a preparation starts.
    snapshots: Cancellation,
    shut_down: bool,
}

/// Something to drop once the engine's lock is released, because dropping it waits: a round
/// that ended, whose thread may be releasing the camera, or a reference video to delete.
type Leftovers<V> = (Option<RunningRound>, Option<Prepared<V>>);

impl<V> State<V> {
    /// Fails with `busy` unless nothing runs. A round that ended is taken out, to be dropped
    /// once the lock is released.
    fn ensure_idle(&mut self) -> Result<Option<RunningRound>, IpcError> {
        match &self.activity {
            Activity::Idle => Ok(None),
            Activity::Round(round) if round.is_over() => {
                match core::mem::replace(&mut self.activity, Activity::Idle) {
                    Activity::Round(round) => Ok(Some(round)),
                    _ => Ok(None),
                }
            }
            _ => Err(IpcError::busy()),
        }
    }

    /// Cancels the candidate snapshots being taken: their answers would come too late to be
    /// shown, or would slow down what starts.
    fn cancel_snapshots(&mut self) {
        self.snapshots.cancel();
        self.snapshots = Cancellation::new();
    }

    /// Whether a round is set up or running.
    fn round_runs(&self) -> bool {
        match &self.activity {
            Activity::StartingRound => true,
            Activity::Round(round) => !round.is_over(),
            Activity::Idle | Activity::Preparing(_) => false,
        }
    }
}

/// The engine: prepares reference videos and runs rounds, one at a time.
pub struct Engine<P: EnginePorts> {
    ports: Arc<P>,
    settings: EngineSettings,
    clock: Arc<dyn MonotonicClock + Send + Sync>,
    state: Mutex<State<P::Video>>,
    /// Held while a round is set up, so that `stop_round` waits for it.
    round_setup: Mutex<()>,
}

impl<P: EnginePorts> Engine<P> {
    /// An idle engine using `ports`, running with `settings`, stamping camera frames and
    /// playback reports with `clock`.
    pub fn new(
        ports: P,
        settings: EngineSettings,
        clock: Arc<dyn MonotonicClock + Send + Sync>,
    ) -> Self {
        Self {
            ports: Arc::new(ports),
            settings,
            clock,
            state: Mutex::new(State {
                activity: Activity::Idle,
                prepared: None,
                snapshots: Cancellation::new(),
                shut_down: false,
            }),
            round_setup: Mutex::new(()),
        }
    }

    /// The engine's ports.
    pub fn ports(&self) -> &P {
        &self.ports
    }

    /// `prepare_choreography`: discards the prepared choreography, if any, then prepares the
    /// reference video of `request`, sending progress to `progress`.
    ///
    /// # Errors
    ///
    /// Returns `invalidUrl` first, `busy` while another preparation or a round runs,
    /// `cancelled` after [`cancel_preparation`](Self::cancel_preparation), or the error of
    /// the step that failed.
    pub fn prepare(
        &self,
        request: &PrepareChoreographyRequest,
        progress: &dyn EventSink<PreparationProgress>,
    ) -> Result<PreparedChoreography, IpcError> {
        let url = request.video_url()?;
        self.run_preparation(|ports, threshold, cancellation| {
            preparation::prepare(ports, &url, threshold, progress, cancellation)
        })
    }

    /// `reanalyse_choreography`: discards the prepared choreography, if any, then re-analyses the
    /// request's library entry: downloads its video again, extracts a fresh cast, carries the
    /// teacher's choices over to it and replaces the stored cast with it, then prepares it as
    /// [`prepare`](Self::prepare) does, sending progress to `progress`. It can be cancelled the
    /// same way.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` first when the id is not a video source id, `busy` while another
    /// preparation or a round runs, `noChoreography` when the library has no such entry,
    /// `storeUnavailable` when it cannot be read, `cancelled` after
    /// [`cancel_preparation`](Self::cancel_preparation), or the error of the step that failed.
    /// The stored cast is left as it was then.
    pub fn reanalyse(
        &self,
        request: &ReanalyseChoreographyRequest,
        progress: &dyn EventSink<PreparationProgress>,
    ) -> Result<PreparedChoreography, IpcError> {
        let source = request.video_source_id()?;
        self.run_preparation(|ports, threshold, cancellation| {
            preparation::reanalyse(ports, &source, threshold, progress, cancellation)
        })
    }

    /// Runs `preparation` as the one preparation of the engine, once the prepared choreography,
    /// if any, is discarded, and keeps what it prepared.
    fn run_preparation(
        &self,
        preparation: impl FnOnce(
            &P,
            Confidence,
            &Cancellation,
        )
            -> Result<(Prepared<P::Video>, PreparedChoreography), IpcError>,
    ) -> Result<PreparedChoreography, IpcError> {
        let cancellation = Cancellation::new();
        let leftovers: Leftovers<P::Video> = {
            let mut state = self.lock_state();
            if state.shut_down {
                return Err(IpcError::cancelled());
            }
            let ended_round = state.ensure_idle()?;
            state.activity = Activity::Preparing(cancellation.clone());
            state.cancel_snapshots();
            (ended_round, state.prepared.take())
        };
        // Deletes the video prepared before.
        drop(leftovers);

        let result = preparation(
            &self.ports,
            self.settings.confidence_threshold,
            &cancellation,
        );
        let answer = self.keep_prepared(result, &cancellation);
        // The video just prepared is in use: the clean-up keeps it.
        self.ports.clean_up_video_cache();
        // The analyses the server could not take yet are offered again, in the background.
        self.ports.colleagues().send_queue();
        answer
    }

    /// Keeps what a preparation prepared, unless it was cancelled meanwhile, and ends it.
    fn keep_prepared(
        &self,
        result: Result<(Prepared<P::Video>, PreparedChoreography), IpcError>,
        cancellation: &Cancellation,
    ) -> Result<PreparedChoreography, IpcError> {
        let mut state = self.lock_state();
        state.activity = Activity::Idle;
        let (prepared, answer) = match result {
            Ok(_) if cancellation.is_cancelled() || state.shut_down => {
                drop(state);
                // The result is dropped here: its video is no longer in use.
                return Err(IpcError::cancelled());
            }
            Ok(done) => done,
            Err(error) => return Err(error),
        };
        state.prepared = Some(prepared);
        Ok(answer)
    }

    /// `cancel_preparation`: cancels the preparation in progress, if any.
    pub fn cancel_preparation(&self) {
        if let Activity::Preparing(cancellation) = &self.lock_state().activity {
            cancellation.cancel();
        }
    }

    /// `select_reference_dancer`: chooses the request's candidate as the reference dancer of the
    /// prepared choreography, detects its dance segments, and saves the choice in the
    /// choreography store, so that it is the reference dancer next time too.
    ///
    /// # Errors
    ///
    /// Returns `busy` while preparing or during a round, `noChoreography` when nothing is
    /// prepared, and `invalidRequest` when the track id is no candidate's. Nothing changes then.
    pub fn select_reference_dancer(
        &self,
        request: SelectReferenceDancerRequest,
    ) -> Result<ReferenceDancerSelected, IpcError> {
        let (source, cast, segments) = {
            let mut state = self.lock_state();
            if state.round_runs() || matches!(state.activity, Activity::Preparing(_)) {
                return Err(IpcError::busy());
            }
            let prepared = state
                .prepared
                .as_mut()
                .ok_or_else(IpcError::no_choreography)?;
            prepared
                .choose_reference_dancer(request.track_id(), self.settings.confidence_threshold)?;
            (
                prepared.source.clone(),
                prepared.cast.clone(),
                prepared.segments.clone(),
            )
        };
        let store_problems: Vec<_> = self
            .ports
            .choreography_store()
            .save(&source, &cast)
            .err()
            .into_iter()
            .collect();
        Ok(ReferenceDancerSelected::new(
            &cast,
            &segments,
            &store_problems,
        ))
    }

    /// `select_reference_mirroring`: chooses how the players copy the reference dancer of the
    /// prepared choreography, for every round from now on, and saves the choice in the
    /// choreography store, so that it holds next time too.
    ///
    /// # Errors
    ///
    /// Returns `busy` while preparing or during a round, and `noChoreography` when nothing is
    /// prepared. Nothing changes then.
    pub fn select_reference_mirroring(
        &self,
        request: SelectReferenceMirroringRequest,
    ) -> Result<ReferenceMirroringSelected, IpcError> {
        let (source, cast) = {
            let mut state = self.lock_state();
            if state.round_runs() || matches!(state.activity, Activity::Preparing(_)) {
                return Err(IpcError::busy());
            }
            let prepared = state
                .prepared
                .as_mut()
                .ok_or_else(IpcError::no_choreography)?;
            prepared
                .cast
                .choose_reference_mirroring(request.reference_mirroring());
            (prepared.source.clone(), prepared.cast.clone())
        };
        let store_problems: Vec<_> = self
            .ports
            .choreography_store()
            .save(&source, &cast)
            .err()
            .into_iter()
            .collect();
        Ok(ReferenceMirroringSelected::new(&cast, &store_problems))
    }

    /// `join_candidates`: joins the request's candidates of the prepared choreography into one,
    /// as the teacher tells that they are one person, ranks the candidates again, and saves the
    /// join in the choreography store, so that it holds next time too. A reference dancer
    /// among them becomes the joined candidate. The candidate snapshots being taken are
    /// cancelled, since the candidates changed.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` when the id is not a video source id, when a track id is no
    /// candidate's, or with fewer than two different candidates; `busy` while preparing or
    /// during a round; and `noChoreography` when nothing is prepared, or another video is.
    /// Nothing changes then.
    pub fn join_candidates(
        &self,
        request: &JoinCandidatesRequest,
    ) -> Result<CandidatesChanged, IpcError> {
        let source = request.video_source_id()?;
        let ids = request.track_ids();
        self.change_candidates(&source, |joining, cast| joining.join(cast, &ids))
    }

    /// `separate_candidate`: separates the request's joined candidate of the prepared
    /// choreography again into its parts, exactly as they were, ranks the candidates again, and
    /// saves it in the choreography store. A reference dancer separated stays on the part with
    /// its track id. The candidate snapshots being taken are cancelled.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` when the id is not a video source id, or the track id is no
    /// joined candidate's; `busy` while preparing or during a round; and `noChoreography` when
    /// nothing is prepared, or another video is. Nothing changes then.
    pub fn separate_candidate(
        &self,
        request: &SeparateCandidateRequest,
    ) -> Result<CandidatesChanged, IpcError> {
        let source = request.video_source_id()?;
        let id = request.track_id();
        self.change_candidates(&source, |joining, cast| joining.separate(cast, id))
    }

    /// Changes the candidates of the prepared choreography of `source` with `change`, then
    /// saves the cast, outside the lock.
    fn change_candidates(
        &self,
        source: &VideoSourceId,
        change: impl FnOnce(&CandidateJoining, &Cast) -> Result<Cast, CandidateJoinError>,
    ) -> Result<CandidatesChanged, IpcError> {
        let threshold = self.settings.confidence_threshold;
        let (cast, segments) = {
            let mut state = self.lock_state();
            if state.round_runs() || matches!(state.activity, Activity::Preparing(_)) {
                return Err(IpcError::busy());
            }
            let prepared = state
                .prepared
                .as_mut()
                .filter(|prepared| prepared.source == *source)
                .ok_or_else(IpcError::no_choreography)?;
            let changed = change(&CandidateJoining::new(threshold), &prepared.cast)?;
            prepared.change_cast(changed, threshold);
            let answer = (prepared.cast.clone(), prepared.segments.clone());
            state.cancel_snapshots();
            answer
        };
        let store_problems: Vec<_> = self
            .ports
            .choreography_store()
            .save(source, &cast)
            .err()
            .into_iter()
            .collect();
        let brief = BriefCandidates::of(
            &cast,
            DanceSegmentDetector::new(threshold),
            ScreenTimeThreshold::default(),
        );
        Ok(CandidatesChanged::new(
            &cast,
            &segments,
            &brief,
            threshold,
            &store_problems,
        ))
    }

    /// `discard_choreography`: forgets the prepared choreography, then cleans the playback cache
    /// up: its video, no longer in use, stays cached unless the cache policy deletes it (a video
    /// larger than the cache's size limit, for example).
    ///
    /// # Errors
    ///
    /// Returns `busy` while a round runs.
    pub fn discard(&self) -> Result<(), IpcError> {
        let discarded = {
            let mut state = self.lock_state();
            if state.round_runs() {
                return Err(IpcError::busy());
            }
            state.cancel_snapshots();
            state.prepared.take()
        };
        let had_video = discarded.is_some();
        drop(discarded);
        if had_video {
            self.ports.clean_up_video_cache();
        }
        Ok(())
    }

    /// `empty_playback_cache`: discards the prepared choreography, if any, and empties the
    /// playback cache, so that every video is downloaded again the next time it is prepared.
    /// The choreography library is unchanged. A video still in use elsewhere (a candidate
    /// snapshot finishing) is left for the next clean-up.
    ///
    /// # Errors
    ///
    /// Returns `busy` while preparing or during a round. Nothing changes then.
    pub fn empty_playback_cache(&self) -> Result<PlaybackCacheEmptied, IpcError> {
        let discarded = {
            let mut state = self.lock_state();
            if state.shut_down
                || state.round_runs()
                || matches!(state.activity, Activity::Preparing(_))
            {
                return Err(IpcError::busy());
            }
            state.cancel_snapshots();
            state.prepared.take()
        };
        drop(discarded);
        Ok(PlaybackCacheEmptied::new(self.ports.empty_video_cache()))
    }

    /// `list_choreographies`: the choreography library, in the library order (the most recently
    /// danced first, then the most recently extracted), each entry counting its offered
    /// candidates only and telling whether its video is in the playback cache, with the space
    /// the cache takes. Entries that cannot be read are left out and reported as store problems.
    /// It reads the store and the cache only, so it may run at any time, even during a
    /// preparation or a round.
    pub fn list_choreographies(&self) -> ChoreographyLibraryDto {
        let threshold = self.settings.confidence_threshold;
        let library = choreography_library(
            self.ports.choreography_store(),
            DanceSegmentDetector::new(threshold),
            &TrackStitching::new(threshold),
            ScreenTimeThreshold::default(),
        );
        ChoreographyLibraryDto::new(&library, &self.ports.cached_videos())
    }

    /// `load_video_thumbnail`: the video thumbnail of the request's library entry, as a data
    /// URL, or none when it has none, or it cannot be read (the UI then draws the signature
    /// pose). It reads the store only, so it may run at any time, even during a preparation or
    /// a round.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` when the id is not a video source id.
    pub fn load_video_thumbnail(
        &self,
        request: &LoadVideoThumbnailRequest,
    ) -> Result<VideoThumbnailDto, IpcError> {
        let source = request.video_source_id()?;
        let thumbnail = self
            .ports
            .choreography_store()
            .load_thumbnail(&source)
            .ok()
            .flatten();
        Ok(VideoThumbnailDto::from(thumbnail.as_ref()))
    }

    /// `load_candidate_snapshot`: the candidate snapshot of the request's candidate, cut from
    /// the prepared video now and not kept, or none when the video is not there any more (it
    /// is not the prepared one, it was discarded, or a preparation or a round runs), the
    /// candidate is never seen clearly, or taking it failed or was cancelled: the UI then draws
    /// the skeleton. The prepared video is deleted once the snapshot is taken, if it was
    /// discarded meanwhile, which cancels taking it.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` when the id is not a video source id, or the track id is no
    /// candidate's of the prepared video.
    pub fn load_candidate_snapshot(
        &self,
        request: &LoadCandidateSnapshotRequest,
    ) -> Result<CandidateSnapshotDto, IpcError> {
        let source = request.video_source_id()?;
        let id = request.track_id();
        let (video, cast, cancellation) = {
            let state = self.lock_state();
            if state.shut_down
                || state.round_runs()
                || matches!(state.activity, Activity::Preparing(_))
            {
                return Ok(CandidateSnapshotDto::none());
            }
            let Some(prepared) = state
                .prepared
                .as_ref()
                .filter(|prepared| prepared.source == source)
            else {
                return Ok(CandidateSnapshotDto::none());
            };
            (
                Arc::clone(&prepared.video),
                prepared.cast.clone(),
                state.snapshots.clone(),
            )
        };
        let snapshot_taker = self.ports.snapshot_taker();
        let taken = take_candidate_snapshot(
            &*snapshot_taker,
            video.path(),
            &cast,
            id,
            self.settings.confidence_threshold,
            &cancellation,
        );
        match taken {
            Ok(snapshot) if !cancellation.is_cancelled() => {
                Ok(CandidateSnapshotDto::from(snapshot.as_ref()))
            }
            Err(error @ SnapshotError::UnknownCandidate(_)) => {
                Err(IpcError::new(ErrorCode::InvalidRequest, error.to_string()))
            }
            Ok(_) | Err(_) => Ok(CandidateSnapshotDto::none()),
        }
    }

    /// `delete_choreography`: deletes the request's entry from the choreography library, and its
    /// video from the playback cache. When it is the prepared choreography, that is discarded
    /// too, so that a later choice of the teacher does not store it again. Deleting an entry that
    /// is not there does nothing.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` when the id is not a video source id, `busy` while preparing
    /// or during a round, and `storeUnavailable` when the entry cannot be deleted. Nothing
    /// changes then.
    pub fn delete_choreography(&self, request: &DeleteChoreographyRequest) -> Result<(), IpcError> {
        let source = request.video_source_id()?;
        let discarded = {
            let mut state = self.lock_state();
            if state.round_runs() || matches!(state.activity, Activity::Preparing(_)) {
                return Err(IpcError::busy());
            }
            // Under the lock, so that no preparation saves the cast again meanwhile.
            self.ports.choreography_store().delete(&source)?;
            if state
                .prepared
                .as_ref()
                .is_some_and(|prepared| prepared.source == source)
            {
                state.cancel_snapshots();
                state.prepared.take()
            } else {
                None
            }
        };
        // The prepared video, if it was the deleted one, is no longer in use.
        drop(discarded);
        self.ports.forget_cached_video(&source);
        Ok(())
    }

    /// `list_cameras`: the cameras the players can be filmed with.
    ///
    /// # Errors
    ///
    /// Returns `cameraFailed` when the cameras cannot be listed.
    pub fn list_cameras(&self) -> Result<Vec<CameraInfo>, IpcError> {
        Ok(CameraInfo::all(self.ports.camera_names()?))
    }

    /// `start_round`: opens the camera, starts the live pose pipeline and the round of the
    /// prepared choreography, which counts down. Each player dances the part of their player's
    /// dancer, the request's or the reference dancer, compared with the reference mirroring of
    /// the cast. Round events go to `events`, possibly before this returns. Once the round has
    /// started, the request's dancer line-up is kept with the cast (as given, even when every
    /// player follows one dancer; none without one; left as it was by a round of one player),
    /// so that the next preparation of the video starts with it,
    /// and so is the time it started, as when the video was last danced, for the library order;
    /// the cast is saved in the choreography store when either changed. A store failure is
    /// reported in the answer's store problems and never stops the round.
    ///
    /// # Errors
    ///
    /// Returns `invalidTrim` or `invalidSettings` (including a number of players other than
    /// 1 to 4, or of dancers other than the players) for a bad request, `invalidRequest` for a
    /// dancer who is no candidate, `busy` while a preparation or another round runs,
    /// `noChoreography`, `noDanceSegment`, or the camera or pose model error. Nothing is left
    /// running, and nothing is saved, then.
    pub fn start_round(
        &self,
        request: &StartRoundRequest,
        events: Arc<dyn EventSink<RoundEventDto>>,
    ) -> Result<RoundStarted, IpcError> {
        let _setup = match self.round_setup.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(IpcError::busy()),
        };
        let trim = request.dance_trim()?;
        let slots = request.player_slots()?;
        let players = slots.players();
        let lineup = request.dancer_lineup(players)?;
        let base = RoundSettings::new(PoseComparison::new(self.settings.confidence_threshold));
        let settings = request.round_settings(base)?;
        let (round, ended_round) = {
            let mut state = self.lock_state();
            if state.shut_down {
                return Err(IpcError::busy());
            }
            let ended_round = state.ensure_idle()?;
            let prepared = state
                .prepared
                .as_ref()
                .ok_or_else(IpcError::no_choreography)?;
            let parts = prepared.parts(
                lineup.as_ref(),
                players,
                trim,
                self.settings.confidence_threshold,
            )?;
            let settings = settings.with_mirroring(prepared.cast.reference_mirroring());
            let round = Round::with_parts(parts, settings)?;
            state.activity = Activity::StartingRound;
            state.cancel_snapshots();
            (round, ended_round)
        };
        drop(ended_round);

        let segments = round.segments().clone();
        let started = self.open_round(round, slots, request.camera_index(), events);
        let danced = last_danced(self.ports.now());
        let (mut answer, to_save, video) = {
            let mut state = self.lock_state();
            match started {
                Ok((running, mut answer)) => {
                    answer.dance_segments = DanceSegmentDto::all(&segments);
                    if state.shut_down {
                        state.activity = Activity::Idle;
                        drop(state);
                        running.stop();
                        return Ok(answer);
                    }
                    state.activity = Activity::Round(running);
                    let to_save = state.prepared.as_mut().and_then(|prepared| {
                        // The line-up is kept as given, even when everyone follows one
                        // dancer: that is the teacher's choice too, which a round without a
                        // line-up clears. A round of one player says nothing about whom several
                        // players follow, so it leaves the kept line-up as it is.
                        let lineup_changed =
                            players.get() >= 2 && prepared.cast.dancer_lineup() != lineup.as_ref();
                        if lineup_changed {
                            let chosen = prepared.cast.choose_dancer_lineup(lineup);
                            debug_assert!(
                                chosen.is_ok(),
                                "every dancer is a candidate: the round was set up with them"
                            );
                        }
                        let date_changed = prepared.cast.last_danced() != Some(danced);
                        prepared.cast.mark_danced(danced);
                        (lineup_changed || date_changed)
                            .then(|| (prepared.source.clone(), prepared.cast.clone()))
                    });
                    let video = state
                        .prepared
                        .as_ref()
                        .map(|prepared| Arc::clone(&prepared.video));
                    (answer, to_save, video)
                }
                Err(error) => {
                    state.activity = Activity::Idle;
                    return Err(error);
                }
            }
        };
        if let Some((source, cast)) = to_save
            && let Err(problem) = self.ports.choreography_store().save(&source, &cast)
        {
            answer.store_problems.push(problem.to_string());
        }
        // Danced now: the playback cache keeps the video the keep time from now.
        if let Some(video) = video {
            self.ports.mark_video_used(&video);
        }
        Ok(answer)
    }

    /// Loads the live pose estimator, opens the camera at `camera_index` with the live pose
    /// pipeline, and starts the round runner, identifying the players by `slots`. The answer's
    /// dance segments and store problems are left empty.
    fn open_round(
        &self,
        round: Round,
        slots: PlayerSlots,
        camera_index: u32,
        events: Arc<dyn EventSink<RoundEventDto>>,
    ) -> Result<(RunningRound, RoundStarted), IpcError> {
        let estimator = self.ports.live_pose_estimator()?;
        let clock = SharedPlaybackClock::new(Arc::clone(&self.clock));
        let format = Arc::new(Mutex::new(None));
        let live = match slots {
            PlayerSlots::Zones(_) => self.settings.live,
            PlayerSlots::Bibs(_) => self
                .settings
                .live
                .sampling_torso_colours(self.settings.confidence_threshold),
        };
        let pipeline = {
            let ports = Arc::clone(&self.ports);
            let format = Arc::clone(&format);
            LivePosePipeline::start(
                move || {
                    let (camera, opened) = ports.open_camera(camera_index)?;
                    *format.lock().unwrap_or_else(PoisonError::into_inner) = Some(opened);
                    Ok(camera)
                },
                estimator,
                clock.clone(),
                live,
            )?
        };
        let format = format
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or_else(|| IpcError::internal("the camera opened without a capture format"))?;
        let aspect = FrameAspect::of(format.width(), format.height())
            .map_err(|error| IpcError::internal(error.to_string()))?;
        let identification = PlayerIdentification::new(&slots, aspect, self.settings.assignment());
        let answer = RoundStarted {
            dance_segments: Vec::new(),
            moves: MoveDto::all(round.moves()),
            countdown_secs: round.settings().countdown().duration().as_secs_f64(),
            players: round.players().get(),
            bibs: BibColourDto::of(&slots),
            camera: CameraFormatDto::from(format),
            store_problems: Vec::new(),
            resting_players: round
                .parts()
                .resting_players()
                .map(session::Player::index)
                .collect(),
        };
        let session = Arc::new(Mutex::new(RoundSession::new(
            round,
            clock.clone(),
            events,
            identification,
            self.settings.live_poses_interval,
        )));
        let runner = RoundRunner::start(Arc::clone(&session), pipeline, clock, self.settings.tick)?;
        Ok((RunningRound { session, runner }, answer))
    }

    /// `report_playback`: applies what the `<video>` element just did to the running round.
    /// Ignored when no round runs.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` when the report's position is negative or not finite.
    pub fn report_playback(&self, report: PlaybackReport) -> Result<(), IpcError> {
        report.position()?;
        let session = match &self.lock_state().activity {
            Activity::Round(round) => Arc::clone(&round.session),
            _ => return Ok(()),
        };
        lock(&session).report_playback(report)
    }

    /// `stop_round`: stops the round, if any, and waits for the camera to be released, then
    /// cleans the playback cache up. A round being set up is stopped once it has started.
    pub fn stop_round(&self) {
        let _setup = self
            .round_setup
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let round = {
            let mut state = self.lock_state();
            match core::mem::replace(&mut state.activity, Activity::Idle) {
                Activity::Round(round) => Some(round),
                other => {
                    state.activity = other;
                    None
                }
            }
        };
        if let Some(round) = round {
            round.stop();
            self.ports.clean_up_video_cache();
        }
    }

    /// `get_colleagues_server`: the colleagues' server of this computer, without its access key.
    pub fn colleagues_server(&self) -> ColleaguesServerDto {
        self.ports.colleagues().connection().into()
    }

    /// `connect_colleagues_server`: connects to the server of the request's invitation, which
    /// must answer with its access key's label, and keeps it, replacing any other. The sharing
    /// switch stays as it was, on for a first server. It may run during a preparation or a
    /// round: the next preparation uses the server.
    ///
    /// # Errors
    ///
    /// Returns `invalidInvitation` for a text that is no invitation, `network` when the server
    /// cannot be reached, `accessKeyRefused` when it does not know the key,
    /// `serverIncompatible` when the address is no colleagues' server of this version, and
    /// `storeUnavailable` when the access cannot be kept. Nothing changes then.
    pub fn connect_colleagues_server(
        &self,
        request: &ConnectColleaguesServerRequest,
    ) -> Result<ColleaguesServerDto, IpcError> {
        let invitation = ServerInvitation::parse(&request.invitation)?;
        let connection = self.ports.colleagues().connect(invitation)?;
        self.ports.colleagues().send_queue();
        Ok(connection.into())
    }

    /// `disconnect_colleagues_server`: forgets the colleagues' server, its access key and the
    /// analyses waiting to be shared. Without a server, does nothing.
    ///
    /// # Errors
    ///
    /// Returns `storeUnavailable` when the access file cannot be deleted; the server is
    /// forgotten until the app closes anyway.
    pub fn disconnect_colleagues_server(&self) -> Result<(), IpcError> {
        self.ports.colleagues().disconnect().map_err(|error| {
            IpcError::new(
                ErrorCode::StoreUnavailable,
                format!("the colleagues' server cannot be forgotten: {error}"),
            )
        })
    }

    /// `set_analysis_sharing`: turns analysis sharing on or off. Off, the analyses waiting to be
    /// shared are forgotten; on, they are offered again at once.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` without a colleagues' server, and `storeUnavailable` when the
    /// switch cannot be kept. Nothing changes then.
    pub fn set_analysis_sharing(
        &self,
        request: SetAnalysisSharingRequest,
    ) -> Result<ColleaguesServerDto, IpcError> {
        let connection = self.ports.colleagues().set_sharing(request.sharing)?;
        self.ports.colleagues().send_queue();
        Ok(connection.into())
    }

    /// `list_community_dances`: one page of the community library of this app's analysis
    /// profile (ADR 0033), each entry telling whether its video is already in the choreography
    /// library (a file check, never a read of every stored cast), or why there is none: no
    /// server, the server unreachable (or failed a moment ago), the key refused. A refused key
    /// or a failure a moment ago is told without asking the server again, unless the request
    /// retries. It reads the store's names only, so it may run at any time.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` for page 0 or an overlong search.
    pub fn list_community_dances(
        &self,
        request: &ListCommunityDancesRequest,
    ) -> Result<CommunityDancesDto, IpcError> {
        let query = request.query()?;
        let colleagues = self.ports.colleagues();
        let Some(connection) = colleagues.connection() else {
            return Ok(CommunityDancesDto::NotConnected);
        };
        if connection.health == ServerHealth::KeyRefused && !request.retry {
            return Ok(CommunityDancesDto::KeyRefused);
        }
        let profile = analysis_profile(preparation::sampling_rate()?)?;
        let store = self.ports.choreography_store();
        let listed = community_library(
            &*colleagues.community(request.retry),
            &profile,
            &query,
            |source| store.contains(source),
        );
        match listed {
            Ok(library) => Ok(CommunityDancesDto::from(&library)),
            Err(SharedAnalysesError::KeyRefused) => Ok(CommunityDancesDto::KeyRefused),
            Err(problem) => {
                // Never the access key: the server's failures do not hold it.
                eprintln!("the community library could not be listed: {problem}");
                Ok(CommunityDancesDto::Unreachable)
            }
        }
    }

    /// `load_community_thumbnail`: the picture youtube.com published for the request's video,
    /// fetched now into memory and answered as a data URL, never kept on this computer; none
    /// when there is none or it cannot be had (the tile then shows an empty frame). It may run
    /// at any time.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest`, without any network, when the id is not a youtube.com video's.
    pub fn load_community_thumbnail(
        &self,
        request: &LoadCommunityThumbnailRequest,
    ) -> Result<VideoThumbnailDto, IpcError> {
        let source = request.video_source_id()?;
        match self.ports.published_thumbnail(&source) {
            Ok(thumbnail) => Ok(VideoThumbnailDto::from(Some(&thumbnail))),
            Err(PublishedThumbnailError::Missing(_)) => Ok(VideoThumbnailDto::from(None)),
            Err(problem) => {
                eprintln!("a published picture was not loaded: {problem}");
                Ok(VideoThumbnailDto::from(None))
            }
        }
    }

    /// Offers the analyses waiting to be shared to the colleagues' server, in the background:
    /// at start, when sharing is on.
    pub fn send_sharing_queue(&self) {
        self.ports.colleagues().send_queue();
    }

    /// Shuts the engine down when the app exits: cancels the preparation and waits briefly for
    /// it to end, stops the round, releasing the camera, and lets go of the prepared video,
    /// which the playback cache keeps as its policy decides.
    /// Every command fails or does nothing afterwards.
    pub fn shut_down(&self) {
        {
            let mut state = self.lock_state();
            state.shut_down = true;
            state.cancel_snapshots();
            if let Activity::Preparing(cancellation) = &state.activity {
                cancellation.cancel();
            }
        }
        let deadline = Instant::now() + self.settings.shutdown_grace;
        while matches!(self.lock_state().activity, Activity::Preparing(_))
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        self.stop_round();
        let prepared = self.lock_state().prepared.take();
        drop(prepared);
    }

    fn lock_state(&self) -> MutexGuard<'_, State<P::Video>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
