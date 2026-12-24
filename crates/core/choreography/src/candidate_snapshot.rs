//! Candidate snapshots: a small picture of each candidate, cropped from a frame of the local
//! copy of the reference video, so that the teacher recognises who is who when choosing the
//! reference dancer. They are held in memory only, and the snapshot taker port makes them.

use core::fmt;

use body::Confidence;

use crate::jpeg;
use crate::{
    Cancellation, Cast, FrameSize, SnapshotCrop, SnapshotHighlight, SnapshotPlan, Timestamp,
    TrackId,
};

/// Why some bytes are not a valid [`SnapshotPicture`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotPictureError {
    /// The picture holds more bytes than [`SnapshotPicture::MAX_BYTES`].
    TooLarge {
        /// How many bytes it holds.
        bytes: usize,
    },
    /// The bytes are not a complete JPEG image, or its size cannot be read.
    NotJpeg,
    /// The picture has no pixels, or a side longer than [`SnapshotPicture::MAX_SIDE`].
    BadSize {
        /// Its width, in pixels.
        width: u16,
        /// Its height, in pixels.
        height: u16,
    },
}

impl fmt::Display for SnapshotPictureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { bytes } => write!(
                f,
                "the candidate snapshot holds {bytes} bytes, more than {}",
                SnapshotPicture::MAX_BYTES
            ),
            Self::NotJpeg => write!(f, "the candidate snapshot is not a complete JPEG image"),
            Self::BadSize { width, height } => write!(
                f,
                "the candidate snapshot is {width}×{height} pixels, not between 1 and {} a side",
                SnapshotPicture::MAX_SIDE
            ),
        }
    }
}

impl std::error::Error for SnapshotPictureError {}

/// The picture of a candidate snapshot: a small JPEG image cut from a frame of the reference
/// video. It is held in memory only.
///
/// Invariants, established on construction: the bytes are a complete JPEG image (they start
/// with its start marker, end with its end marker, and give its size before its picture data)
/// of at most [`MAX_BYTES`](Self::MAX_BYTES) bytes, between 1 and
/// [`MAX_SIDE`](Self::MAX_SIDE) pixels a side. The picture data itself is not decoded.
#[derive(Clone, PartialEq, Eq)]
pub struct SnapshotPicture {
    jpeg: Vec<u8>,
    width: u16,
    height: u16,
}

impl SnapshotPicture {
    /// The largest picture kept, in bytes: a snapshot 240 pixels tall is far below it.
    pub const MAX_BYTES: usize = 48 * 1024;

    /// The longest side of a picture kept, in pixels.
    pub const MAX_SIDE: u16 = 480;

    /// The picture whose JPEG image is `jpeg`.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotPictureError::TooLarge`] for more than
    /// [`MAX_BYTES`](Self::MAX_BYTES) bytes, [`SnapshotPictureError::NotJpeg`] when the bytes
    /// are not a complete JPEG image or its size cannot be read, and
    /// [`SnapshotPictureError::BadSize`] when it has no pixels or a side longer than
    /// [`MAX_SIDE`](Self::MAX_SIDE).
    pub fn from_jpeg(jpeg: Vec<u8>) -> Result<Self, SnapshotPictureError> {
        if jpeg.len() > Self::MAX_BYTES {
            return Err(SnapshotPictureError::TooLarge { bytes: jpeg.len() });
        }
        if !jpeg::is_complete(&jpeg) {
            return Err(SnapshotPictureError::NotJpeg);
        }
        let (width, height) = jpeg::size(&jpeg).ok_or(SnapshotPictureError::NotJpeg)?;
        let fits = |side: u16| (1..=Self::MAX_SIDE).contains(&side);
        if !fits(width) || !fits(height) {
            return Err(SnapshotPictureError::BadSize { width, height });
        }
        Ok(Self {
            jpeg,
            width,
            height,
        })
    }

    /// The JPEG image.
    #[must_use]
    pub fn as_jpeg(&self) -> &[u8] {
        &self.jpeg
    }

    /// Its width, in pixels.
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }

    /// Its height, in pixels.
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }
}

impl fmt::Debug for SnapshotPicture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SnapshotPicture")
            .field("bytes", &self.jpeg.len())
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

/// A small picture of one candidate, so that the teacher recognises who is who: the snapshot
/// crop of the frame at their snapshot moment, with the snapshot highlight when another
/// candidate is close by. Held in memory only: never stored, logged or sent anywhere.
#[derive(Debug, Clone, PartialEq)]
pub struct CandidateSnapshot {
    picture: SnapshotPicture,
    highlight: Option<SnapshotHighlight>,
}

impl CandidateSnapshot {
    /// The snapshot showing `picture`, with `highlight` when another candidate is close by.
    #[must_use]
    pub const fn new(picture: SnapshotPicture, highlight: Option<SnapshotHighlight>) -> Self {
        Self { picture, highlight }
    }

    /// The picture.
    #[must_use]
    pub const fn picture(&self) -> &SnapshotPicture {
        &self.picture
    }

    /// Where the candidate is in the picture, when another candidate is close by.
    #[must_use]
    pub const fn highlight(&self) -> Option<SnapshotHighlight> {
        self.highlight
    }
}

/// Why a candidate snapshot could not be taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotError {
    /// No candidate has the track id asked for.
    UnknownCandidate(TrackId),
    /// The program the snapshot taker relies on is not installed.
    ToolMissing,
    /// The video cannot be read: missing, corrupted, or without a video stream. Holds the
    /// snapshot taker's explanation.
    Unreadable(String),
    /// Taking it was cancelled.
    Cancelled,
    /// Any other failure. Holds the snapshot taker's explanation.
    Failed(String),
    /// The snapshot taker made no valid picture.
    Invalid(SnapshotPictureError),
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCandidate(id) => write!(f, "no candidate is called {id}"),
            Self::ToolMissing => write!(f, "the snapshot tool is not installed"),
            Self::Unreadable(detail) => write!(f, "the video cannot be read: {detail}"),
            Self::Cancelled => write!(f, "taking the candidate snapshot was cancelled"),
            Self::Failed(detail) => {
                write!(f, "the candidate snapshot could not be taken: {detail}")
            }
            Self::Invalid(error) => write!(f, "no valid candidate snapshot was made: {error}"),
        }
    }
}

impl std::error::Error for SnapshotError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Invalid(error) => Some(error),
            _ => None,
        }
    }
}

/// Port: reads the frame size of a local copy of a reference video, and takes the picture of a
/// candidate snapshot from it. The picture is never written to disk.
pub trait SnapshotTaker {
    /// How the taker is told which video to read, for example a file path.
    type Video: ?Sized;

    /// The size of the frames of `video`, as they are decoded.
    ///
    /// # Errors
    ///
    /// Returns a [`SnapshotError`] when the video cannot be read, including
    /// [`SnapshotError::Cancelled`] once `cancellation` is cancelled.
    fn frame_size(
        &self,
        video: &Self::Video,
        cancellation: &Cancellation,
    ) -> Result<FrameSize, SnapshotError>;

    /// The picture of the frame of `video` at `at`, cut to `crop` and scaled to
    /// [`SNAPSHOT_PICTURE_HEIGHT`] pixels tall at most.
    ///
    /// # Errors
    ///
    /// Returns a [`SnapshotError`] when the frame cannot be decoded or the picture is invalid,
    /// including [`SnapshotError::Cancelled`] once `cancellation` is cancelled.
    fn take(
        &self,
        video: &Self::Video,
        at: Timestamp,
        crop: SnapshotCrop,
        cancellation: &Cancellation,
    ) -> Result<SnapshotPicture, SnapshotError>;
}

/// How tall the picture of a candidate snapshot is, in pixels, at most.
pub const SNAPSHOT_PICTURE_HEIGHT: u16 = 240;

/// Takes the candidate snapshot of the candidate `id` of `cast` from `video`, its local copy,
/// with `taker`, keypoints being reliable from `threshold` up. `None` when the candidate has no
/// snapshot moment.
///
/// # Errors
///
/// Returns [`SnapshotError::UnknownCandidate`] when no candidate is `id`, and the taker's
/// error when the video cannot be read or the picture cannot be taken.
pub fn take_candidate_snapshot<T: SnapshotTaker + ?Sized>(
    taker: &T,
    video: &T::Video,
    cast: &Cast,
    id: TrackId,
    threshold: Confidence,
    cancellation: &Cancellation,
) -> Result<Option<CandidateSnapshot>, SnapshotError> {
    if cast.candidate(id).is_none() {
        return Err(SnapshotError::UnknownCandidate(id));
    }
    if cancellation.is_cancelled() {
        return Err(SnapshotError::Cancelled);
    }
    let frame = taker.frame_size(video, cancellation)?;
    let Some(plan) = SnapshotPlan::of(cast, id, threshold, frame)
        .map_err(|_| SnapshotError::UnknownCandidate(id))?
    else {
        return Ok(None);
    };
    let picture = taker.take(video, plan.moment().timestamp(), plan.crop(), cancellation)?;
    Ok(Some(CandidateSnapshot::new(picture, plan.highlight())))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use body::Pose;

    use super::*;
    use crate::jpeg::test_support::jpeg_of;
    use crate::test_support::{pose_at, rate, threshold, video_of_secs};
    use crate::{PersonTrack, SnapshotMoment};

    /// A person standing still, centred at `x`, from y = 0.2 down 0.6.
    fn person(x: f32) -> Pose {
        let standing = pose_at(x, 0.6);
        Pose::from_fn(|landmark| {
            let keypoint = standing.keypoint(landmark);
            body::Keypoint::from_raw(keypoint.position().x(), keypoint.position().y() + 0.2, 0.9)
                .unwrap()
        })
    }

    fn cast_of(people: &[(u32, Pose)]) -> Cast {
        let candidates = people
            .iter()
            .map(|(id, pose)| {
                PersonTrack::new(TrackId::new(*id), vec![(Timestamp::ZERO, pose.clone())]).unwrap()
            })
            .collect();
        Cast::new(
            video_of_secs(1),
            rate(10.0),
            vec![Timestamp::ZERO],
            candidates,
        )
        .unwrap()
    }

    /// Plays the part of ffmpeg on a video of `frame` size, failing as scripted.
    struct FakeTaker {
        frame: Result<FrameSize, SnapshotError>,
        picture: Result<SnapshotPicture, SnapshotError>,
        taken: RefCell<Vec<(Timestamp, SnapshotCrop)>>,
    }

    impl FakeTaker {
        fn new() -> Self {
            Self {
                frame: Ok(FrameSize::new(1280, 720).unwrap()),
                picture: Ok(SnapshotPicture::from_jpeg(jpeg_of(180, 240)).unwrap()),
                taken: RefCell::new(Vec::new()),
            }
        }
    }

    impl SnapshotTaker for FakeTaker {
        type Video = str;

        fn frame_size(
            &self,
            video: &str,
            _cancellation: &Cancellation,
        ) -> Result<FrameSize, SnapshotError> {
            assert_eq!(video, "video.mp4");
            self.frame.clone()
        }

        fn take(
            &self,
            video: &str,
            at: Timestamp,
            crop: SnapshotCrop,
            _cancellation: &Cancellation,
        ) -> Result<SnapshotPicture, SnapshotError> {
            assert_eq!(video, "video.mp4");
            self.taken.borrow_mut().push((at, crop));
            self.picture.clone()
        }
    }

    fn take(
        taker: &FakeTaker,
        cast: &Cast,
        id: u32,
        cancellation: &Cancellation,
    ) -> Result<Option<CandidateSnapshot>, SnapshotError> {
        take_candidate_snapshot(
            taker,
            "video.mp4",
            cast,
            TrackId::new(id),
            threshold(),
            cancellation,
        )
    }

    #[test]
    fn takes_the_picture_at_the_snapshot_moment_and_crop() {
        let cast = cast_of(&[(1, person(0.9))]);
        let taker = FakeTaker::new();
        let snapshot = take(&taker, &cast, 1, &Cancellation::new())
            .unwrap()
            .unwrap();
        assert_eq!(
            (snapshot.picture().width(), snapshot.picture().height()),
            (180, 240)
        );
        assert_eq!(snapshot.highlight(), None);
        let frame = FrameSize::new(1280, 720).unwrap();
        let plan = SnapshotPlan::of(&cast, TrackId::new(1), threshold(), frame)
            .unwrap()
            .unwrap();
        assert_eq!(
            taker.taken.borrow().as_slice(),
            &[(plan.moment().timestamp(), plan.crop())]
        );
    }

    #[test]
    fn highlights_the_candidate_beside_another() {
        let cast = cast_of(&[(1, person(0.9)), (2, person(1.15))]);
        let snapshot = take(&FakeTaker::new(), &cast, 1, &Cancellation::new())
            .unwrap()
            .unwrap();
        assert!(snapshot.highlight().is_some());
    }

    #[test]
    fn takes_nothing_for_a_candidate_without_a_snapshot_moment() {
        let faint = crate::test_support::pose_with_confidence(0.9, 0.6, 0.1);
        let cast = cast_of(&[(1, person(0.9)), (2, faint)]);
        let taker = FakeTaker::new();
        assert_eq!(take(&taker, &cast, 2, &Cancellation::new()), Ok(None));
        assert!(taker.taken.borrow().is_empty());
        let frame = FrameSize::new(1280, 720).unwrap();
        assert_eq!(
            SnapshotMoment::of(&cast, TrackId::new(2), threshold(), frame),
            Ok(None)
        );
    }

    #[test]
    fn refuses_somebody_who_is_not_a_candidate_without_reading_the_video() {
        let cast = cast_of(&[(1, person(0.9))]);
        let mut taker = FakeTaker::new();
        taker.frame = Err(SnapshotError::Unreadable("never asked".into()));
        assert_eq!(
            take(&taker, &cast, 7, &Cancellation::new()),
            Err(SnapshotError::UnknownCandidate(TrackId::new(7)))
        );
    }

    #[test]
    fn passes_on_a_video_that_cannot_be_read_or_a_frame_that_cannot_be_decoded() {
        let cast = cast_of(&[(1, person(0.9))]);
        let mut missing = FakeTaker::new();
        missing.frame = Err(SnapshotError::Unreadable(
            "No such file or directory".into(),
        ));
        assert_eq!(
            take(&missing, &cast, 1, &Cancellation::new()),
            Err(SnapshotError::Unreadable(
                "No such file or directory".into()
            ))
        );
        assert!(missing.taken.borrow().is_empty());
        let mut failing = FakeTaker::new();
        failing.picture = Err(SnapshotError::Failed("decoding failed".into()));
        assert_eq!(
            take(&failing, &cast, 1, &Cancellation::new()),
            Err(SnapshotError::Failed("decoding failed".into()))
        );
    }

    #[test]
    fn takes_nothing_once_cancelled() {
        let cast = cast_of(&[(1, person(0.9))]);
        let taker = FakeTaker::new();
        let cancellation = Cancellation::new();
        cancellation.cancel();
        assert_eq!(
            take(&taker, &cast, 1, &cancellation),
            Err(SnapshotError::Cancelled)
        );
        assert!(taker.taken.borrow().is_empty());
    }

    #[test]
    fn keeps_a_small_jpeg_and_reads_its_size() {
        let picture = SnapshotPicture::from_jpeg(jpeg_of(180, 240)).unwrap();
        assert_eq!((picture.width(), picture.height()), (180, 240));
        assert_eq!(picture.as_jpeg(), jpeg_of(180, 240));
        assert!(SnapshotPicture::from_jpeg(jpeg_of(1, 1)).is_ok());
        assert!(SnapshotPicture::from_jpeg(jpeg_of(480, 480)).is_ok());
    }

    #[test]
    fn refuses_a_picture_too_large_or_that_is_no_jpeg() {
        for (width, height) in [(0, 240), (180, 0), (481, 240), (180, 481)] {
            assert_eq!(
                SnapshotPicture::from_jpeg(jpeg_of(width, height)),
                Err(SnapshotPictureError::BadSize { width, height })
            );
        }
        let mut heavy = jpeg_of(180, 240);
        let end = heavy.split_off(heavy.len() - 2);
        heavy.resize(SnapshotPicture::MAX_BYTES - 1, 0);
        heavy.extend(&end);
        assert_eq!(
            SnapshotPicture::from_jpeg(heavy),
            Err(SnapshotPictureError::TooLarge {
                bytes: SnapshotPicture::MAX_BYTES + 1
            })
        );
        let mut cut = jpeg_of(180, 240);
        cut.pop();
        for bytes in [Vec::new(), b"GIF89a\xFF\xD9".to_vec(), cut] {
            assert_eq!(
                SnapshotPicture::from_jpeg(bytes),
                Err(SnapshotPictureError::NotJpeg)
            );
        }
    }

    #[test]
    fn shows_the_size_of_a_picture_but_never_its_bytes() {
        let picture = SnapshotPicture::from_jpeg(jpeg_of(180, 240)).unwrap();
        let shown = format!("{picture:?}");
        assert_eq!(
            shown,
            format!(
                "SnapshotPicture {{ bytes: {}, width: 180, height: 240 }}",
                jpeg_of(180, 240).len()
            )
        );
        let snapshot = CandidateSnapshot::new(picture, None);
        assert!(format!("{snapshot:?}").contains("bytes:"));
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            SnapshotPictureError::TooLarge { bytes: 50_000 }.to_string(),
            "the candidate snapshot holds 50000 bytes, more than 49152"
        );
        assert_eq!(
            SnapshotPictureError::NotJpeg.to_string(),
            "the candidate snapshot is not a complete JPEG image"
        );
        assert_eq!(
            SnapshotPictureError::BadSize {
                width: 640,
                height: 480
            }
            .to_string(),
            "the candidate snapshot is 640×480 pixels, not between 1 and 480 a side"
        );
        assert_eq!(
            SnapshotError::UnknownCandidate(TrackId::new(3)).to_string(),
            "no candidate is called #3"
        );
        assert_eq!(
            SnapshotError::ToolMissing.to_string(),
            "the snapshot tool is not installed"
        );
        assert_eq!(
            SnapshotError::Unreadable("gone".into()).to_string(),
            "the video cannot be read: gone"
        );
        assert_eq!(
            SnapshotError::Cancelled.to_string(),
            "taking the candidate snapshot was cancelled"
        );
        assert_eq!(
            SnapshotError::Failed("oops".into()).to_string(),
            "the candidate snapshot could not be taken: oops"
        );
        let invalid = SnapshotError::Invalid(SnapshotPictureError::NotJpeg);
        assert!(
            invalid
                .to_string()
                .starts_with("no valid candidate snapshot was made: ")
        );
        assert!(std::error::Error::source(&invalid).is_some());
        assert!(std::error::Error::source(&SnapshotError::Cancelled).is_none());
    }
}
