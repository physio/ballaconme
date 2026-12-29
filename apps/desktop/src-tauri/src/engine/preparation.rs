//! Preparation: getting a reference video ready to dance.

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use body::Confidence;
use choreography::{
    AnalysisKey, AnalysisProfile, BriefCandidates, Cancellation, Cast, CastError, ChoiceCarryOver,
    Choreography, ChoreographyExtractor, ColleaguesLookup, CommunityPage, CommunityQuery,
    DEFAULT_SAMPLING_FPS, DanceSegmentDetector, DanceSegments, DanceTrim, DancerLineup,
    DownloadProgress, ExtractionTime, FrameRate, ObtainedCast, ScreenTimeThreshold, Shared,
    SharedAnalyses, SharedAnalysesError, SharedAnalysis, TrackId, TrackStitching, VideoSourceId,
    VideoThumbnail, VideoTitle, VideoUrl, obtain_cast, reanalyse_cast,
};
use session::{Part, PlayerCount, PlayerParts};

use super::{EnginePorts, analysis_profile};
use crate::ipc::{EventSink, IpcError, PreparationProgress, PreparedChoreography};

/// A local copy of a reference video: a cached video, in use while it lives, or a temporary
/// copy, deleted when it is dropped.
pub trait LocalVideo {
    /// Where the video file is.
    fn path(&self) -> &Path;

    /// The title of the video, as the video source reported it, when known.
    fn title(&self) -> Option<&VideoTitle>;

    /// The picture the video site publishes for the video, as the video source downloaded it,
    /// when there is one. It is kept and deleted with the video.
    fn thumbnail_file(&self) -> Option<&Path>;
}

impl LocalVideo for media::CachedVideo {
    fn path(&self) -> &Path {
        Self::path(self)
    }

    fn title(&self) -> Option<&VideoTitle> {
        Self::title(self)
    }

    fn thumbnail_file(&self) -> Option<&Path> {
        Self::thumbnail_file(self)
    }
}

/// The extraction time of a cast extracted at `now`: the whole seconds since the epoch, or the
/// epoch itself for a clock set before it.
#[must_use]
pub fn extraction_time(now: SystemTime) -> ExtractionTime {
    ExtractionTime::from_unix_secs(
        now.duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    )
}

/// A prepared reference video: its local copy, kept for playback, its cast, and the
/// choreography and detected dance segments of its reference dancer.
#[derive(Debug)]
pub struct Prepared<V> {
    /// The local copy, in use until the preparation is dropped and no candidate snapshot is
    /// being taken from it any more.
    pub video: Arc<V>,
    /// The video source id, under which the cast is stored.
    pub source: VideoSourceId,
    /// The cast of the video, with the reference dancer chosen.
    pub cast: Cast,
    /// The choreography of the reference dancer.
    pub choreography: Choreography,
    /// The detected dance segments of the choreography, before any dance trim.
    pub segments: DanceSegments,
}

impl<V> Prepared<V> {
    /// Chooses the candidate `id` as the reference dancer, and derives its choreography and
    /// dance segments, keypoints being reliable from `threshold` up.
    ///
    /// # Errors
    ///
    /// Returns [`CastError::UnknownCandidate`], and changes nothing, when no candidate is `id`.
    pub fn choose_reference_dancer(
        &mut self,
        id: TrackId,
        threshold: Confidence,
    ) -> Result<(), CastError> {
        self.cast.choose_reference_dancer(id)?;
        self.choreography = self.cast.choreography();
        self.segments = DanceSegmentDetector::new(threshold).detect(&self.choreography);
        Ok(())
    }
}

impl<V> Prepared<V> {
    /// The part of each of `players`: the choreography of their player's dancer (their own in
    /// `lineup`, or the reference dancer), with its detected dance segments, keypoints being
    /// reliable from `threshold` up, and `trim` applied to them as [`PlayerParts::trimmed`]
    /// does: when the players follow different dancers, a player rests until their dancer
    /// enters the trim and after they leave it, and for the whole round when their dancer does
    /// not dance inside it, unless no dancer does, and then everyone dances the whole trim; when
    /// everyone follows one dancer, the trim overrides detection as it always did. Players who
    /// follow the same dancer share the part, which is detected once.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` when a player's dancer is no candidate, `invalidTrim` when
    /// `trim` does not fit the video, and `internal` when the parts do not belong to one video.
    pub fn parts(
        &self,
        lineup: Option<&DancerLineup>,
        players: PlayerCount,
        trim: DanceTrim,
        threshold: Confidence,
    ) -> Result<PlayerParts, IpcError> {
        let reference = self.cast.reference_dancer();
        let detector = DanceSegmentDetector::new(threshold);
        let mut known: Vec<(TrackId, Part)> = Vec::new();
        let mut parts: Vec<Part> = Vec::with_capacity(usize::from(players.get()));
        for index in 0..usize::from(players.get()) {
            let dancer = lineup
                .and_then(|lineup| lineup.dancer_of(index))
                .unwrap_or(reference);
            if let Some((_, part)) = known.iter().find(|(id, _)| *id == dancer) {
                parts.push(part.clone());
                continue;
            }
            let part = if dancer == reference {
                Part::new(self.choreography.clone(), self.segments.clone())?
            } else {
                let choreography = self
                    .cast
                    .choreography_of(dancer)
                    .ok_or(CastError::UnknownCandidate(dancer))?;
                let segments = detector.detect(&choreography);
                Part::new(choreography, segments)?
            };
            known.push((dancer, part.clone()));
            parts.push(part);
        }
        Ok(PlayerParts::trimmed(players, trim, |player| {
            parts[usize::from(player.index())].clone()
        })?)
    }

    /// Replaces the cast with `cast`, the same video's after the teacher joined or separated
    /// candidates, and derives the choreography and dance segments of its reference dancer,
    /// keypoints being reliable from `threshold` up.
    pub fn change_cast(&mut self, cast: Cast, threshold: Confidence) {
        self.cast = cast;
        self.choreography = self.cast.choreography();
        self.segments = DanceSegmentDetector::new(threshold).detect(&self.choreography);
    }
}

/// Prepares the reference video at `url`: takes it from the playback cache, or downloads it
/// (into the cache) when the cache does not hold it whole, gets its cast from the choreography
/// store or by extraction, detects the dance segments of its reference dancer, and finds its
/// brief candidates with the default screen time threshold, for the picker to hide. Keypoints
/// are reliable from `threshold` up. Progress goes to `progress`.
///
/// The cast keeps the title the download reported, and a freshly extracted one the time its
/// extraction finished, for the choreography library. The picture the video site published,
/// made into a video thumbnail, is kept with it, replacing any earlier one, so that preparing a
/// library entry again fills in a missing thumbnail; a thumbnail that cannot be made or kept
/// never fails the preparation. A stored cast is never extracted again:
/// preparing a library entry only downloads the video, and not even that when it is cached. A
/// stored cast whose candidates are the same person is stitched and saved again. When the
/// download fails (the video site refusing it, for example), the stored cast is left as it is.
///
/// A video never prepared on this computer is looked up on the colleagues' server first, when
/// the computer has one that did not fail lately and the video is a youtube.com video: a
/// colleague's shared analysis that fits the local copy saves the extraction. The server only
/// saves time: whatever goes wrong with it, the extraction follows. An analysis extracted here
/// is offered to the server in the background, when analysis sharing is on.
///
/// The UI no longer listening cancels the preparation, since nobody would get its result.
///
/// # Errors
///
/// Returns the error of the step that failed, or `cancelled` once `cancellation` is
/// cancelled. Nothing is prepared then; a video downloaded whole stays in the playback cache.
pub fn prepare<P: EnginePorts + ?Sized>(
    ports: &P,
    url: &VideoUrl,
    threshold: Confidence,
    progress: &dyn EventSink<PreparationProgress>,
    cancellation: &Cancellation,
) -> Result<(Prepared<P::Video>, PreparedChoreography), IpcError> {
    let send = sender(progress, cancellation);
    let source = VideoSourceId::from_url(url);
    let video = local_video(ports, &source, url, &send, cancellation)?;
    if cancellation.is_cancelled() {
        return Err(IpcError::cancelled());
    }
    let thumbnail = announce_video(ports, &video, &send, cancellation);
    let sampling_rate = sampling_rate()?;
    let profile = analysis_profile(sampling_rate)?;
    let on_download = |progress: DownloadProgress| {
        send(PreparationProgress::shared_download(progress));
    };
    let server = ports
        .colleagues()
        .lookup(&on_download)
        .map(|analyses| Announcing {
            analyses,
            send: &send,
        });
    let colleagues = server
        .as_ref()
        .and_then(|server| lookup(ports, server, &profile, &source, video.path(), cancellation));
    let obtained = obtain_cast(
        ports.choreography_store(),
        &source,
        sampling_rate,
        video.title(),
        &TrackStitching::new(threshold),
        colleagues,
        |sampling_rate| extract(ports, &video, threshold, sampling_rate, &send, cancellation),
    )?;
    for problem in obtained.colleagues_problems() {
        // Never the access key: the server's failures do not hold it.
        eprintln!("the colleagues' server was skipped: {problem}");
    }
    offer(ports, &profile, &source, &obtained);
    finish(
        ports,
        source,
        video,
        thumbnail,
        obtained,
        threshold,
        cancellation,
    )
}

/// Re-analyses the library entry of `source`: takes its video from the playback cache, or
/// downloads it again, extracts a fresh cast, carries the teacher's choices over to it from the
/// stored cast and replaces that, then gets it ready to dance as [`prepare`] does. Progress goes
/// to `progress`: the download (none for a cached video), the pose models, the extraction.
///
/// The colleagues' server is never asked: the teacher wants this computer's own analysis. The
/// fresh extraction is offered to it, as [`prepare`] offers one.
///
/// # Errors
///
/// Returns `noChoreography` when nothing is stored for `source`, `storeUnavailable` when the
/// stored cast cannot be read, the error of the step that failed, or `cancelled` once
/// `cancellation` is cancelled. The stored cast is left as it was then.
pub fn reanalyse<P: EnginePorts + ?Sized>(
    ports: &P,
    source: &VideoSourceId,
    threshold: Confidence,
    progress: &dyn EventSink<PreparationProgress>,
    cancellation: &Cancellation,
) -> Result<(Prepared<P::Video>, PreparedChoreography), IpcError> {
    let send = sender(progress, cancellation);
    let previous = ports
        .choreography_store()
        .load(source)?
        .ok_or_else(IpcError::no_choreography)?;
    let video = local_video(ports, source, &source.video_url(), &send, cancellation)?;
    if cancellation.is_cancelled() {
        return Err(IpcError::cancelled());
    }
    let thumbnail = announce_video(ports, &video, &send, cancellation);
    let reanalysed = reanalyse_cast(
        ports.choreography_store(),
        source,
        &previous,
        sampling_rate()?,
        &TrackStitching::new(threshold),
        &ChoiceCarryOver::new(threshold),
        |sampling_rate| {
            let cast = extract(ports, &video, threshold, sampling_rate, &send, cancellation)?;
            if cancellation.is_cancelled() {
                // Not saved: the stored cast stays as it was.
                return Err(IpcError::cancelled());
            }
            Ok(cast.with_video_title(video.title().cloned()))
        },
    )?;
    let carried_over = reanalysed.carried_over();
    let obtained = reanalysed.into_obtained();
    offer(
        ports,
        &analysis_profile(sampling_rate()?)?,
        source,
        &obtained,
    );
    let (prepared, answer) = finish(
        ports,
        source.clone(),
        video,
        thumbnail,
        obtained,
        threshold,
        cancellation,
    )?;
    Ok((prepared, answer.with_carried_over(carried_over)))
}

/// Makes the picture the video site published for `video` into a video thumbnail, and tells the
/// loading screen the video is here, with its title and that thumbnail. Returns the thumbnail,
/// for [`finish`] to keep: a picture that cannot be made into one is skipped.
fn announce_video<P: EnginePorts + ?Sized>(
    ports: &P,
    video: &P::Video,
    send: &dyn Fn(PreparationProgress),
    cancellation: &Cancellation,
) -> Option<VideoThumbnail> {
    let thumbnail = video
        .thumbnail_file()
        .and_then(|published| ports.make_thumbnail(published, cancellation).ok());
    send(PreparationProgress::video_fetched(
        video.title(),
        thumbnail.as_ref(),
    ));
    thumbnail
}

/// The reference video of `source`, at `url`: from the playback cache, without any download,
/// when it holds it whole; downloaded into it otherwise, sending the download progress.
fn local_video<P: EnginePorts + ?Sized>(
    ports: &P,
    source: &VideoSourceId,
    url: &VideoUrl,
    send: &dyn Fn(PreparationProgress),
    cancellation: &Cancellation,
) -> Result<P::Video, IpcError> {
    if let Some(video) = ports.cached_video(source) {
        return Ok(video);
    }
    Ok(ports.fetch_video(url, &mut |downloaded| send(downloaded.into()), cancellation)?)
}

/// The colleagues' server's shared analyses, telling the loading screen when they are asked.
struct Announcing<'a> {
    analyses: Box<dyn SharedAnalyses + 'a>,
    send: &'a dyn Fn(PreparationProgress),
}

impl SharedAnalyses for Announcing<'_> {
    fn find(
        &self,
        key: &AnalysisKey,
        cancellation: &Cancellation,
    ) -> Result<Option<SharedAnalysis>, SharedAnalysesError> {
        (self.send)(PreparationProgress::LookingUpSharedAnalysis);
        self.analyses.find(key, cancellation)
    }

    fn share(&self, analysis: &SharedAnalysis) -> Result<Shared, SharedAnalysesError> {
        self.analyses.share(analysis)
    }

    fn browse(
        &self,
        profile: &AnalysisProfile,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, SharedAnalysesError> {
        self.analyses.browse(profile, query)
    }
}

/// The colleagues' server step of preparing the video of `source`, whose local copy is at
/// `path`: `None` when the video is no youtube.com video, which is never asked for, or its
/// length cannot be read, which an analysis must fit.
fn lookup<'a, P: EnginePorts + ?Sized>(
    ports: &P,
    server: &'a Announcing<'_>,
    profile: &'a AnalysisProfile,
    source: &VideoSourceId,
    path: &Path,
    cancellation: &'a Cancellation,
) -> Option<ColleaguesLookup<'a>> {
    if !source.is_youtube() {
        return None;
    }
    let local_copy = ports.frame_decoder().probe(path).ok()?.duration();
    Some(ColleaguesLookup::new(
        server,
        profile,
        local_copy,
        extraction_time(ports.now()),
        cancellation,
    ))
}

/// Offers the cast choreography extraction just made of the video of `source`, if any, to the
/// colleagues' server, in the background, when analysis sharing is on. A cast that is no shared
/// analysis (not a youtube.com video, no title, too long…) stays on this computer.
fn offer<P: EnginePorts + ?Sized>(
    ports: &P,
    profile: &AnalysisProfile,
    source: &VideoSourceId,
    obtained: &ObtainedCast,
) {
    let colleagues = ports.colleagues();
    if !colleagues.shares() {
        return;
    }
    let Some(extraction) = obtained.extraction() else {
        return;
    };
    if let Ok(analysis) = SharedAnalysis::of_extraction(profile.clone(), source, extraction.clone())
    {
        colleagues.offer(analysis);
    }
}

/// Sends progress to `progress`, cancelling `cancellation` once nobody listens any more.
fn sender<'a>(
    progress: &'a dyn EventSink<PreparationProgress>,
    cancellation: &'a Cancellation,
) -> impl Fn(PreparationProgress) + 'a {
    move |event: PreparationProgress| {
        if progress.send(event).is_err() {
            cancellation.cancel();
        }
    }
}

/// The sampling rate of every extraction.
pub(super) fn sampling_rate() -> Result<FrameRate, IpcError> {
    FrameRate::new(DEFAULT_SAMPLING_FPS).map_err(|error| IpcError::internal(error.to_string()))
}

/// Extracts the cast of `video` at `sampling_rate`, dated now, sending progress to `send`.
fn extract<P: EnginePorts + ?Sized>(
    ports: &P,
    video: &P::Video,
    threshold: Confidence,
    sampling_rate: FrameRate,
    send: &dyn Fn(PreparationProgress),
    cancellation: &Cancellation,
) -> Result<Cast, IpcError> {
    // A lookup on the colleagues' server the teacher cancelled ends here.
    if cancellation.is_cancelled() {
        return Err(IpcError::cancelled());
    }
    send(PreparationProgress::PreparingPoseModels);
    let mut estimator = ports.reference_pose_estimator()?;
    if cancellation.is_cancelled() {
        return Err(IpcError::cancelled());
    }
    let decoder = ports.frame_decoder();
    let mut extractor = ChoreographyExtractor::new(&*decoder, &mut estimator, threshold)
        .with_sampling_rate(sampling_rate)
        .with_appearance(&media::FrameAppearance);
    let cast = extractor.extract(
        video.path(),
        &mut |extracted| send(extracted.into()),
        cancellation,
    )?;
    Ok(cast.with_extraction_time(Some(extraction_time(ports.now()))))
}

/// Gets the cast `obtained` of `video` ready to dance: detects the dance segments of its
/// reference dancer and its brief candidates, and keeps its video `thumbnail`, if any.
fn finish<P: EnginePorts + ?Sized>(
    ports: &P,
    source: VideoSourceId,
    video: P::Video,
    thumbnail: Option<VideoThumbnail>,
    obtained: ObtainedCast,
    threshold: Confidence,
    cancellation: &Cancellation,
) -> Result<(Prepared<P::Video>, PreparedChoreography), IpcError> {
    if cancellation.is_cancelled() {
        return Err(IpcError::cancelled());
    }
    let choreography = obtained.cast().choreography();
    let detector = DanceSegmentDetector::new(threshold);
    let segments = detector.detect(&choreography);
    let brief = BriefCandidates::of(obtained.cast(), detector, ScreenTimeThreshold::default());
    let mut answer = PreparedChoreography::new(
        &source,
        video.path(),
        &obtained,
        &segments,
        &brief,
        threshold,
    );
    if let Some(problem) = thumbnail.and_then(|thumbnail| {
        ports
            .choreography_store()
            .save_thumbnail(&source, &thumbnail)
            .err()
    }) {
        answer.store_problems.push(problem.to_string());
    }
    let prepared = Prepared {
        video: Arc::new(video),
        source,
        cast: obtained.into_cast(),
        choreography,
        segments,
    };
    Ok((prepared, answer))
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use super::*;

    #[test]
    fn dates_an_extraction_in_whole_seconds_since_the_epoch() {
        let now = UNIX_EPOCH + Duration::from_millis(1_798_000_000_999);
        assert_eq!(
            extraction_time(now),
            ExtractionTime::from_unix_secs(1_798_000_000)
        );
        assert_eq!(
            extraction_time(UNIX_EPOCH),
            ExtractionTime::from_unix_secs(0)
        );
    }

    #[test]
    fn dates_an_extraction_at_the_epoch_when_the_clock_is_set_before_it() {
        let before = UNIX_EPOCH - Duration::from_secs(3600);
        assert_eq!(extraction_time(before), ExtractionTime::from_unix_secs(0));
    }
}
