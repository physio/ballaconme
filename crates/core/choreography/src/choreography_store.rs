//! The choreography store port, and the use case that reuses stored casts.

use core::fmt;

use crate::{
    CarriedOver, Cast, ChoiceCarryOver, FrameRate, TrackStitching, VideoSourceId, VideoThumbnail,
    VideoTitle,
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

/// A cast, whether it came from the choreography store, and the store failures that were
/// worked around while getting it.
#[derive(Debug, Clone, PartialEq)]
pub struct ObtainedCast {
    cast: Cast,
    from_store: bool,
    store_problems: Vec<ChoreographyStoreError>,
}

impl ObtainedCast {
    /// The cast.
    #[must_use]
    pub const fn cast(&self) -> &Cast {
        &self.cast
    }

    /// Whether the cast was found in the store rather than extracted.
    #[must_use]
    pub const fn from_store(&self) -> bool {
        self.from_store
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
/// from `store` when it is there, with the reference dancer chosen last time, and otherwise
/// through `extract`, which receives the sampling rate to use. A freshly extracted cast is
/// saved in `store`.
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
/// The store only saves time: its failures never prevent getting a cast. A stored
/// entry with another sampling rate, damaged, written in an unknown format or unreadable is
/// extracted again and replaced, and failures are listed in
/// [`ObtainedCast::store_problems`].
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
                from_store: true,
                store_problems,
            });
        }
        Ok(_) => {}
        Err(problem) => store_problems.push(problem),
    }
    let mut cast = extract(sampling_rate)?;
    if let Some(title) = video_title {
        cast = cast.with_video_title(Some(title.clone()));
    }
    if let Err(problem) = store.save(source, &cast) {
        store_problems.push(problem);
    }
    Ok(ObtainedCast {
        cast,
        from_store: false,
        store_problems,
    })
}

/// A cast extracted again by a re-analysis, with the teacher's choices carried over.
#[derive(Debug, Clone, PartialEq)]
pub struct ReanalysedCast {
    obtained: ObtainedCast,
    carried_over: CarriedOver,
}

impl ReanalysedCast {
    /// The fresh cast, never from the store, and the store failures met saving it.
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
    let (cast, carried_over) = carry_over.carry_over(&previous, fresh);
    let cast = cast
        .with_video_title(title)
        .with_last_danced(previous.last_danced());
    let store_problems = store.save(source, &cast).err().into_iter().collect();
    Ok(ReanalysedCast {
        obtained: ObtainedCast {
            cast,
            from_store: false,
            store_problems,
        },
        carried_over,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jpeg::test_support::jpeg_of;
    use crate::test_support::{pose_at, rate, threshold, video_of_secs};
    use crate::{
        CarriedOver, LastDanced, PersonTrack, ReferenceMirroring, Timestamp, TrackId, VideoUrl,
    };
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    /// A fake store in memory, that can be told to fail.
    #[derive(Default)]
    struct FakeStore {
        entries: RefCell<HashMap<VideoSourceId, Cast>>,
        thumbnails: RefCell<HashMap<VideoSourceId, VideoThumbnail>>,
        load_error: Option<ChoreographyStoreError>,
        save_error: Option<ChoreographyStoreError>,
        saves: Cell<usize>,
    }

    impl ChoreographyStore for FakeStore {
        fn load(&self, source: &VideoSourceId) -> Result<Option<Cast>, ChoreographyStoreError> {
            if let Some(error) = &self.load_error {
                return Err(error.clone());
            }
            Ok(self.entries.borrow().get(source).cloned())
        }

        fn save(&self, source: &VideoSourceId, cast: &Cast) -> Result<(), ChoreographyStoreError> {
            self.saves.set(self.saves.get() + 1);
            if let Some(error) = &self.save_error {
                return Err(error.clone());
            }
            self.entries
                .borrow_mut()
                .insert(source.clone(), cast.clone());
            Ok(())
        }

        fn list(&self) -> Result<StoredCasts, ChoreographyStoreError> {
            let casts = self
                .entries
                .borrow()
                .iter()
                .map(|(source, cast)| (source.clone(), cast.clone()))
                .collect();
            Ok(StoredCasts::new(casts, Vec::new()))
        }

        fn delete(&self, source: &VideoSourceId) -> Result<(), ChoreographyStoreError> {
            self.entries.borrow_mut().remove(source);
            self.thumbnails.borrow_mut().remove(source);
            Ok(())
        }

        fn save_thumbnail(
            &self,
            source: &VideoSourceId,
            thumbnail: &VideoThumbnail,
        ) -> Result<(), ChoreographyStoreError> {
            self.thumbnails
                .borrow_mut()
                .insert(source.clone(), thumbnail.clone());
            Ok(())
        }

        fn load_thumbnail(
            &self,
            source: &VideoSourceId,
        ) -> Result<Option<VideoThumbnail>, ChoreographyStoreError> {
            Ok(self.thumbnails.borrow().get(source).cloned())
        }
    }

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
        let obtained = obtain_cast(&store, &id, rate(10.0), None, &stitching(), |_| {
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

        let again = obtain_cast(&store, &id, rate(10.0), None, &stitching(), |_| {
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
}
