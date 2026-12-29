//! The choreography store port, and the use cases that reuse stored casts and shared analyses.

use core::fmt;

use crate::{
    CarriedOver, Cast, ChoiceCarryOver, ColleaguesLookup, FrameRate, SharedAnalysesError,
    TrackStitching, VideoSourceId, VideoThumbnail, VideoTitle,
};

/// Why the choreography store could not load or save a choreography.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoreographyStoreError {
    /// The storage could not be read or written. Holds the explanation.
    Unavailable(String),
    /// A stored choreography is damaged or breaks the choreography's invariants. Holds the
    /// explanation.
    Corrupted(String),
    /// A stored choreography was written in a format this version of the app does not know.
    /// Holds the format version found.
    UnsupportedVersion(u64),
}

impl fmt::Display for ChoreographyStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(detail) => {
                write!(f, "the choreography storage is not available: {detail}")
            }
            Self::Corrupted(detail) => write!(f, "the stored choreography is damaged: {detail}"),
            Self::UnsupportedVersion(version) => write!(
                f,
                "the stored choreography has format version {version}, which this version of \
                 the app cannot read"
            ),
        }
    }
}

impl std::error::Error for ChoreographyStoreError {}

/// Every cast in the choreography store that could be read, with its video source id, and the
/// entries that could not be read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StoredCasts {
    casts: Vec<(VideoSourceId, Cast)>,
    problems: Vec<ChoreographyStoreError>,
}

impl StoredCasts {
    /// The casts that could be read, in no particular order, and why the others could not.
    #[must_use]
    pub const fn new(
        casts: Vec<(VideoSourceId, Cast)>,
        problems: Vec<ChoreographyStoreError>,
    ) -> Self {
        Self { casts, problems }
    }

    /// The casts that could be read, with their video source ids, in no particular order.
    #[must_use]
    pub fn casts(&self) -> &[(VideoSourceId, Cast)] {
        &self.casts
    }

    /// Why some entries could not be read: damaged, in an unknown format, or unreadable.
    #[must_use]
    pub fn problems(&self) -> &[ChoreographyStoreError] {
        &self.problems
    }
}

/// Port: keeps the cast of each reference video between runs, keyed by video source id, so
/// that a video is processed only once.
///
/// A cast holds the person tracks of every candidate and the reference dancer the teacher
/// chose, so choosing another reference dancer later needs no new extraction, and the choice is
/// remembered: saving the cast again after a choice replaces the entry. Its entries make the
/// choreography library: they can be listed and deleted. Each entry may also keep the video
/// thumbnail of its reference video, deleted with it.
pub trait ChoreographyStore {
    /// The cast stored for `source`, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns a [`ChoreographyStoreError`] when the storage cannot be read, or the stored
    /// cast is damaged or in an unknown format.
    fn load(&self, source: &VideoSourceId) -> Result<Option<Cast>, ChoreographyStoreError>;

    /// Stores `cast` for `source`, replacing any earlier one.
    ///
    /// # Errors
    ///
    /// Returns a [`ChoreographyStoreError`] when the storage cannot be written.
    fn save(&self, source: &VideoSourceId, cast: &Cast) -> Result<(), ChoreographyStoreError>;

    /// Every stored cast that can be read, with its video source id. An entry that cannot be
    /// read (damaged, in an unknown format, unreadable) is left out and listed among the
    /// problems; an entry of an older format version, which would be processed again, is left
    /// out silently.
    ///
    /// # Errors
    ///
    /// Returns [`ChoreographyStoreError::Unavailable`] when the storage cannot be listed at
    /// all. An empty store is not an error.
    fn list(&self) -> Result<StoredCasts, ChoreographyStoreError>;

    /// Whether a cast is stored for `source`, without reading it when the storage can tell: the
    /// community library marks the entries already in the choreography library so. By default
    /// it loads the cast; an entry that cannot be read is not stored.
    fn contains(&self, source: &VideoSourceId) -> bool {
        matches!(self.load(source), Ok(Some(_)))
    }

    /// Deletes the cast stored for `source`, and its video thumbnail. Deleting a cast that is
    /// not stored does nothing.
    ///
    /// # Errors
    ///
    /// Returns [`ChoreographyStoreError::Unavailable`] when the entry cannot be deleted.
    fn delete(&self, source: &VideoSourceId) -> Result<(), ChoreographyStoreError>;

    /// Keeps `thumbnail` as the video thumbnail of the reference video of `source`, replacing
    /// any earlier one. It is meant for a stored cast, and is deleted with it.
    ///
    /// # Errors
    ///
    /// Returns [`ChoreographyStoreError::Unavailable`] when the storage cannot be written.
    fn save_thumbnail(
        &self,
        source: &VideoSourceId,
        thumbnail: &VideoThumbnail,
    ) -> Result<(), ChoreographyStoreError>;

    /// The video thumbnail kept for `source`, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`ChoreographyStoreError::Unavailable`] when the storage cannot be read, and
    /// [`ChoreographyStoreError::Corrupted`] when the kept picture is no valid video thumbnail.
    fn load_thumbnail(
        &self,
        source: &VideoSourceId,
    ) -> Result<Option<VideoThumbnail>, ChoreographyStoreError>;
}

/// Where the cast of a prepared video came from: the **analysis origin**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnalysisOrigin {
    /// The choreography store of this computer, with the teacher's choices.
    Store,
    /// A shared analysis from the colleagues' server, as if extracted now.
    Colleagues,
    /// Choreography extraction on this computer.
    Extracted,
}

/// A cast, where it came from, and the failures of the choreography store and of the
/// colleagues' server that were worked around while getting it.
#[derive(Debug, Clone, PartialEq)]
pub struct ObtainedCast {
    cast: Cast,
    origin: AnalysisOrigin,
    /// The cast as the extraction made it, when it differs from `cast`: a re-analysis carries
    /// the teacher's choices over to it.
    extraction: Option<Cast>,
    store_problems: Vec<ChoreographyStoreError>,
    colleagues_problems: Vec<SharedAnalysesError>,
}

impl ObtainedCast {
    /// The cast.
    #[must_use]
    pub const fn cast(&self) -> &Cast {
        &self.cast
    }

    /// Where the cast came from.
    #[must_use]
    pub const fn origin(&self) -> AnalysisOrigin {
        self.origin
    }

    /// Whether the cast was found in the store rather than extracted or shared.
    #[must_use]
    pub const fn from_store(&self) -> bool {
        matches!(self.origin, AnalysisOrigin::Store)
    }

    /// The cast as choreography extraction just made it on this computer, with the title the
    /// download reported and before any choice of the teacher: what analysis sharing offers to
    /// the colleagues' server. `None` when nothing was extracted: the cast came from the store
    /// or from the server.
    #[must_use]
    pub fn extraction(&self) -> Option<&Cast> {
        match self.origin {
            AnalysisOrigin::Extracted => Some(self.extraction.as_ref().unwrap_or(&self.cast)),
            AnalysisOrigin::Store | AnalysisOrigin::Colleagues => None,
        }
    }

    /// The failures of the colleagues' server that did not prevent getting the cast: the
    /// server unreachable, the key refused, an invalid analysis or one that does not fit the
    /// local copy. Informational, for the log.
    #[must_use]
    pub fn colleagues_problems(&self) -> &[SharedAnalysesError] {
        &self.colleagues_problems
    }

    /// The store failures that did not prevent getting the cast: a stored entry that
    /// could not be read, or a fresh cast that could not be saved.
    #[must_use]
    pub fn store_problems(&self) -> &[ChoreographyStoreError] {
        &self.store_problems
    }

    /// Takes the cast.
    #[must_use]
    pub fn into_cast(self) -> Cast {
        self.cast
    }
}

/// Use case: gets the cast of the video identified by `source`, sampled at `sampling_rate`,
/// from the first of three places that has it:
///
/// 1. `store`, with the reference dancer chosen last time; the server is not asked;
/// 2. the colleagues' server, when `colleagues` is given and the video is a youtube.com video: a
///    shared analysis of this app's analysis profile that fits the local copy becomes the cast,
///    as if extracted now (see [`ColleaguesLookup`]); the pose models are not even needed;
/// 3. `extract`, which receives the sampling rate to use.
///
/// A cast from the server or freshly extracted is saved in `store`, so that the next time is
/// step 1.
///
/// `video_title` is the title the video source reported while downloading the video, if any. A
/// freshly extracted cast gets it. A stored cast whose title differs (casts stored before the
/// title was kept have none) gets it too, and is saved again, so that the choreography library
/// shows it; without a reported title, the stored one is kept.
///
/// A stored cast goes through `stitching` again, so that a cast stored before track stitching,
/// or with looser limits, offers each person once: when candidates are joined, the reference
/// dancer becomes the joined track they are part of, and the cast is saved again. A cast
/// already stitched is left as it is.
///
/// The store and the server only save time: their failures never prevent getting a cast. A
/// stored entry with another sampling rate, damaged, written in an unknown format or unreadable
/// is obtained again and replaced, and failures are listed in
/// [`ObtainedCast::store_problems`]. A server that cannot be reached, refuses the key, sends
/// something invalid or an analysis that does not fit falls through to `extract`, and is listed
/// in [`ObtainedCast::colleagues_problems`]. A lookup cancelled by the teacher falls through to
/// `extract` too, which sees the same cancellation.
///
/// # Errors
///
/// Returns the error of `extract` when extraction is needed and fails. Nothing is saved then.
pub fn obtain_cast<S, E>(
    store: &S,
    source: &VideoSourceId,
    sampling_rate: FrameRate,
    video_title: Option<&VideoTitle>,
    stitching: &TrackStitching,
    colleagues: Option<ColleaguesLookup<'_>>,
    extract: impl FnOnce(FrameRate) -> Result<Cast, E>,
) -> Result<ObtainedCast, E>
where
    S: ChoreographyStore + ?Sized,
{
    let mut store_problems = Vec::new();
    match store.load(source) {
        Ok(Some(stored)) if stored.sampling_rate() == sampling_rate => {
            let (mut cast, mut changed) = match stitching.stitch_cast(&stored) {
                Some(stitched) => (stitched, true),
                None => (stored, false),
            };
            if let Some(title) = video_title
                && cast.video_title() != Some(title)
            {
                cast = cast.with_video_title(Some(title.clone()));
                changed = true;
            }
            if changed && let Err(problem) = store.save(source, &cast) {
                store_problems.push(problem);
            }
            return Ok(ObtainedCast {
                cast,
                origin: AnalysisOrigin::Store,
                extraction: None,
                store_problems,
                colleagues_problems: Vec::new(),
            });
        }
        Ok(_) => {}
        Err(problem) => store_problems.push(problem),
    }
    let mut colleagues_problems = Vec::new();
    let shared = colleagues.and_then(|lookup| {
        lookup
            .cast_of(source, sampling_rate, video_title)
            .unwrap_or_else(|problem| {
                colleagues_problems.push(problem);
                None
            })
    });
    let (cast, origin) = if let Some(cast) = shared {
        (cast, AnalysisOrigin::Colleagues)
    } else {
        let mut cast = extract(sampling_rate)?;
        if let Some(title) = video_title {
            cast = cast.with_video_title(Some(title.clone()));
        }
        (cast, AnalysisOrigin::Extracted)
    };
    if let Err(problem) = store.save(source, &cast) {
        store_problems.push(problem);
    }
    Ok(ObtainedCast {
        cast,
        origin,
        extraction: None,
        store_problems,
        colleagues_problems,
    })
}

/// A cast extracted again by a re-analysis, with the teacher's choices carried over.
#[derive(Debug, Clone, PartialEq)]
pub struct ReanalysedCast {
    obtained: ObtainedCast,
    carried_over: CarriedOver,
}

impl ReanalysedCast {
    /// The fresh cast, never from the store, and the store failures met saving it. Its
    /// [`extraction`](ObtainedCast::extraction) is the cast as extracted, before the teacher's
    /// choices were carried over: a re-analysis is shared like any other extraction.
    #[must_use]
    pub const fn obtained(&self) -> &ObtainedCast {
        &self.obtained
    }

    /// Which of the teacher's choices were carried over.
    #[must_use]
    pub const fn carried_over(&self) -> CarriedOver {
        self.carried_over
    }

    /// Takes the fresh cast and the store failures met saving it.
    #[must_use]
    pub fn into_obtained(self) -> ObtainedCast {
        self.obtained
    }
}

/// Use case: the **re-analysis** of a stored cast, `previous`, of the video identified by
/// `source`. A fresh cast is extracted through `extract`, at `sampling_rate`, so that it
/// benefits from what person tracking and track stitching do now; the teacher's choices are
/// carried over to it by `carry_over`, from `previous` as stitched again by `stitching` (as the
/// teacher saw it last); it replaces `previous` in `store`.
///
/// The fresh cast keeps the title `extract` gives it (the title the video source reported while
/// downloading the video again), or, without one, the title `previous` had. It keeps when
/// `previous` was last danced: the class danced the video then, whatever its poses are now.
///
/// A failure to save is listed in the store problems: the fresh cast is still returned.
///
/// A re-analysis never asks the colleagues' server: the teacher asks for one because they doubt
/// the stored result, so the video is always studied on this computer.
///
/// # Errors
///
/// Returns the error of `extract`. Nothing is saved then: `previous` stays in the store as it
/// was.
pub fn reanalyse_cast<S, E>(
    store: &S,
    source: &VideoSourceId,
    previous: &Cast,
    sampling_rate: FrameRate,
    stitching: &TrackStitching,
    carry_over: &ChoiceCarryOver,
    extract: impl FnOnce(FrameRate) -> Result<Cast, E>,
) -> Result<ReanalysedCast, E>
where
    S: ChoreographyStore + ?Sized,
{
    let fresh = extract(sampling_rate)?;
    let previous = stitching
        .stitch_cast(previous)
        .unwrap_or_else(|| previous.clone());
    let title = fresh
        .video_title()
        .or_else(|| previous.video_title())
        .cloned();
    let extraction = fresh.clone().with_video_title(title.clone());
    let (cast, carried_over) = carry_over.carry_over(&previous, fresh);
    let cast = cast
        .with_video_title(title)
        .with_last_danced(previous.last_danced());
    let store_problems = store.save(source, &cast).err().into_iter().collect();
    Ok(ReanalysedCast {
        obtained: ObtainedCast {
            cast,
            origin: AnalysisOrigin::Extracted,
            extraction: Some(extraction),
            store_problems,
            colleagues_problems: Vec::new(),
        },
        carried_over,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jpeg::test_support::jpeg_of;
    use crate::test_support::{FakeStore, pose_at, rate, threshold, video_of_secs};
    use crate::{
        CarriedOver, LastDanced, PersonTrack, ReferenceMirroring, Timestamp, TrackId, VideoUrl,
    };
    use std::cell::Cell;

    fn stitching() -> TrackStitching {
        TrackStitching::new(threshold())
    }

    fn source(text: &str) -> VideoSourceId {
        VideoSourceId::from_url(&VideoUrl::parse(text).unwrap())
    }

    fn cast(sampling_fps: f64, x: f32) -> Cast {
        let track =
            PersonTrack::new(TrackId::new(0), vec![(Timestamp::ZERO, pose_at(x, 0.8))]).unwrap();
        Cast::new(
            video_of_secs(1),
            rate(sampling_fps),
            vec![Timestamp::ZERO],
            vec![track],
        )
        .unwrap()
    }

    #[test]
    fn contains_by_default_what_it_can_load() {
        let store = FakeStore::default();
        let kept = source("https://youtu.be/cK-nxKOJUY8");
        assert!(!store.contains(&kept));
        store.save(&kept, &cast(10.0, 0.5)).unwrap();
        assert!(store.contains(&kept));
        assert!(!store.contains(&source("https://youtu.be/aEOgKkd-4mM")));
        let broken = FakeStore {
            load_error: Some(ChoreographyStoreError::Unavailable("disk".into())),
            ..FakeStore::default()
        };
        broken
            .entries
            .borrow_mut()
            .insert(kept.clone(), cast(10.0, 0.5));
        assert!(
            !broken.contains(&kept),
            "an entry that cannot be read is not stored"
        );
    }

    /// Runs the use case with an extraction that counts its calls and returns `result`.
    fn obtain(
        store: &FakeStore,
        source: &VideoSourceId,
        sampling_fps: f64,
        result: Result<Cast, &'static str>,
        extractions: &Cell<usize>,
    ) -> Result<ObtainedCast, &'static str> {
        obtain_cast(
            store,
            source,
            rate(sampling_fps),
            None,
            &stitching(),
            None,
            |sampling_rate| {
                extractions.set(extractions.get() + 1);
                assert_eq!(sampling_rate, rate(sampling_fps));
                result
            },
        )
    }

    /// Runs a re-analysis of `previous` with an extraction that counts its calls and returns
    /// `result`.
    fn reanalyse(
        store: &FakeStore,
        source: &VideoSourceId,
        previous: &Cast,
        result: Result<Cast, &'static str>,
        extractions: &Cell<usize>,
    ) -> Result<ReanalysedCast, &'static str> {
        reanalyse_cast(
            store,
            source,
            previous,
            rate(10.0),
            &stitching(),
            &ChoiceCarryOver::new(threshold()),
            |sampling_rate| {
                extractions.set(extractions.get() + 1);
                assert_eq!(sampling_rate, rate(10.0));
                result
            },
        )
    }

    /// A 1 s cast at 10 fps of someone at 0.5 (track `left`) and someone at 1.3 (`right`), the
    /// one at 1.3 chosen.
    fn two_people(left: u32, right: u32) -> Cast {
        let timeline: Vec<Timestamp> = (0..10)
            .map(|index| Timestamp::from_millis(index * 100))
            .collect();
        let track = |id: u32, x: f32| {
            PersonTrack::new(
                TrackId::new(id),
                timeline.iter().map(|&at| (at, pose_at(x, 0.8))).collect(),
            )
            .unwrap()
        };
        Cast::with_reference_dancer(
            video_of_secs(1),
            rate(10.0),
            timeline.clone(),
            vec![track(left, 0.5), track(right, 1.3)],
            TrackId::new(right),
        )
        .unwrap()
    }

    #[test]
    fn reanalyses_a_stored_cast_and_carries_the_teachers_choices_over() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let previous = two_people(3, 8)
            .with_reference_mirroring(ReferenceMirroring::AsIs)
            .with_video_title(Some(title("Two dancers")));
        store.save(&id, &previous).unwrap();
        let extractions = Cell::new(0);
        let mut fresh = two_people(0, 1);
        fresh.choose_reference_dancer(TrackId::new(0)).unwrap();
        let reanalysed = reanalyse(&store, &id, &previous, Ok(fresh), &extractions).unwrap();
        assert_eq!(extractions.get(), 1);
        assert_eq!(reanalysed.carried_over(), CarriedOver::new(true, 0, 0));
        let cast = reanalysed.obtained().cast();
        assert!(!reanalysed.obtained().from_store());
        assert_eq!(cast.reference_dancer(), TrackId::new(1), "the one at 1.3");
        assert_eq!(cast.reference_mirroring(), ReferenceMirroring::AsIs);
        assert_eq!(
            cast.video_title(),
            Some(&title("Two dancers")),
            "the title it had"
        );
        assert_eq!(store.entries.borrow().get(&id), Some(cast), "replaced");
        assert_eq!(reanalysed.into_obtained().store_problems(), &[]);
    }

    #[test]
    fn keeps_when_the_reanalysed_video_was_last_danced() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let danced = LastDanced::from_unix_secs(1_799_000_000).unwrap();
        let previous = two_people(3, 8).with_last_danced(Some(danced));
        let reanalysed =
            reanalyse(&store, &id, &previous, Ok(two_people(0, 1)), &Cell::new(0)).unwrap();
        assert_eq!(reanalysed.obtained().cast().last_danced(), Some(danced));
        assert_eq!(
            store.entries.borrow().get(&id).map(Cast::last_danced),
            Some(Some(danced)),
            "stored with the fresh cast"
        );

        let never = reanalyse(
            &store,
            &id,
            &two_people(3, 8),
            Ok(two_people(0, 1)),
            &Cell::new(0),
        )
        .unwrap();
        assert_eq!(
            never.obtained().cast().last_danced(),
            None,
            "a video never danced stays so"
        );
    }

    #[test]
    fn gives_a_reanalysed_cast_the_title_reported_again() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let previous = two_people(3, 8).with_video_title(Some(title("Old")));
        let fresh = two_people(0, 1).with_video_title(Some(title("New")));
        let reanalysed = reanalyse(&store, &id, &previous, Ok(fresh), &Cell::new(0)).unwrap();
        assert_eq!(
            reanalysed.obtained().cast().video_title(),
            Some(&title("New"))
        );
    }

    #[test]
    fn a_failed_reanalysis_leaves_the_stored_cast_as_it_was() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let previous = two_people(3, 8);
        store.save(&id, &previous).unwrap();
        let extractions = Cell::new(0);
        let failed = reanalyse(&store, &id, &previous, Err("refused"), &extractions);
        assert_eq!(failed, Err("refused"));
        assert_eq!(store.saves.get(), 1, "nothing saved");
        assert_eq!(store.entries.borrow().get(&id), Some(&previous));
    }

    #[test]
    fn reports_a_failure_to_save_a_reanalysed_cast_but_still_returns_it() {
        let store = FakeStore {
            save_error: Some(ChoreographyStoreError::Unavailable("disk full".into())),
            ..FakeStore::default()
        };
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let reanalysed = reanalyse(
            &store,
            &id,
            &two_people(3, 8),
            Ok(two_people(0, 1)),
            &Cell::new(0),
        )
        .unwrap();
        assert_eq!(
            reanalysed.obtained().store_problems(),
            &[ChoreographyStoreError::Unavailable("disk full".into())]
        );
        assert_eq!(reanalysed.obtained().cast().candidates().len(), 2);
    }

    #[test]
    fn carries_over_from_the_stored_cast_as_stitched_again() {
        // The teacher's dancer was split in two tracks, joined on load: the choice holds for
        // the joined track, carried over to the fresh one.
        let timeline: Vec<Timestamp> = (0..10)
            .map(|index| Timestamp::from_millis(index * 100))
            .collect();
        let part = |id: u32, range: core::ops::Range<usize>| {
            PersonTrack::new(
                TrackId::new(id),
                timeline[range]
                    .iter()
                    .map(|&at| (at, pose_at(0.5, 0.8)))
                    .collect(),
            )
            .unwrap()
        };
        let previous = Cast::with_reference_dancer(
            video_of_secs(1),
            rate(10.0),
            timeline.clone(),
            vec![part(4, 0..5), part(6, 5..10)],
            TrackId::new(6),
        )
        .unwrap();
        let fresh = Cast::new(
            video_of_secs(1),
            rate(10.0),
            timeline.clone(),
            vec![part(0, 0..10)],
        )
        .unwrap();
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let reanalysed = reanalyse(&store, &id, &previous, Ok(fresh), &Cell::new(0)).unwrap();
        assert!(reanalysed.carried_over().reference_dancer());
        assert_eq!(
            reanalysed.obtained().cast().reference_dancer(),
            TrackId::new(0)
        );
    }

    #[test]
    fn extracts_and_saves_on_a_miss() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let extractions = Cell::new(0);
        let obtained = obtain(&store, &id, 10.0, Ok(cast(10.0, 0.5)), &extractions).unwrap();
        assert!(!obtained.from_store());
        assert_eq!(obtained.store_problems(), &[]);
        assert_eq!(obtained.cast(), &cast(10.0, 0.5));
        assert_eq!(extractions.get(), 1);
        assert_eq!(store.entries.borrow().get(&id), Some(&cast(10.0, 0.5)));
    }

    #[test]
    fn returns_the_stored_choreography_without_extracting_on_a_hit() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        store.save(&id, &cast(10.0, 0.3)).unwrap();
        let extractions = Cell::new(0);
        let obtained = obtain(&store, &id, 10.0, Ok(cast(10.0, 0.9)), &extractions).unwrap();
        assert!(obtained.from_store());
        assert_eq!(obtained.store_problems(), &[]);
        assert_eq!(obtained.into_cast(), cast(10.0, 0.3));
        assert_eq!(extractions.get(), 0);
        assert_eq!(store.saves.get(), 1, "a hit is not saved again");
    }

    #[test]
    fn hits_for_another_address_of_the_same_video() {
        let store = FakeStore::default();
        store
            .save(
                &source("https://www.youtube.com/watch?v=cK-nxKOJUY8"),
                &cast(10.0, 0.3),
            )
            .unwrap();
        let extractions = Cell::new(0);
        let obtained = obtain(
            &store,
            &source("https://youtu.be/cK-nxKOJUY8?t=5"),
            10.0,
            Ok(cast(10.0, 0.9)),
            &extractions,
        )
        .unwrap();
        assert!(obtained.from_store());
        assert_eq!(extractions.get(), 0);
    }

    #[test]
    fn extracts_again_and_replaces_an_entry_with_another_sampling_rate() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        store.save(&id, &cast(5.0, 0.3)).unwrap();
        let extractions = Cell::new(0);
        let obtained = obtain(&store, &id, 10.0, Ok(cast(10.0, 0.9)), &extractions).unwrap();
        assert!(!obtained.from_store());
        assert_eq!(extractions.get(), 1);
        assert_eq!(store.entries.borrow().get(&id), Some(&cast(10.0, 0.9)));
    }

    #[test]
    fn extracts_again_when_the_stored_entry_is_damaged_or_unknown() {
        for problem in [
            ChoreographyStoreError::Corrupted("unexpected end of file".into()),
            ChoreographyStoreError::UnsupportedVersion(2),
            ChoreographyStoreError::Unavailable("access denied".into()),
        ] {
            let store = FakeStore {
                load_error: Some(problem.clone()),
                ..FakeStore::default()
            };
            let id = source("https://youtu.be/cK-nxKOJUY8");
            let extractions = Cell::new(0);
            let obtained = obtain(&store, &id, 10.0, Ok(cast(10.0, 0.9)), &extractions).unwrap();
            assert!(!obtained.from_store());
            assert_eq!(obtained.store_problems(), &[problem]);
            assert_eq!(extractions.get(), 1);
            assert_eq!(store.saves.get(), 1, "the damaged entry is replaced");
        }
    }

    #[test]
    fn still_returns_the_choreography_when_saving_fails() {
        let store = FakeStore {
            save_error: Some(ChoreographyStoreError::Unavailable("disk full".into())),
            ..FakeStore::default()
        };
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let extractions = Cell::new(0);
        let obtained = obtain(&store, &id, 10.0, Ok(cast(10.0, 0.9)), &extractions).unwrap();
        assert_eq!(obtained.cast(), &cast(10.0, 0.9));
        assert_eq!(
            obtained.store_problems(),
            &[ChoreographyStoreError::Unavailable("disk full".into())]
        );
    }

    #[test]
    fn reports_both_a_failed_load_and_a_failed_save() {
        let store = FakeStore {
            load_error: Some(ChoreographyStoreError::Unavailable("read".into())),
            save_error: Some(ChoreographyStoreError::Unavailable("write".into())),
            ..FakeStore::default()
        };
        let extractions = Cell::new(0);
        let obtained = obtain(
            &store,
            &source("https://example.com/v.mp4"),
            10.0,
            Ok(cast(10.0, 0.9)),
            &extractions,
        )
        .unwrap();
        assert_eq!(obtained.store_problems().len(), 2);
    }

    #[test]
    fn returns_the_extraction_error_and_saves_nothing() {
        let store = FakeStore::default();
        let extractions = Cell::new(0);
        let result = obtain(
            &store,
            &source("https://example.com/v.mp4"),
            10.0,
            Err("cancelled"),
            &extractions,
        );
        assert_eq!(result, Err("cancelled"));
        assert_eq!(store.saves.get(), 0);
        assert_eq!(store.entries.borrow().len(), 0);
    }

    #[test]
    fn keeps_different_videos_apart() {
        let store = FakeStore::default();
        store
            .save(&source("https://youtu.be/aEOgKkd-4mM"), &cast(10.0, 0.3))
            .unwrap();
        let extractions = Cell::new(0);
        let obtained = obtain(
            &store,
            &source("https://youtu.be/cK-nxKOJUY8"),
            10.0,
            Ok(cast(10.0, 0.9)),
            &extractions,
        )
        .unwrap();
        assert!(!obtained.from_store());
        assert_eq!(store.entries.borrow().len(), 2);
    }

    fn title(text: &str) -> VideoTitle {
        VideoTitle::new(text).unwrap()
    }

    #[test]
    fn gives_a_freshly_extracted_cast_the_reported_title() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let obtained = obtain_cast(
            &store,
            &id,
            rate(10.0),
            Some(&title("Kids dance")),
            &stitching(),
            None,
            |_| Ok::<_, ()>(cast(10.0, 0.5)),
        )
        .unwrap();
        assert_eq!(obtained.cast().video_title(), Some(&title("Kids dance")));
        let saved = store.entries.borrow().get(&id).cloned().unwrap();
        assert_eq!(saved.video_title(), Some(&title("Kids dance")));
    }

    #[test]
    fn gives_a_stored_cast_without_a_title_the_reported_one_and_saves_it() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        store.save(&id, &cast(10.0, 0.3)).unwrap();
        let obtained = obtain_cast(
            &store,
            &id,
            rate(10.0),
            Some(&title("Kids dance")),
            &stitching(),
            None,
            |_| Err("no extraction expected"),
        )
        .unwrap();
        assert!(obtained.from_store());
        assert_eq!(obtained.cast().video_title(), Some(&title("Kids dance")));
        assert_eq!(store.saves.get(), 2, "saved again with the title");
        assert_eq!(
            store.entries.borrow().get(&id).unwrap().video_title(),
            Some(&title("Kids dance"))
        );
    }

    #[test]
    fn keeps_a_stored_title_when_none_is_reported_or_it_is_the_same() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        let titled = cast(10.0, 0.3).with_video_title(Some(title("Kids dance")));
        store.save(&id, &titled).unwrap();
        for reported in [None, Some(title("Kids dance"))] {
            let obtained = obtain_cast(
                &store,
                &id,
                rate(10.0),
                reported.as_ref(),
                &stitching(),
                None,
                |_| Err("no extraction expected"),
            )
            .unwrap();
            assert_eq!(obtained.cast(), &titled);
        }
        assert_eq!(store.saves.get(), 1, "nothing changed, nothing saved");
    }

    #[test]
    fn reports_a_failure_to_save_a_new_title_but_still_uses_it() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        store.save(&id, &cast(10.0, 0.3)).unwrap();
        let store = FakeStore {
            save_error: Some(ChoreographyStoreError::Unavailable("read-only".into())),
            entries: store.entries,
            ..FakeStore::default()
        };
        let obtained = obtain_cast(
            &store,
            &id,
            rate(10.0),
            Some(&title("Renamed")),
            &stitching(),
            None,
            |_| Err("no extraction expected"),
        )
        .unwrap();
        assert_eq!(obtained.cast().video_title(), Some(&title("Renamed")));
        assert_eq!(
            obtained.store_problems(),
            &[ChoreographyStoreError::Unavailable("read-only".into())]
        );
    }

    /// A cast stored before track stitching: one dancer split into two tracks, the first 3 s
    /// and the next 3 s, with the teacher's choices on the later part.
    fn split_cast() -> Cast {
        let part = |id: u32, from: u64| {
            let poses = (from..from + 30)
                .map(|index| (Timestamp::from_millis(index * 100), pose_at(0.5, 0.8)))
                .collect();
            PersonTrack::new(TrackId::new(id), poses).unwrap()
        };
        let timeline = (0..100)
            .map(|index| Timestamp::from_millis(index * 100))
            .collect();
        Cast::with_reference_dancer(
            video_of_secs(10),
            rate(10.0),
            timeline,
            vec![part(0, 0), part(1, 30)],
            TrackId::new(1),
        )
        .unwrap()
        .with_reference_mirroring(ReferenceMirroring::AsIs)
        .with_video_title(Some(title("Solo")))
    }

    #[test]
    fn stitches_a_stored_cast_again_and_saves_it_with_the_teachers_choices() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/4HtI3NYDNXs");
        store.save(&id, &split_cast()).unwrap();
        let obtained = obtain_cast(&store, &id, rate(10.0), None, &stitching(), None, |_| {
            Err("no extraction expected")
        })
        .unwrap();
        assert!(obtained.from_store());
        let cast = obtained.cast();
        assert_eq!(cast.candidates().len(), 1);
        assert_eq!(cast.candidates()[0].pose_count(), 60);
        assert_eq!(cast.reference_dancer(), TrackId::new(0), "the part chosen");
        assert_eq!(cast.reference_mirroring(), ReferenceMirroring::AsIs);
        assert_eq!(cast.video_title(), Some(&title("Solo")));
        assert_eq!(store.saves.get(), 2, "saved again once stitched");
        assert_eq!(store.entries.borrow().get(&id), Some(cast));

        let again = obtain_cast(&store, &id, rate(10.0), None, &stitching(), None, |_| {
            Err("no extraction expected")
        })
        .unwrap();
        assert_eq!(again.cast(), cast);
        assert_eq!(store.saves.get(), 2, "a stitched cast is not saved again");
    }

    #[test]
    fn saves_a_stored_cast_stitched_and_retitled_once() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/4HtI3NYDNXs");
        store.save(&id, &split_cast()).unwrap();
        let obtained = obtain_cast(
            &store,
            &id,
            rate(10.0),
            Some(&title("Solo dance")),
            &stitching(),
            None,
            |_| Err("no extraction expected"),
        )
        .unwrap();
        assert_eq!(obtained.cast().candidates().len(), 1);
        assert_eq!(obtained.cast().video_title(), Some(&title("Solo dance")));
        assert_eq!(store.saves.get(), 2);
    }

    #[test]
    fn returns_a_stored_cast_with_the_teachers_joins_without_saving_it_again() {
        let parts = |id: u32, x: f32| {
            let poses = (0..10)
                .map(|index| (Timestamp::from_millis(index * 100), pose_at(x, 0.8)))
                .collect();
            PersonTrack::new(TrackId::new(id), poses).unwrap()
        };
        let parted = Cast::new(
            video_of_secs(1),
            rate(10.0),
            (0..10)
                .map(|index| Timestamp::from_millis(index * 100))
                .collect(),
            vec![parts(0, 0.5), parts(1, 1.5)],
        )
        .unwrap();
        let joined = crate::CandidateJoining::new(threshold())
            .join(&parted, &[TrackId::new(0), TrackId::new(1)])
            .unwrap();
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        store.save(&id, &joined).unwrap();
        let extractions = Cell::new(0);
        let obtained = obtain(&store, &id, 10.0, Ok(cast(10.0, 0.9)), &extractions).unwrap();
        assert!(obtained.from_store());
        assert_eq!(obtained.cast(), &joined);
        assert_eq!(obtained.cast().joins().len(), 1);
        assert_eq!(extractions.get(), 0);
        assert_eq!(
            store.saves.get(),
            1,
            "nothing to stitch, nothing saved again"
        );
    }

    #[test]
    fn lists_and_deletes_stored_casts_through_the_port() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        assert_eq!(store.list().unwrap(), StoredCasts::default());
        store.save(&id, &cast(10.0, 0.3)).unwrap();
        let listed = store.list().unwrap();
        assert_eq!(listed.casts(), &[(id.clone(), cast(10.0, 0.3))]);
        assert_eq!(listed.problems(), &[]);
        store.delete(&id).unwrap();
        store.delete(&id).unwrap();
        assert_eq!(store.list().unwrap().casts(), &[]);
    }

    #[test]
    fn keeps_a_video_thumbnail_with_the_cast_and_deletes_it_with_it_through_the_port() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        assert_eq!(store.load_thumbnail(&id), Ok(None));
        let thumbnail = VideoThumbnail::from_jpeg(jpeg_of(320, 180)).unwrap();
        store.save(&id, &cast(10.0, 0.3)).unwrap();
        store.save_thumbnail(&id, &thumbnail).unwrap();
        assert_eq!(store.load_thumbnail(&id), Ok(Some(thumbnail)));
        store.delete(&id).unwrap();
        assert_eq!(store.load_thumbnail(&id), Ok(None));
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            ChoreographyStoreError::Unavailable("access denied".into()).to_string(),
            "the choreography storage is not available: access denied"
        );
        assert_eq!(
            ChoreographyStoreError::Corrupted("bad json".into()).to_string(),
            "the stored choreography is damaged: bad json"
        );
        assert_eq!(
            ChoreographyStoreError::UnsupportedVersion(7).to_string(),
            "the stored choreography has format version 7, which this version of the app \
             cannot read"
        );
    }

    #[test]
    fn is_a_standard_error_without_a_source() {
        let error: &dyn std::error::Error = &ChoreographyStoreError::UnsupportedVersion(2);
        assert!(error.source().is_none());
    }

    mod with_the_colleagues_server {
        use core::time::Duration;

        use super::*;
        use crate::analysis_profile::test_support::{profile, rtmpose_s, yolox_tiny};
        use crate::test_support::{FakeSharedAnalyses, extracted_cast, youtube};
        use crate::{
            AnalysisMisfit, AnalysisProfile, Cancellation, ExtractionTime, SharedAnalysis,
        };

        const NOW: ExtractionTime = ExtractionTime::from_unix_secs(1_800_000_000);

        /// The shared analysis of [`extracted_cast`] for the group of kids.
        fn shared() -> SharedAnalysis {
            SharedAnalysis::of_extraction(profile(), &youtube(), extracted_cast()).unwrap()
        }

        /// A server holding [`shared`].
        fn server_with_the_kids() -> FakeSharedAnalyses {
            let analysis = shared();
            FakeSharedAnalyses::holding(analysis.key(), analysis)
        }

        /// Runs the use case for `source` at 10 fps with the server `server`, the local copy
        /// lasting `local_copy`, and an extraction that counts its calls and gives a cast of
        /// someone at 0.9.
        fn obtain_with(
            store: &FakeStore,
            server: &FakeSharedAnalyses,
            source: &VideoSourceId,
            local_copy: Duration,
            reported: Option<&VideoTitle>,
            extractions: &Cell<usize>,
        ) -> Result<ObtainedCast, &'static str> {
            let profile = profile();
            let cancellation = Cancellation::new();
            obtain_cast(
                store,
                source,
                rate(10.0),
                reported,
                &stitching(),
                Some(ColleaguesLookup::new(
                    server,
                    &profile,
                    local_copy,
                    NOW,
                    &cancellation,
                )),
                |_| {
                    extractions.set(extractions.get() + 1);
                    Ok(cast(10.0, 0.9))
                },
            )
        }

        #[test]
        fn uses_a_shared_analysis_that_fits_and_keeps_it_in_the_store() {
            let store = FakeStore::default();
            let server = server_with_the_kids();
            let extractions = Cell::new(0);
            let obtained = obtain_with(
                &store,
                &server,
                &youtube(),
                Duration::from_millis(1400),
                Some(&title("Kids group dance (official)")),
                &extractions,
            )
            .unwrap();
            assert_eq!(obtained.origin(), AnalysisOrigin::Colleagues);
            assert!(!obtained.from_store());
            assert_eq!(obtained.extraction(), None, "nothing to share back");
            assert_eq!(extractions.get(), 0, "the pose models are not needed");
            let cast = obtained.cast();
            assert_eq!(cast.candidates(), extracted_cast().candidates());
            assert_eq!(cast.reference_dancer(), cast.proposed().id());
            assert_eq!(cast.reference_mirroring(), ReferenceMirroring::Mirrored);
            assert_eq!(
                cast.video_title(),
                Some(&title("Kids group dance (official)"))
            );
            assert_eq!(cast.extraction_time(), Some(NOW));
            assert_eq!(store.entries.borrow().get(&youtube()), Some(cast));
            assert_eq!(obtained.colleagues_problems(), &[]);
            assert_eq!(obtained.store_problems(), &[]);
            assert_eq!(server.finds.get(), 1);
        }

        #[test]
        fn never_asks_the_server_when_the_store_has_the_cast() {
            let store = FakeStore::default();
            store.save(&youtube(), &cast(10.0, 0.3)).unwrap();
            let server = server_with_the_kids();
            let extractions = Cell::new(0);
            let obtained = obtain_with(
                &store,
                &server,
                &youtube(),
                Duration::from_secs(1),
                None,
                &extractions,
            )
            .unwrap();
            assert_eq!(obtained.origin(), AnalysisOrigin::Store);
            assert_eq!(obtained.cast(), &cast(10.0, 0.3));
            assert_eq!(server.finds.get(), 0);
            assert_eq!(extractions.get(), 0);
        }

        #[test]
        fn extracts_on_a_miss_and_offers_the_extraction_for_sharing() {
            let store = FakeStore::default();
            let server = FakeSharedAnalyses::default();
            let extractions = Cell::new(0);
            let obtained = obtain_with(
                &store,
                &server,
                &youtube(),
                Duration::from_secs(1),
                None,
                &extractions,
            )
            .unwrap();
            assert_eq!(obtained.origin(), AnalysisOrigin::Extracted);
            assert_eq!(extractions.get(), 1);
            assert_eq!(server.finds.get(), 1);
            assert_eq!(obtained.extraction(), Some(&cast(10.0, 0.9)));
            assert_eq!(obtained.colleagues_problems(), &[], "a miss is no problem");
            assert_eq!(
                store.entries.borrow().get(&youtube()),
                Some(&cast(10.0, 0.9))
            );
        }

        #[test]
        fn falls_back_to_extraction_when_the_server_fails() {
            for failure in [
                SharedAnalysesError::Unreachable("timeout".into()),
                SharedAnalysesError::KeyRefused,
                SharedAnalysesError::Refused("unsupportedFormat".into()),
                SharedAnalysesError::Invalid("not gzip".into()),
            ] {
                let store = FakeStore::default();
                let server = FakeSharedAnalyses::failing(failure.clone());
                let extractions = Cell::new(0);
                let obtained = obtain_with(
                    &store,
                    &server,
                    &youtube(),
                    Duration::from_secs(1),
                    None,
                    &extractions,
                )
                .unwrap();
                assert_eq!(obtained.origin(), AnalysisOrigin::Extracted);
                assert_eq!(extractions.get(), 1);
                assert_eq!(obtained.colleagues_problems(), &[failure]);
                assert_eq!(obtained.store_problems(), &[]);
            }
        }

        #[test]
        fn studies_the_video_locally_when_the_shared_analysis_is_of_another_length() {
            let store = FakeStore::default();
            let server = server_with_the_kids();
            let extractions = Cell::new(0);
            let local = Duration::from_secs(2) + Duration::from_millis(1);
            let obtained =
                obtain_with(&store, &server, &youtube(), local, None, &extractions).unwrap();
            assert_eq!(obtained.origin(), AnalysisOrigin::Extracted);
            assert_eq!(extractions.get(), 1);
            let misfit = AnalysisMisfit::OtherLength {
                shared: Duration::from_secs(1),
                local,
            };
            assert_eq!(
                obtained.colleagues_problems(),
                &[SharedAnalysesError::Invalid(misfit.to_string())]
            );
        }

        #[test]
        fn studies_the_video_locally_when_the_shared_analysis_has_another_profile() {
            let revised =
                AnalysisProfile::new(2, 2, rate(10.0), rtmpose_s(), yolox_tiny()).unwrap();
            let other =
                SharedAnalysis::of_extraction(revised, &youtube(), extracted_cast()).unwrap();
            let server = FakeSharedAnalyses::holding(profile().key_of(&youtube()).unwrap(), other);
            let extractions = Cell::new(0);
            let obtained = obtain_with(
                &FakeStore::default(),
                &server,
                &youtube(),
                Duration::from_secs(1),
                None,
                &extractions,
            )
            .unwrap();
            assert_eq!(obtained.origin(), AnalysisOrigin::Extracted);
            assert_eq!(
                obtained.colleagues_problems(),
                &[SharedAnalysesError::Invalid(
                    AnalysisMisfit::OtherProfile.to_string()
                )]
            );
        }

        #[test]
        fn never_asks_the_server_for_an_address_that_is_not_a_youtube_video() {
            let server = server_with_the_kids();
            let extractions = Cell::new(0);
            let obtained = obtain_with(
                &FakeStore::default(),
                &server,
                &source("https://school.example/videos/dance.mp4?token=secret"),
                Duration::from_secs(1),
                None,
                &extractions,
            )
            .unwrap();
            assert_eq!(obtained.origin(), AnalysisOrigin::Extracted);
            assert_eq!(server.finds.get(), 0);
            assert_eq!(obtained.colleagues_problems(), &[]);
        }

        #[test]
        fn does_not_ask_with_a_profile_of_another_sampling_rate() {
            let server = server_with_the_kids();
            let profile = profile();
            let cancellation = Cancellation::new();
            let obtained = obtain_cast(
                &FakeStore::default(),
                &youtube(),
                rate(5.0),
                None,
                &stitching(),
                Some(ColleaguesLookup::new(
                    &server,
                    &profile,
                    Duration::from_secs(1),
                    NOW,
                    &cancellation,
                )),
                |_| Ok::<_, ()>(cast(5.0, 0.9)),
            )
            .unwrap();
            assert_eq!(obtained.origin(), AnalysisOrigin::Extracted);
            assert_eq!(server.finds.get(), 0);
            assert!(matches!(
                obtained.colleagues_problems(),
                [SharedAnalysesError::Invalid(_)]
            ));
        }

        #[test]
        fn returns_the_extraction_error_when_both_the_server_and_extraction_fail() {
            let server = FakeSharedAnalyses::failing(SharedAnalysesError::KeyRefused);
            let profile = profile();
            let cancellation = Cancellation::new();
            let store = FakeStore::default();
            let result = obtain_cast(
                &store,
                &youtube(),
                rate(10.0),
                None,
                &stitching(),
                Some(ColleaguesLookup::new(
                    &server,
                    &profile,
                    Duration::from_secs(1),
                    NOW,
                    &cancellation,
                )),
                |_| Err("cancelled"),
            );
            assert_eq!(result, Err("cancelled"));
            assert_eq!(store.saves.get(), 0);
        }

        #[test]
        fn still_uses_a_shared_analysis_that_cannot_be_saved() {
            let store = FakeStore {
                save_error: Some(ChoreographyStoreError::Unavailable("disk full".into())),
                ..FakeStore::default()
            };
            let obtained = obtain_with(
                &store,
                &server_with_the_kids(),
                &youtube(),
                Duration::from_secs(1),
                None,
                &Cell::new(0),
            )
            .unwrap();
            assert_eq!(obtained.origin(), AnalysisOrigin::Colleagues);
            assert_eq!(
                obtained.cast().video_title(),
                Some(&title("Kids group dance")),
                "the shared title without a reported one"
            );
            assert_eq!(
                obtained.store_problems(),
                &[ChoreographyStoreError::Unavailable("disk full".into())]
            );
        }

        #[test]
        fn a_reanalysis_never_asks_and_offers_the_extraction_without_the_teachers_choices() {
            let server = server_with_the_kids();
            let store = FakeStore::default();
            let id = youtube();
            let previous = two_people(3, 8)
                .with_reference_mirroring(ReferenceMirroring::AsIs)
                .with_last_danced(Some(LastDanced::from_unix_secs(1_799_000_000).unwrap()));
            let mut fresh = two_people(0, 1).with_video_title(Some(title("Two dancers")));
            fresh.choose_reference_dancer(TrackId::new(0)).unwrap();
            let reanalysed =
                reanalyse(&store, &id, &previous, Ok(fresh.clone()), &Cell::new(0)).unwrap();
            assert_eq!(server.finds.get(), 0, "the server is never asked");
            let obtained = reanalysed.obtained();
            assert_eq!(obtained.origin(), AnalysisOrigin::Extracted);
            assert_eq!(obtained.cast().reference_dancer(), TrackId::new(1));
            assert_eq!(obtained.extraction(), Some(&fresh), "as extracted");
            let shared = SharedAnalysis::of_extraction(
                profile(),
                &id,
                obtained.extraction().unwrap().clone(),
            );
            assert!(shared.is_ok(), "{shared:?}");
            assert!(
                SharedAnalysis::of_extraction(profile(), &id, obtained.cast().clone()).is_err(),
                "the cast with the teacher's choices is not shareable"
            );
        }

        #[test]
        fn a_stored_cast_offers_nothing_to_share() {
            let store = FakeStore::default();
            store.save(&youtube(), &cast(10.0, 0.3)).unwrap();
            let obtained =
                obtain(&store, &youtube(), 10.0, Ok(cast(10.0, 0.9)), &Cell::new(0)).unwrap();
            assert_eq!(obtained.extraction(), None);
            assert_eq!(obtained.colleagues_problems(), &[]);
        }
    }
}
