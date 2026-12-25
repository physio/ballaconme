//! The choreography library: the stored casts, as the teacher picks one again.

use core::cmp::Reverse;
use core::time::Duration;

use body::Pose;

use crate::{
    BriefCandidates, Cast, ChoreographyStore, ChoreographyStoreError, DanceSegmentDetector,
    ExtractionTime, LastDanced, ReferenceMirroring, ScreenTimeThreshold, TrackId, TrackStitching,
    VideoSourceId, VideoTitle, VideoUrl, signature_pose,
};

/// What the teacher needs to recognise a stored cast and pick it again: one entry of the
/// choreography library. It is a summary: the poses stay in the choreography store, but for
/// the signature pose. The video thumbnail is not part of it: the store keeps it apart, to be
/// loaded on its own.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryEntry {
    source: VideoSourceId,
    video_title: Option<VideoTitle>,
    signature_pose: Option<Pose>,
    duration: Duration,
    candidate_count: usize,
    reference_dancer: TrackId,
    reference_dancer_rank: usize,
    reference_mirroring: ReferenceMirroring,
    dance_segment_count: usize,
    extraction_time: Option<ExtractionTime>,
    last_danced: Option<LastDanced>,
}

impl LibraryEntry {
    /// The entry of `cast`, stored for `source`, its dance segments found by `detector`, its
    /// brief candidates judged by `screen_time`: they are neither counted nor numbered.
    #[must_use]
    pub fn of(
        source: VideoSourceId,
        cast: &Cast,
        detector: DanceSegmentDetector,
        screen_time: ScreenTimeThreshold,
    ) -> Self {
        let reference_dancer = cast.reference_dancer();
        let offered = BriefCandidates::of(cast, detector, screen_time).offered(cast);
        let reference_dancer_rank = offered
            .iter()
            .position(|track| track.id() == reference_dancer)
            .map_or(1, |index| index + 1);
        let choreography = cast.choreography();
        let segments = detector.detect(&choreography);
        Self {
            source,
            video_title: cast.video_title().cloned(),
            signature_pose: signature_pose(&choreography, &segments, detector.threshold()).cloned(),
            duration: cast.video().duration(),
            candidate_count: offered.len(),
            reference_dancer,
            reference_dancer_rank,
            reference_mirroring: cast.reference_mirroring(),
            dance_segment_count: segments.len(),
            extraction_time: cast.extraction_time(),
            last_danced: cast.last_danced(),
        }
    }

    /// The video source id of the reference video, under which the cast is stored.
    #[must_use]
    pub const fn source(&self) -> &VideoSourceId {
        &self.source
    }

    /// An address the reference video can be downloaded from again.
    #[must_use]
    pub fn video_url(&self) -> VideoUrl {
        self.source.video_url()
    }

    /// The title of the reference video, when known.
    #[must_use]
    pub const fn video_title(&self) -> Option<&VideoTitle> {
        self.video_title.as_ref()
    }

    /// The signature pose of the reference dancer, drawn when the video has no video
    /// thumbnail, or `None` when no pose is eligible.
    #[must_use]
    pub const fn signature_pose(&self) -> Option<&Pose> {
        self.signature_pose.as_ref()
    }

    /// How long the reference video lasts.
    #[must_use]
    pub const fn duration(&self) -> Duration {
        self.duration
    }

    /// How many offered candidates the cast has: the candidates that are not brief. At least
    /// one.
    #[must_use]
    pub const fn candidate_count(&self) -> usize {
        self.candidate_count
    }

    /// The track id of the reference dancer.
    #[must_use]
    pub const fn reference_dancer(&self) -> TrackId {
        self.reference_dancer
    }

    /// The place of the reference dancer among the offered candidates, in ranking order, from 1
    /// (the proposed candidate) to the candidate count: the number the ready screen gives them.
    #[must_use]
    pub const fn reference_dancer_rank(&self) -> usize {
        self.reference_dancer_rank
    }

    /// How the players copy the reference dancer.
    #[must_use]
    pub const fn reference_mirroring(&self) -> ReferenceMirroring {
        self.reference_mirroring
    }

    /// How many dance segments the reference dancer's choreography has, before any dance trim.
    #[must_use]
    pub const fn dance_segment_count(&self) -> usize {
        self.dance_segment_count
    }

    /// When the cast was extracted, when known.
    #[must_use]
    pub const fn extraction_time(&self) -> Option<ExtractionTime> {
        self.extraction_time
    }

    /// When the video was last danced, or `None` when it never was.
    #[must_use]
    pub const fn last_danced(&self) -> Option<LastDanced> {
        self.last_danced
    }

    /// The **library order**: the videos danced first, the most recently danced first; then the
    /// videos never danced, the most recently extracted first, those without an extraction time
    /// last. Videos danced at the same time are in extraction order, and any that are left tied
    /// in video source id order, so that the order never depends on how the store lists them.
    fn library_order(&self, other: &Self) -> core::cmp::Ordering {
        Reverse(self.last_danced)
            .cmp(&Reverse(other.last_danced))
            .then_with(|| Reverse(self.extraction_time).cmp(&Reverse(other.extraction_time)))
            .then_with(|| self.source.cmp(&other.source))
    }
}

/// The choreography library: an entry for every stored cast that could be read, in the library
/// order (the most recently danced first), and the store failures met while listing them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChoreographyLibrary {
    entries: Vec<LibraryEntry>,
    problems: Vec<ChoreographyStoreError>,
}

impl ChoreographyLibrary {
    /// The entries in the library order: the videos danced, the most recently danced first,
    /// then those never danced, the most recently extracted first and those without an
    /// extraction time last. Ties go to the most recently extracted, then to the video source
    /// id order.
    #[must_use]
    pub fn entries(&self) -> &[LibraryEntry] {
        &self.entries
    }

    /// The store failures met while listing: entries that could not be read, or a store that
    /// could not be listed at all. Informational.
    #[must_use]
    pub fn problems(&self) -> &[ChoreographyStoreError] {
        &self.problems
    }
}

/// Use case: the choreography library of `store`, the dance segments of each cast found by
/// `detector`, its brief candidates judged by `screen_time`.
///
/// Each cast is summarised as preparing it would give it: through `stitching`, so that a cast
/// stored before track stitching counts each person once. Listing never saves.
///
/// It never fails: a store that cannot be listed gives an empty library with the failure among
/// its problems, and an entry that cannot be read is left out, with its failure among the
/// problems, so that one damaged file never hides the others.
pub fn choreography_library<S>(
    store: &S,
    detector: DanceSegmentDetector,
    stitching: &TrackStitching,
    screen_time: ScreenTimeThreshold,
) -> ChoreographyLibrary
where
    S: ChoreographyStore + ?Sized,
{
    let stored = match store.list() {
        Ok(stored) => stored,
        Err(problem) => {
            return ChoreographyLibrary {
                entries: Vec::new(),
                problems: vec![problem],
            };
        }
    };
    let mut entries: Vec<LibraryEntry> = stored
        .casts()
        .iter()
        .map(|(source, cast)| match stitching.stitch_cast(cast) {
            Some(stitched) => LibraryEntry::of(source.clone(), &stitched, detector, screen_time),
            None => LibraryEntry::of(source.clone(), cast, detector, screen_time),
        })
        .collect();
    entries.sort_by(LibraryEntry::library_order);
    ChoreographyLibrary {
        entries,
        problems: stored.problems().to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, pose_with_confidence, rate, video_of_secs};
    use crate::{PersonTrack, StoredCasts, Timestamp, VideoThumbnail};
    use body::{Confidence, Keypoint, Pose};
    use std::cell::RefCell;

    /// A store that lists what it is given, and can fail to list.
    struct ListedStore {
        listed: Result<StoredCasts, ChoreographyStoreError>,
        loads: RefCell<usize>,
    }

    impl ListedStore {
        fn with(casts: Vec<(VideoSourceId, Cast)>, problems: Vec<ChoreographyStoreError>) -> Self {
            Self {
                listed: Ok(StoredCasts::new(casts, problems)),
                loads: RefCell::new(0),
            }
        }
    }

    impl ChoreographyStore for ListedStore {
        fn load(&self, _: &VideoSourceId) -> Result<Option<Cast>, ChoreographyStoreError> {
            *self.loads.borrow_mut() += 1;
            Ok(None)
        }

        fn save(&self, _: &VideoSourceId, _: &Cast) -> Result<(), ChoreographyStoreError> {
            Ok(())
        }

        fn list(&self) -> Result<StoredCasts, ChoreographyStoreError> {
            self.listed.clone()
        }

        fn delete(&self, _: &VideoSourceId) -> Result<(), ChoreographyStoreError> {
            Ok(())
        }

        fn save_thumbnail(
            &self,
            _: &VideoSourceId,
            _: &VideoThumbnail,
        ) -> Result<(), ChoreographyStoreError> {
            Ok(())
        }

        fn load_thumbnail(
            &self,
            _: &VideoSourceId,
        ) -> Result<Option<VideoThumbnail>, ChoreographyStoreError> {
            Ok(None)
        }
    }

    fn detector() -> DanceSegmentDetector {
        DanceSegmentDetector::new(Confidence::new(0.3).unwrap())
    }

    fn screen_time() -> ScreenTimeThreshold {
        ScreenTimeThreshold::default()
    }

    fn stitching() -> TrackStitching {
        TrackStitching::new(Confidence::new(0.3).unwrap())
    }

    fn source(text: &str) -> VideoSourceId {
        VideoSourceId::from_url(&VideoUrl::parse(text).unwrap())
    }

    /// A pose with every keypoint `y` lower, for a dancer who moves.
    fn moved(x: f32, y: f32) -> Pose {
        Pose::from_fn(|landmark| {
            #[expect(clippy::cast_precision_loss, reason = "a landmark index is below 17")]
            let step = landmark.index() as f32 * 0.05;
            Keypoint::from_raw(x + step * 0.2, y + step, 0.9).unwrap()
        })
    }

    /// A 20 s cast sampled at 10 fps: a dancer who jumps up and down all the time, ranked
    /// first, and a still person seen once.
    fn danced_cast() -> Cast {
        let timeline: Vec<Timestamp> = (0..200).map(|i| Timestamp::from_millis(i * 100)).collect();
        let dancer = PersonTrack::new(
            TrackId::new(7),
            timeline
                .iter()
                .enumerate()
                .map(|(index, &at)| (at, moved(0.5, if index % 2 == 0 { 0.1 } else { 0.2 })))
                .collect(),
        )
        .unwrap();
        let other =
            PersonTrack::new(TrackId::new(2), vec![(timeline[3], pose_at(1.2, 0.8))]).unwrap();
        Cast::new(video_of_secs(20), rate(10.0), timeline, vec![dancer, other]).unwrap()
    }

    /// A 1 s cast of one still person.
    fn still_cast() -> Cast {
        let track =
            PersonTrack::new(TrackId::new(0), vec![(Timestamp::ZERO, pose_at(0.5, 0.8))]).unwrap();
        Cast::new(
            video_of_secs(1),
            rate(10.0),
            vec![Timestamp::ZERO],
            vec![track],
        )
        .unwrap()
    }

    fn at(secs: u64) -> ExtractionTime {
        ExtractionTime::from_unix_secs(secs)
    }

    #[test]
    fn summarises_a_stored_cast_for_the_teacher() {
        let title = VideoTitle::new("Kids group dance").unwrap();
        let mut cast = danced_cast()
            .with_video_title(Some(title.clone()))
            .with_extraction_time(Some(at(1_798_000_000)))
            .with_reference_mirroring(ReferenceMirroring::AsIs);
        cast.choose_reference_dancer(TrackId::new(2)).unwrap();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let entry = LibraryEntry::of(id.clone(), &cast, detector(), screen_time());
        assert_eq!(entry.source(), &id);
        assert_eq!(
            entry.video_url().as_str(),
            "https://www.youtube.com/watch?v=cK-nxKOJUY8"
        );
        assert_eq!(entry.video_title(), Some(&title));
        assert_eq!(entry.duration(), Duration::from_secs(20));
        assert_eq!(entry.candidate_count(), 2);
        assert_eq!(entry.reference_dancer(), TrackId::new(2));
        assert_eq!(entry.reference_dancer_rank(), 2);
        assert_eq!(entry.reference_mirroring(), ReferenceMirroring::AsIs);
        assert_eq!(
            entry.dance_segment_count(),
            0,
            "the chosen person stands still"
        );
        assert_eq!(entry.extraction_time(), Some(at(1_798_000_000)));
    }

    #[test]
    fn counts_and_numbers_only_the_offered_candidates() {
        // A 20 s cast: the dancer, a person seen for 1 s and one seen for 6 s, chosen.
        let timeline: Vec<Timestamp> = (0..200).map(|i| Timestamp::from_millis(i * 100)).collect();
        let seen = |id: u32, count: usize, x: f32| {
            let poses = timeline[..count]
                .iter()
                .map(|&at| (at, pose_at(x, 0.8)))
                .collect();
            PersonTrack::new(TrackId::new(id), poses).unwrap()
        };
        let cast = Cast::with_reference_dancer(
            video_of_secs(20),
            rate(10.0),
            timeline.clone(),
            vec![seen(0, 200, 0.5), seen(1, 10, 1.2), seen(2, 60, 1.6)],
            TrackId::new(2),
        )
        .unwrap();
        let entry = LibraryEntry::of(
            source("https://example.com/dance.mp4"),
            &cast,
            detector(),
            screen_time(),
        );
        assert_eq!(
            entry.candidate_count(),
            2,
            "the person seen for 1 s is brief"
        );
        assert_eq!(
            entry.reference_dancer_rank(),
            2,
            "numbered among the offered candidates"
        );

        let everyone = ScreenTimeThreshold::new(0.0, Duration::ZERO).unwrap();
        let entry = LibraryEntry::of(
            source("https://example.com/dance.mp4"),
            &cast,
            detector(),
            everyone,
        );
        assert_eq!(entry.candidate_count(), 3);
        assert_eq!(entry.reference_dancer_rank(), 3);
    }

    #[test]
    fn counts_the_candidates_the_teacher_joined_once() {
        // A 20 s cast: the dancer, and someone else split into two parts of 6 s, one chosen.
        let timeline: Vec<Timestamp> = (0..200).map(|i| Timestamp::from_millis(i * 100)).collect();
        let seen = |id: u32, samples: core::ops::Range<usize>, x: f32| {
            let poses = timeline[samples]
                .iter()
                .map(|&at| (at, pose_at(x, 0.8)))
                .collect();
            PersonTrack::new(TrackId::new(id), poses).unwrap()
        };
        let cast = Cast::with_reference_dancer(
            video_of_secs(20),
            rate(10.0),
            timeline.clone(),
            vec![
                seen(0, 0..200, 0.5),
                seen(1, 0..60, 1.2),
                seen(4, 100..160, 1.6),
            ],
            TrackId::new(4),
        )
        .unwrap();
        let joined = crate::CandidateJoining::new(Confidence::new(0.3).unwrap())
            .join(&cast, &[TrackId::new(1), TrackId::new(4)])
            .unwrap();
        let store = ListedStore::with(
            vec![
                (source("https://example.com/plain.mp4"), cast),
                (source("https://example.com/joined.mp4"), joined),
            ],
            Vec::new(),
        );
        let library = choreography_library(&store, detector(), &stitching(), screen_time());
        let count_of = |text: &str| {
            library
                .entries()
                .iter()
                .find(|entry| entry.source() == &source(text))
                .map(|entry| (entry.candidate_count(), entry.reference_dancer().value()))
                .unwrap()
        };
        assert_eq!(count_of("https://example.com/plain.mp4"), (3, 4));
        assert_eq!(count_of("https://example.com/joined.mp4"), (2, 1));
    }

    #[test]
    fn counts_a_brief_candidate_the_teacher_chose() {
        let mut cast = danced_cast();
        let entry = LibraryEntry::of(
            source("https://example.com/dance.mp4"),
            &cast,
            detector(),
            screen_time(),
        );
        assert_eq!(entry.candidate_count(), 1, "the person seen once is brief");
        cast.choose_reference_dancer(TrackId::new(2)).unwrap();
        let entry = LibraryEntry::of(
            source("https://example.com/dance.mp4"),
            &cast,
            detector(),
            screen_time(),
        );
        assert_eq!(entry.candidate_count(), 2);
        assert_eq!(entry.reference_dancer_rank(), 2);
    }

    #[test]
    fn counts_the_dance_segments_of_the_reference_dancer() {
        let entry = LibraryEntry::of(
            source("https://example.com/dance.mp4"),
            &danced_cast(),
            detector(),
            screen_time(),
        );
        assert_eq!(entry.dance_segment_count(), 1);
        assert_eq!(entry.reference_dancer_rank(), 1);
        assert_eq!(entry.reference_mirroring(), ReferenceMirroring::Mirrored);
    }

    #[test]
    fn gives_the_entry_the_signature_pose_of_the_reference_dancer() {
        let entry = LibraryEntry::of(
            source("https://example.com/dance.mp4"),
            &danced_cast(),
            detector(),
            screen_time(),
        );
        let pose = entry.signature_pose().expect("the dancer is seen clearly");
        assert!(
            [moved(0.5, 0.1), moved(0.5, 0.2)].contains(pose),
            "a pose of the reference dancer: {pose:?}"
        );
    }

    #[test]
    fn gives_the_signature_pose_of_the_chosen_reference_dancer() {
        let mut cast = danced_cast();
        cast.choose_reference_dancer(TrackId::new(2)).unwrap();
        let entry = LibraryEntry::of(
            source("https://example.com/dance.mp4"),
            &cast,
            detector(),
            screen_time(),
        );
        assert_eq!(entry.signature_pose(), Some(&pose_at(1.2, 0.8)));
    }

    #[test]
    fn gives_no_signature_pose_when_the_reference_dancer_is_never_seen_clearly() {
        let blurred = PersonTrack::new(
            TrackId::new(0),
            vec![(Timestamp::ZERO, pose_with_confidence(0.5, 0.8, 0.1))],
        )
        .unwrap();
        let cast = Cast::new(
            video_of_secs(1),
            rate(10.0),
            vec![Timestamp::ZERO],
            vec![blurred],
        )
        .unwrap();
        let entry = LibraryEntry::of(
            source("https://example.com/v.mp4"),
            &cast,
            detector(),
            screen_time(),
        );
        assert_eq!(entry.signature_pose(), None);
    }

    #[test]
    fn summarises_a_cast_stored_before_titles_and_times_were_kept() {
        let entry = LibraryEntry::of(
            source("https://example.com/v.mp4"),
            &still_cast(),
            detector(),
            screen_time(),
        );
        assert_eq!(entry.video_title(), None);
        assert_eq!(entry.extraction_time(), None);
        assert_eq!(entry.video_url().as_str(), "https://example.com/v.mp4");
        assert_eq!(entry.candidate_count(), 1);
        assert_eq!(entry.dance_segment_count(), 0);
    }

    #[test]
    fn is_empty_for_an_empty_store() {
        let library = choreography_library(
            &ListedStore::with(Vec::new(), Vec::new()),
            detector(),
            &stitching(),
            screen_time(),
        );
        assert_eq!(library, ChoreographyLibrary::default());
    }

    #[test]
    fn lists_the_most_recently_extracted_first_and_unknown_times_last() {
        let store = ListedStore::with(
            vec![
                (source("https://example.com/c"), still_cast()),
                (
                    source("https://example.com/old"),
                    still_cast().with_extraction_time(Some(at(100))),
                ),
                (source("https://example.com/a"), still_cast()),
                (
                    source("https://example.com/new"),
                    still_cast().with_extraction_time(Some(at(300))),
                ),
                (
                    source("https://example.com/same"),
                    still_cast().with_extraction_time(Some(at(100))),
                ),
            ],
            Vec::new(),
        );
        let library = choreography_library(&store, detector(), &stitching(), screen_time());
        let order: Vec<&str> = library
            .entries()
            .iter()
            .map(|entry| entry.source().as_str())
            .collect();
        assert_eq!(
            order,
            [
                "url:https://example.com/new",
                "url:https://example.com/old",
                "url:https://example.com/same",
                "url:https://example.com/a",
                "url:https://example.com/c",
            ]
        );
        assert_eq!(*store.loads.borrow(), 0, "listing loads no cast again");
    }

    fn danced(secs: u64) -> LastDanced {
        LastDanced::from_unix_secs(secs).unwrap()
    }

    fn order_of(casts: Vec<(&str, Cast)>) -> Vec<String> {
        let store = ListedStore::with(
            casts
                .into_iter()
                .map(|(url, cast)| (source(url), cast))
                .collect(),
            Vec::new(),
        );
        choreography_library(&store, detector(), &stitching(), screen_time())
            .entries()
            .iter()
            .map(|entry| {
                entry
                    .source()
                    .as_str()
                    .trim_start_matches("url:https://example.com/")
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn gives_the_entry_when_the_video_was_last_danced() {
        let cast = still_cast().with_last_danced(Some(danced(1_799_000_000)));
        let entry = LibraryEntry::of(
            source("https://example.com/v.mp4"),
            &cast,
            detector(),
            screen_time(),
        );
        assert_eq!(entry.last_danced(), Some(danced(1_799_000_000)));
        let never = LibraryEntry::of(
            source("https://example.com/v.mp4"),
            &still_cast(),
            detector(),
            screen_time(),
        );
        assert_eq!(never.last_danced(), None);
    }

    #[test]
    fn lists_the_most_recently_danced_first_then_the_never_danced_by_extraction() {
        let order = order_of(vec![
            (
                "https://example.com/fresh",
                still_cast().with_extraction_time(Some(at(900))),
            ),
            (
                "https://example.com/yesterday",
                still_cast()
                    .with_extraction_time(Some(at(100)))
                    .with_last_danced(Some(danced(500))),
            ),
            ("https://example.com/undated", still_cast()),
            (
                "https://example.com/today",
                still_cast()
                    .with_extraction_time(Some(at(50)))
                    .with_last_danced(Some(danced(800))),
            ),
            (
                "https://example.com/older",
                still_cast().with_extraction_time(Some(at(200))),
            ),
            (
                "https://example.com/danced-undated",
                still_cast().with_last_danced(Some(danced(600))),
            ),
        ]);
        assert_eq!(
            order,
            [
                "today",
                "danced-undated",
                "yesterday",
                "fresh",
                "older",
                "undated"
            ],
            "a video danced long ago still comes before one extracted later but never danced"
        );
    }

    #[test]
    fn breaks_ties_of_videos_danced_at_the_same_time_by_extraction_then_by_source() {
        let order = order_of(vec![
            (
                "https://example.com/c",
                still_cast()
                    .with_extraction_time(Some(at(100)))
                    .with_last_danced(Some(danced(700))),
            ),
            (
                "https://example.com/b",
                still_cast().with_last_danced(Some(danced(700))),
            ),
            (
                "https://example.com/z",
                still_cast()
                    .with_extraction_time(Some(at(300)))
                    .with_last_danced(Some(danced(700))),
            ),
            (
                "https://example.com/a",
                still_cast()
                    .with_extraction_time(Some(at(100)))
                    .with_last_danced(Some(danced(700))),
            ),
            (
                "https://example.com/y",
                still_cast().with_last_danced(Some(danced(700))),
            ),
        ]);
        assert_eq!(order, ["z", "a", "c", "b", "y"]);
    }

    #[test]
    fn lists_the_same_order_however_the_store_lists_the_entries() {
        let casts = || {
            vec![
                ("https://example.com/a", still_cast()),
                (
                    "https://example.com/b",
                    still_cast().with_last_danced(Some(danced(0))),
                ),
                (
                    "https://example.com/c",
                    still_cast().with_last_danced(Some(danced(0))),
                ),
                (
                    "https://example.com/d",
                    still_cast().with_extraction_time(Some(at(0))),
                ),
            ]
        };
        let forward = order_of(casts());
        let mut reversed = casts();
        reversed.reverse();
        assert_eq!(forward, order_of(reversed));
        assert_eq!(
            forward,
            ["b", "c", "d", "a"],
            "danced at the epoch is still danced"
        );
    }

    #[test]
    fn keeps_the_entries_that_could_be_read_next_to_the_problems() {
        let damaged = ChoreographyStoreError::Corrupted("bad json".into());
        let store = ListedStore::with(
            vec![(source("https://example.com/a"), still_cast())],
            vec![damaged.clone()],
        );
        let library = choreography_library(&store, detector(), &stitching(), screen_time());
        assert_eq!(library.entries().len(), 1);
        assert_eq!(library.problems(), &[damaged]);
    }

    #[test]
    fn summarises_a_cast_stored_before_track_stitching_as_preparing_it_would() {
        // One dancer, split into the first 3 s and the next 3 s, the later part chosen.
        let timeline: Vec<Timestamp> = (0..100).map(|i| Timestamp::from_millis(i * 100)).collect();
        let part = |id: u32, from: usize| {
            let poses = timeline[from..from + 30]
                .iter()
                .map(|&at| (at, pose_at(0.5, 0.8)))
                .collect();
            PersonTrack::new(TrackId::new(id), poses).unwrap()
        };
        let split = Cast::with_reference_dancer(
            video_of_secs(10),
            rate(10.0),
            timeline.clone(),
            vec![part(0, 0), part(1, 30)],
            TrackId::new(1),
        )
        .unwrap();
        let store = ListedStore::with(
            vec![(source("https://youtu.be/4HtI3NYDNXs"), split)],
            Vec::new(),
        );
        let library = choreography_library(&store, detector(), &stitching(), screen_time());
        let entry = &library.entries()[0];
        assert_eq!(entry.candidate_count(), 1);
        assert_eq!(entry.reference_dancer(), TrackId::new(0));
        assert_eq!(entry.reference_dancer_rank(), 1);
    }

    #[test]
    fn gives_an_empty_library_when_the_store_cannot_be_listed() {
        let unavailable = ChoreographyStoreError::Unavailable("access denied".into());
        let store = ListedStore {
            listed: Err(unavailable.clone()),
            loads: RefCell::new(0),
        };
        let library = choreography_library(&store, detector(), &stitching(), screen_time());
        assert_eq!(library.entries(), &[]);
        assert_eq!(library.problems(), &[unavailable]);
    }
}
