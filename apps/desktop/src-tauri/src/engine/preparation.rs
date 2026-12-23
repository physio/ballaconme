//! Preparation: getting a reference video ready to dance.

use std::path::Path;

use body::Confidence;
use choreography::{
    Cancellation, Choreography, ChoreographyExtractor, DEFAULT_SAMPLING_FPS, DanceSegmentDetector,
    DanceSegments, FrameRate, MostProminentPerson, VideoSourceId, VideoUrl, obtain_choreography,
};

use super::EnginePorts;
use crate::ipc::{EventSink, IpcError, PreparationProgress, PreparedChoreography};

/// A local copy of a reference video. Dropping it deletes the copy.
pub trait LocalVideo {
    /// Where the video file is.
    fn path(&self) -> &Path;
}

impl LocalVideo for media::CachedVideo {
    fn path(&self) -> &Path {
        Self::path(self)
    }
}

/// A prepared reference video: its local copy, kept for playback, its choreography and its
/// detected dance segments.
#[derive(Debug)]
pub struct Prepared<V> {
    /// The local copy, deleted when the preparation is dropped.
    pub video: V,
    /// The choreography of the video.
    pub choreography: Choreography,
    /// The detected dance segments, before any dance trim.
    pub segments: DanceSegments,
}

/// Prepares the reference video at `url`: downloads it, gets its choreography from the
/// choreography store or by extraction, and detects its dance segments. Keypoints are reliable
/// from `threshold` up. Progress goes to `progress`.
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
    let obtained = obtain_choreography(
        ports.choreography_store(),
        &source,
        sampling_rate,
        |sampling_rate| -> Result<Choreography, IpcError> {
            send(PreparationProgress::PreparingPoseModels);
            let mut estimator = ports.reference_pose_estimator()?;
            if cancellation.is_cancelled() {
                return Err(IpcError::cancelled());
            }
            let decoder = ports.frame_decoder();
            let mut extractor = ChoreographyExtractor::new(&*decoder, &mut estimator)
                .with_sampling_rate(sampling_rate);
            Ok(extractor.extract(
                video.path(),
                &mut MostProminentPerson::new(threshold),
                &mut |extracted| send(extracted.into()),
                cancellation,
            )?)
        },
    )?;
    if cancellation.is_cancelled() {
        return Err(IpcError::cancelled());
    }
    let segments = DanceSegmentDetector::new(threshold).detect(obtained.choreography());
    let answer = PreparedChoreography::new(&source, video.path(), &obtained, &segments);
    let prepared = Prepared {
        video,
        choreography: obtained.into_choreography(),
        segments,
    };
    Ok((prepared, answer))
}
