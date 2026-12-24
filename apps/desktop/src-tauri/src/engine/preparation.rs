//! Preparation: getting a reference video ready to dance.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use body::Confidence;
use choreography::{
    Cancellation, Cast, CastError, Choreography, ChoreographyExtractor, DEFAULT_SAMPLING_FPS,
    DanceSegmentDetector, DanceSegments, ExtractionTime, FrameRate, TrackId, TrackStitching,
    VideoSourceId, VideoTitle, VideoUrl, obtain_cast,
};

use super::EnginePorts;
use crate::ipc::{EventSink, IpcError, PreparationProgress, PreparedChoreography};

/// A local copy of a reference video. Dropping it deletes the copy.
pub trait LocalVideo {
    /// Where the video file is.
    fn path(&self) -> &Path;

    /// The title of the video, as the video source reported it, when known.
    fn title(&self) -> Option<&VideoTitle>;
}

impl LocalVideo for media::CachedVideo {
    fn path(&self) -> &Path {
        Self::path(self)
    }

    fn title(&self) -> Option<&VideoTitle> {
        Self::title(self)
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
    /// The local copy, deleted when the preparation is dropped.
    pub video: V,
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

/// Prepares the reference video at `url`: downloads it, gets its cast from the choreography
/// store or by extraction, and detects the dance segments of its reference dancer. Keypoints
/// are reliable from `threshold` up. Progress goes to `progress`.
///
/// The cast keeps the title the download reported, and a freshly extracted one the time its
/// extraction finished, for the choreography library. A stored cast is never extracted again:
/// preparing a library entry only downloads the video. A stored cast whose candidates are the
/// same person is stitched and saved again. When the download fails (the video site
/// refusing it, for example), the stored cast is left as it is.
///
/// The UI no longer listening cancels the preparation, since nobody would get its result.
///
/// # Errors
///
/// Returns the error of the step that failed, or `cancelled` once `cancellation` is
/// cancelled. Nothing is kept then: the local copy is deleted.
pub fn prepare<P: EnginePorts + ?Sized>(
    ports: &P,
    url: &VideoUrl,
    threshold: Confidence,
    progress: &dyn EventSink<PreparationProgress>,
    cancellation: &Cancellation,
) -> Result<(Prepared<P::Video>, PreparedChoreography), IpcError> {
    let send = |event: PreparationProgress| {
        if progress.send(event).is_err() {
            cancellation.cancel();
        }
    };
    let source = VideoSourceId::from_url(url);
    let video = ports.fetch_video(url, &mut |downloaded| send(downloaded.into()), cancellation)?;
    if cancellation.is_cancelled() {
        return Err(IpcError::cancelled());
    }
    let sampling_rate = FrameRate::new(DEFAULT_SAMPLING_FPS)
        .map_err(|error| IpcError::internal(error.to_string()))?;
    let obtained = obtain_cast(
        ports.choreography_store(),
        &source,
        sampling_rate,
        video.title(),
        &TrackStitching::new(threshold),
        |sampling_rate| -> Result<Cast, IpcError> {
            send(PreparationProgress::PreparingPoseModels);
            let mut estimator = ports.reference_pose_estimator()?;
            if cancellation.is_cancelled() {
                return Err(IpcError::cancelled());
            }
            let decoder = ports.frame_decoder();
            let mut extractor = ChoreographyExtractor::new(&*decoder, &mut estimator, threshold)
                .with_sampling_rate(sampling_rate);
            let cast = extractor.extract(
                video.path(),
                &mut |extracted| send(extracted.into()),
                cancellation,
            )?;
            Ok(cast.with_extraction_time(Some(extraction_time(ports.now()))))
        },
    )?;
    if cancellation.is_cancelled() {
        return Err(IpcError::cancelled());
    }
    let choreography = obtained.cast().choreography();
    let segments = DanceSegmentDetector::new(threshold).detect(&choreography);
    let answer = PreparedChoreography::new(&source, video.path(), &obtained, &segments);
    let prepared = Prepared {
        video,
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
