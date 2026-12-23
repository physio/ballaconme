//! The choreography store port, and the use case that reuses stored casts.

use core::fmt;

use crate::{Cast, FrameRate, VideoSourceId};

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

/// Port: keeps the cast of each reference video between runs, keyed by video source id, so
/// that a video is processed only once.
///
/// A cast holds the person tracks of every candidate and the reference dancer the teacher
/// chose, so choosing another reference dancer later needs no new extraction, and the choice is
/// remembered: saving the cast again after a choice replaces the entry.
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
/// The store only saves time: its failures never prevent getting a cast. A stored
/// entry with another sampling rate, damaged, written in an unknown format or unreadable is
/// extracted again and replaced, and failures are listed in
/// [`ObtainedChoreography::store_problems`].
///
/// # Errors
///
/// Returns the error of `extract` when extraction is needed and fails. Nothing is saved then.
pub fn obtain_cast<S, E>(
    store: &S,
    source: &VideoSourceId,
    sampling_rate: FrameRate,
    extract: impl FnOnce(FrameRate) -> Result<Cast, E>,
) -> Result<ObtainedCast, E>
where
    S: ChoreographyStore + ?Sized,
{
    let mut store_problems = Vec::new();
    match store.load(source) {
        Ok(Some(stored)) if stored.sampling_rate() == sampling_rate => {
            return Ok(ObtainedCast {
                cast: stored,
                from_store: true,
                store_problems,
            });
        }
        Ok(_) => {}
        Err(problem) => store_problems.push(problem),
    }
    let cast = extract(sampling_rate)?;
    if let Err(problem) = store.save(source, &cast) {
        store_problems.push(problem);
    }
    Ok(ObtainedCast {
        cast,
        from_store: false,
        store_problems,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, rate, video_of_secs};
    use crate::{PersonTrack, Timestamp, TrackId, VideoUrl};
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    /// A fake store in memory, that can be told to fail.
    #[derive(Default)]
    struct FakeStore {
        entries: RefCell<HashMap<VideoSourceId, Cast>>,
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
        obtain_cast(store, source, rate(sampling_fps), |sampling_rate| {
            extractions.set(extractions.get() + 1);
            assert_eq!(sampling_rate, rate(sampling_fps));
            result
        })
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
