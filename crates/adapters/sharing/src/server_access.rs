//! The server access of this computer: the colleagues' server, the access key, the key's label
//! and the sharing switch, kept in `colleagues-server.json` in the app's local data folder.

use core::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::access_key::AccessKey;
use crate::invitation::{ServerAddress, ServerInvitation};

/// The name of the access file in the app's local data folder.
pub const ACCESS_FILE: &str = "colleagues-server.json";

/// The format of the access file this adapter writes, and the only one it reads.
const ACCESS_FORMAT: u32 = 1;

/// The longest label of an access key, in characters.
pub const MAX_LABEL_CHARS: usize = 80;

/// Why a text is not the label of an access key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidLabel;

impl fmt::Display for InvalidLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a key label is one line of 1 to {MAX_LABEL_CHARS} characters"
        )
    }
}

impl std::error::Error for InvalidLabel {}

/// The **label** of an access key, which the product owner chooses: initials with the school,
/// such as "MG – Liceo X". One line, trimmed, 1 to [`MAX_LABEL_CHARS`] characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyLabel(String);

impl KeyLabel {
    /// The label `text`, trimmed.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidLabel`] for an empty text, a control character or more than
    /// [`MAX_LABEL_CHARS`] characters.
    pub fn new(text: &str) -> Result<Self, InvalidLabel> {
        let text = text.trim();
        if text.is_empty()
            || text.chars().count() > MAX_LABEL_CHARS
            || text.chars().any(char::is_control)
        {
            return Err(InvalidLabel);
        }
        Ok(Self(text.to_owned()))
    }

    /// The label.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The **server access** of this computer: which colleagues' server, with which access key, the
/// label the server gave the key, and whether analysis sharing is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAccess {
    invitation: ServerInvitation,
    label: KeyLabel,
    sharing: bool,
}

impl ServerAccess {
    /// The access the invitation gives, under the key's `label`, with sharing on (the default).
    #[must_use]
    pub const fn new(invitation: ServerInvitation, label: KeyLabel) -> Self {
        Self {
            invitation,
            label,
            sharing: true,
        }
    }

    /// The same access with sharing on or off.
    #[must_use]
    pub fn with_sharing(self, sharing: bool) -> Self {
        Self { sharing, ..self }
    }

    /// The server.
    #[must_use]
    pub const fn server(&self) -> &ServerAddress {
        self.invitation.server()
    }

    /// The access key. A secret: never log it, never give it to the UI.
    #[must_use]
    pub const fn key(&self) -> &AccessKey {
        self.invitation.key()
    }

    /// The label of the key.
    #[must_use]
    pub const fn label(&self) -> &KeyLabel {
        &self.label
    }

    /// Whether every analysis extracted on this computer is offered to the server.
    #[must_use]
    pub const fn sharing(&self) -> bool {
        self.sharing
    }
}

/// The access file, as written.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AccessFile {
    format: u32,
    server: String,
    key: String,
    label: String,
    sharing: bool,
}

/// Why the access file cannot be read.
#[derive(Debug)]
pub enum AccessFileError {
    /// The file cannot be read.
    Unreadable(io::Error),
    /// The file is not an access file this app wrote. Holds why, without its content.
    Damaged(&'static str),
}

impl fmt::Display for AccessFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(error) => {
                write!(f, "the colleagues' server file cannot be read: {error}")
            }
            Self::Damaged(why) => write!(f, "the colleagues' server file is damaged: {why}"),
        }
    }
}

impl std::error::Error for AccessFileError {}

/// The access file: `colleagues-server.json`, written through a temporary file and a rename, in
/// a folder only the Windows user can read (the app's local data folder's default rights).
#[derive(Debug, Clone)]
pub struct AccessStore {
    path: PathBuf,
}

impl AccessStore {
    /// The access file in `folder`.
    #[must_use]
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            path: folder.join(ACCESS_FILE),
        }
    }

    /// Where the file is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The access kept, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`AccessFileError::Unreadable`] when the file exists but cannot be read, and
    /// [`AccessFileError::Damaged`] when it is no access file of this app.
    pub fn load(&self) -> Result<Option<ServerAccess>, AccessFileError> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(AccessFileError::Unreadable(error)),
        };
        // Serde's errors may quote the content, which holds the key: they are not passed on.
        let file: AccessFile = serde_json::from_slice(&bytes)
            .map_err(|_| AccessFileError::Damaged("not the expected JSON"))?;
        if file.format != ACCESS_FORMAT {
            return Err(AccessFileError::Damaged("another format"));
        }
        let server = ServerAddress::parse(&file.server)
            .map_err(|_| AccessFileError::Damaged("the server"))?;
        let key = AccessKey::parse(&file.key).map_err(|_| AccessFileError::Damaged("the key"))?;
        let label =
            KeyLabel::new(&file.label).map_err(|_| AccessFileError::Damaged("the label"))?;
        Ok(Some(
            ServerAccess::new(ServerInvitation::new(server, key), label).with_sharing(file.sharing),
        ))
    }

    /// Keeps `access`, replacing the file at once: a temporary file next to it, synced, then
    /// renamed over it.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error; the file kept before is unchanged then.
    pub fn save(&self, access: &ServerAccess) -> io::Result<()> {
        let file = AccessFile {
            format: ACCESS_FORMAT,
            server: access.server().base_url(),
            key: access.key().header_value(),
            label: access.label().as_str().to_owned(),
            sharing: access.sharing(),
        };
        let json = serde_json::to_vec_pretty(&file).map_err(io::Error::other)?;
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let temporary = self.path.with_extension("json.tmp");
        let written = (|| {
            let mut out = fs::File::create(&temporary)?;
            out.write_all(&json)?;
            out.sync_all()
        })();
        if let Err(error) = written.and_then(|()| fs::rename(&temporary, &self.path)) {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        Ok(())
    }

    /// Deletes the file, if any.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the file exists and cannot be deleted.
    pub fn delete(&self) -> io::Result<()> {
        match fs::remove_file(&self.path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::TestFolder;

    fn invitation() -> ServerInvitation {
        let key = AccessKey::from_values(core::array::from_fn(|index| {
            u8::try_from(index * 3 % 32).unwrap()
        }))
        .unwrap();
        ServerInvitation::new(
            ServerAddress::parse("https://ballaconme.example.org").unwrap(),
            key,
        )
    }

    fn access() -> ServerAccess {
        ServerAccess::new(invitation(), KeyLabel::new("MG – Liceo X").unwrap())
    }

    #[test]
    fn keeps_the_access_and_reads_it_back() {
        let folder = TestFolder::new();
        let store = AccessStore::in_folder(&folder.path().join("data"));
        assert!(store.load().unwrap().is_none());
        store.save(&access()).unwrap();
        assert_eq!(store.load().unwrap(), Some(access()));
        store.save(&access().with_sharing(false)).unwrap();
        assert!(!store.load().unwrap().unwrap().sharing());
        assert!(!store.path().with_extension("json.tmp").exists());
    }

    #[test]
    fn shares_by_default() {
        assert!(access().sharing());
        assert_eq!(access().label().as_str(), "MG – Liceo X");
        assert_eq!(access().server().host(), "ballaconme.example.org");
    }

    #[test]
    fn writes_the_key_in_groups_and_nothing_else_of_it() {
        let folder = TestFolder::new();
        let store = AccessStore::in_folder(folder.path());
        store.save(&access()).unwrap();
        let text = fs::read_to_string(store.path()).unwrap();
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json["format"], 1);
        assert_eq!(json["server"], "https://ballaconme.example.org");
        assert_eq!(json["key"], access().key().header_value());
        assert_eq!(json["sharing"], true);
        assert_eq!(store.path().file_name().unwrap(), ACCESS_FILE);
    }

    #[test]
    fn deletes_the_file_and_deleting_nothing_succeeds() {
        let folder = TestFolder::new();
        let store = AccessStore::in_folder(folder.path());
        store.delete().unwrap();
        store.save(&access()).unwrap();
        store.delete().unwrap();
        assert!(store.load().unwrap().is_none());
    }

    #[test]
    fn tells_a_damaged_file_without_quoting_it() {
        let folder = TestFolder::new();
        let store = AccessStore::in_folder(folder.path());
        let key = access().key().header_value();
        for content in [
            "not json".to_owned(),
            format!(
                r#"{{"format":2,"server":"https://a.org","key":"{key}","label":"A","sharing":true}}"#
            ),
            format!(
                r#"{{"format":1,"server":"ftp://a.org","key":"{key}","label":"A","sharing":true}}"#
            ),
            r#"{"format":1,"server":"https://a.org","key":"BCM-NOPE","label":"A","sharing":true}"#
                .to_owned(),
            format!(
                r#"{{"format":1,"server":"https://a.org","key":"{key}","label":" ","sharing":true}}"#
            ),
            format!(
                r#"{{"format":1,"server":"https://a.org","key":"{key}","label":"A","sharing":true,"x":1}}"#
            ),
        ] {
            fs::write(store.path(), &content).unwrap();
            let error = store.load().unwrap_err();
            assert!(matches!(error, AccessFileError::Damaged(_)), "{content}");
            assert!(!error.to_string().contains(&key[4..9]), "{error}");
        }
    }

    #[test]
    fn tells_a_file_that_cannot_be_read() {
        let folder = TestFolder::new();
        // A folder where the file should be cannot be read as one.
        fs::create_dir_all(folder.path().join(ACCESS_FILE)).unwrap();
        let store = AccessStore::in_folder(folder.path());
        assert!(matches!(store.load(), Err(AccessFileError::Unreadable(_))));
        assert!(store.save(&access()).is_err());
        assert!(store.delete().is_err());
    }

    #[test]
    fn reads_a_label_of_one_line_and_at_most_eighty_characters() {
        assert_eq!(KeyLabel::new("  Anna  ").unwrap().as_str(), "Anna");
        assert!(KeyLabel::new(&"é".repeat(MAX_LABEL_CHARS)).is_ok());
        assert_eq!(
            KeyLabel::new(&"a".repeat(MAX_LABEL_CHARS + 1)),
            Err(InvalidLabel)
        );
        assert_eq!(KeyLabel::new(""), Err(InvalidLabel));
        assert_eq!(KeyLabel::new("Anna\nBea"), Err(InvalidLabel));
        assert_eq!(
            InvalidLabel.to_string(),
            "a key label is one line of 1 to 80 characters"
        );
    }

    #[test]
    fn never_shows_the_key_in_debug_output() {
        let debug = format!("{:?}", access());
        assert!(
            !debug.contains(&access().key().header_value()[4..9]),
            "{debug}"
        );
    }
}
