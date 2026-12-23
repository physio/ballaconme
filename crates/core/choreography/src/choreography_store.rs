//! The choreography store port, and the use case that reuses stored choreographies.

use core::fmt;

use crate::{Choreography, FrameRate, VideoSourceId};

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

/// Port: keeps choreographies between runs, keyed by video source id.
pub trait ChoreographyStore {
    /// The choreography stored for `source`, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns a [`ChoreographyStoreError`] when the storage cannot be read, or the stored
    /// choreography is damaged or in an unknown format.
    fn load(&self, source: &VideoSourceId) -> Result<Option<Choreography>, ChoreographyStoreError>;

    /// Stores `choreography` for `source`, replacing any earlier one.
    ///
    /// # Errors
    ///
    /// Returns a [`ChoreographyStoreError`] when the storage cannot be written.
    fn save(
        &self,
        source: &VideoSourceId,
        choreography: &Choreography,
    ) -> Result<(), ChoreographyStoreError>;
}

/// A choreography, whether it came from the choreography store, and the store failures that
/// were worked around while getting it.
#[derive(Debug, Clone, PartialEq)]
pub struct ObtainedChoreography {
    choreography: Choreography,
    from_store: bool,
    store_problems: Vec<ChoreographyStoreError>,
}

impl ObtainedChoreography {
    /// The choreography.
    #[must_use]
    pub const fn choreography(&self) -> &Choreography {
        &self.choreography
    }

    /// Whether the choreography was found in the store rather than extracted.
    #[must_use]
    pub const fn from_store(&self) -> bool {
        self.from_store
    }

    /// The store failures that did not prevent getting the choreography: a stored entry that
    /// could not be read, or a fresh choreography that could not be saved.
    #[must_use]
    pub fn store_problems(&self) -> &[ChoreographyStoreError] {
        &self.store_problems
    }

    /// Takes the choreography.
    #[must_use]
    pub fn into_choreography(self) -> Choreography {
        self.choreography
    }
}

/// Use case: gets the choreography of the video identified by `source`, sampled at
/// `sampling_rate`, from `store` when it is there, and otherwise through `extract`, which
/// receives the sampling rate to use. A freshly extracted choreography is saved in `store`.
///
/// The store only saves time: its failures never prevent getting a choreography. A stored
/// entry with another sampling rate, damaged, written in an unknown format or unreadable is
/// extracted again and replaced, and failures are listed in
/// [`ObtainedChoreography::store_problems`].
///
/// # Errors
///
/// Returns the error of `extract` when extraction is needed and fails. Nothing is saved then.
pub fn obtain_choreography<S, E>(
    store: &S,
    source: &VideoSourceId,
    sampling_rate: FrameRate,
    extract: impl FnOnce(FrameRate) -> Result<Choreography, E>,
) -> Result<ObtainedChoreography, E>
where
    S: ChoreographyStore + ?Sized,
{
    let mut store_problems = Vec::new();
    match store.load(source) {
        Ok(Some(stored)) if stored.sampling_rate() == sampling_rate => {
            return Ok(ObtainedChoreography {
                choreography: stored,
                from_store: true,
                store_problems,
            });
        }
        Ok(_) => {}
        Err(problem) => store_problems.push(problem),
    }
    let choreography = extract(sampling_rate)?;
    if let Err(problem) = store.save(source, &choreography) {
        store_problems.push(problem);
    }
    Ok(ObtainedChoreography {
        choreography,
        from_store: false,
        store_problems,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, rate, video_of_secs};
    use crate::{PoseSample, Timestamp, VideoUrl};
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    /// A fake store in memory, that can be told to fail.
    #[derive(Default)]
    struct FakeStore {
        entries: RefCell<HashMap<VideoSourceId, Choreography>>,
        load_error: Option<ChoreographyStoreError>,
        save_error: Option<ChoreographyStoreError>,
        saves: Cell<usize>,
    }

    impl ChoreographyStore for FakeStore {
        fn load(
            &self,
            source: &VideoSourceId,
        ) -> Result<Option<Choreography>, ChoreographyStoreError> {
            if let Some(error) = &self.load_error {
                return Err(error.clone());
            }
            Ok(self.entries.borrow().get(source).cloned())
        }

        fn save(
            &self,
            source: &VideoSourceId,
            choreography: &Choreography,
        ) -> Result<(), ChoreographyStoreError> {
            self.saves.set(self.saves.get() + 1);
            if let Some(error) = &self.save_error {
                return Err(error.clone());
            }
            self.entries
                .borrow_mut()
                .insert(source.clone(), choreography.clone());
            Ok(())
        }
    }

    fn source(text: &str) -> VideoSourceId {
        VideoSourceId::from_url(&VideoUrl::parse(text).unwrap())
    }

    fn choreography(sampling_fps: f64, x: f32) -> Choreography {
        Choreography::new(
            video_of_secs(1),
            rate(sampling_fps),
            vec![PoseSample::found(Timestamp::ZERO, pose_at(x, 0.8))],
        )
        .unwrap()
    }

    /// Runs the use case with an extraction that counts its calls and returns `result`.
    fn obtain(
        store: &FakeStore,
        source: &VideoSourceId,
        sampling_fps: f64,
        result: Result<Choreography, &'static str>,
        extractions: &Cell<usize>,
    ) -> Result<ObtainedChoreography, &'static str> {
        obtain_choreography(store, source, rate(sampling_fps), |sampling_rate| {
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
        let obtained =
            obtain(&store, &id, 10.0, Ok(choreography(10.0, 0.5)), &extractions).unwrap();
        assert!(!obtained.from_store());
        assert_eq!(obtained.store_problems(), &[]);
        assert_eq!(obtained.choreography(), &choreography(10.0, 0.5));
        assert_eq!(extractions.get(), 1);
        assert_eq!(
            store.entries.borrow().get(&id),
            Some(&choreography(10.0, 0.5))
        );
    }

    #[test]
    fn returns_the_stored_choreography_without_extracting_on_a_hit() {
        let store = FakeStore::default();
        let id = source("https://youtu.be/cK-nxKOJUY8");
        store.save(&id, &choreography(10.0, 0.3)).unwrap();
        let extractions = Cell::new(0);
        let obtained =
            obtain(&store, &id, 10.0, Ok(choreography(10.0, 0.9)), &extractions).unwrap();
        assert!(obtained.from_store());
        assert_eq!(obtained.store_problems(), &[]);
        assert_eq!(obtained.into_choreography(), choreography(10.0, 0.3));
        assert_eq!(extractions.get(), 0);
        assert_eq!(store.saves.get(), 1, "a hit is not saved again");
    }

    #[test]
    fn hits_for_another_address_of_the_same_video() {
        let store = FakeStore::default();
        store
            .save(
                &source("https://www.youtube.com/watch?v=cK-nxKOJUY8"),
                &choreography(10.0, 0.3),
            )
            .unwrap();
        let extractions = Cell::new(0);
        let obtained = obtain(
            &store,
            &source("https://youtu.be/cK-nxKOJUY8?t=5"),
            10.0,
            Ok(choreography(10.0, 0.9)),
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
        store.save(&id, &choreography(5.0, 0.3)).unwrap();
        let extractions = Cell::new(0);
        let obtained =
            obtain(&store, &id, 10.0, Ok(choreography(10.0, 0.9)), &extractions).unwrap();
        assert!(!obtained.from_store());
        assert_eq!(extractions.get(), 1);
        assert_eq!(
            store.entries.borrow().get(&id),
            Some(&choreography(10.0, 0.9))
        );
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
            let obtained =
                obtain(&store, &id, 10.0, Ok(choreography(10.0, 0.9)), &extractions).unwrap();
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
        let obtained =
            obtain(&store, &id, 10.0, Ok(choreography(10.0, 0.9)), &extractions).unwrap();
        assert_eq!(obtained.choreography(), &choreography(10.0, 0.9));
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
            Ok(choreography(10.0, 0.9)),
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
            .save(
                &source("https://youtu.be/aEOgKkd-4mM"),
                &choreography(10.0, 0.3),
            )
            .unwrap();
        let extractions = Cell::new(0);
        let obtained = obtain(
            &store,
            &source("https://youtu.be/cK-nxKOJUY8"),
            10.0,
            Ok(choreography(10.0, 0.9)),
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
