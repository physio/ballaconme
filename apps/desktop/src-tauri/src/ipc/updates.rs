//! What the app tells the UI about its own updates (ADR 0031): whether a newer version is
//! published, and how far its installation has got.

use serde::{Deserialize, Serialize};

/// The most characters of release notes sent to the UI, which shows a short summary of them.
pub const MAX_NOTES_CHARS: usize = 2000;

/// `check_for_update`: whether a newer version of the app is published.
///
/// On the wire: `{ "type": "available", "currentVersion": "0.1.0-alpha.1", "version":
/// "0.1.0-alpha.2", "notes": "Il gioco ora …" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum UpdateCheck {
    /// The installed version is the newest published one (or newer).
    UpToDate {
        /// The installed version.
        current_version: String,
    },
    /// A newer version is published: `install_update` installs it.
    Available {
        /// The installed version.
        current_version: String,
        /// The published version.
        version: String,
        /// Its release notes, trimmed and at most [`MAX_NOTES_CHARS`] characters long, or
        /// `None` when it has none.
        notes: Option<String>,
    },
}

impl UpdateCheck {
    /// A newer `version` than `current_version`, with its release `notes` as published.
    #[must_use]
    pub fn available(current_version: &str, version: &str, notes: Option<&str>) -> Self {
        Self::Available {
            current_version: current_version.to_owned(),
            version: version.to_owned(),
            notes: notes.and_then(bounded_notes),
        }
    }
}

/// The release notes as the UI gets them: trimmed, `None` when empty, and cut after
/// [`MAX_NOTES_CHARS`] characters.
fn bounded_notes(notes: &str) -> Option<String> {
    let notes = notes.trim();
    if notes.is_empty() {
        return None;
    }
    Some(notes.chars().take(MAX_NOTES_CHARS).collect())
}

/// `install_update`: how far the installation of the update has got.
///
/// On the wire: `{ "type": "downloading", "downloadedBytes": 1048576, "totalBytes": 134217728 }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum UpdateProgress {
    /// The installer of the new version is downloading.
    Downloading {
        /// The bytes received so far.
        downloaded_bytes: u64,
        /// The size of the installer, when the server tells it.
        total_bytes: Option<u64>,
    },
    /// The installer is downloaded and its signature verified: it runs now, and the app closes
    /// and starts again in the new version.
    Installing,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn writes_an_available_update_with_its_versions_and_notes() {
        let check = UpdateCheck::available("0.1.0-alpha.1", "0.1.0-alpha.2", Some("  Novità  \n"));
        assert_eq!(
            serde_json::to_value(&check).unwrap(),
            json!({
                "type": "available",
                "currentVersion": "0.1.0-alpha.1",
                "version": "0.1.0-alpha.2",
                "notes": "Novità",
            })
        );
    }

    #[test]
    fn sends_no_notes_when_there_are_none_or_they_are_blank() {
        for notes in [None, Some(""), Some(" \n\t ")] {
            let check = UpdateCheck::available("0.1.0", "0.2.0", notes);
            assert!(matches!(check, UpdateCheck::Available { notes: None, .. }));
        }
    }

    #[test]
    fn cuts_long_notes_on_a_character_boundary() {
        let long = "è".repeat(MAX_NOTES_CHARS + 10);
        let UpdateCheck::Available {
            notes: Some(notes), ..
        } = UpdateCheck::available("0.1.0", "0.2.0", Some(&long))
        else {
            panic!("expected notes");
        };
        assert_eq!(notes.chars().count(), MAX_NOTES_CHARS);
        assert!(notes.chars().all(|c| c == 'è'));
    }

    #[test]
    fn writes_the_progress_tagged_by_type() {
        let downloading = UpdateProgress::Downloading {
            downloaded_bytes: 10,
            total_bytes: None,
        };
        assert_eq!(
            serde_json::to_value(&downloading).unwrap(),
            json!({ "type": "downloading", "downloadedBytes": 10, "totalBytes": null })
        );
        assert_eq!(
            serde_json::to_value(UpdateProgress::Installing).unwrap(),
            json!({ "type": "installing" })
        );
    }

    #[test]
    fn rejects_an_unknown_field() {
        let wrong = json!({ "type": "upToDate", "currentVersion": "0.1.0", "extra": 1 });
        assert!(serde_json::from_value::<UpdateCheck>(wrong).is_err());
    }
}
