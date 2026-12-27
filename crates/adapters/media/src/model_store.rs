//! The model store: where the pose models live on disk, and how they get there.
//!
//! The models are never committed. The Windows installer ships them, already verified, in a
//! read-only folder of the installation: the store takes a model from there first. Without a
//! shipped copy (a development build, or a damaged installation), the store downloads the
//! published archive of the model from the MMPose ONNX SDK on first use, checks its size and
//! SHA-256 checksum, and extracts the model file next to it. Later runs find the model file
//! and work offline.
//!
//! Layout, in both folders: `<folder>/<model name>/end2end.onnx`, for example
//! `<root>/rtmpose-s/end2end.onnx`.

use core::fmt;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use body::PoseEstimatorError;

/// The name of the model file inside each model folder and archive.
const MODEL_FILE: &str = "end2end.onnx";

/// A model as published in the MMPose ONNX SDK: a zip archive holding an `end2end.onnx` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelArchive {
    name: &'static str,
    url: &'static str,
    sha256: [u8; 32],
    archive_size: u64,
    model_size: u64,
}

impl ModelArchive {
    /// RTMPose-s, the pose model (SimCC head, 17 COCO keypoints, 192×256 input).
    pub const RTMPOSE_S: Self = Self::new(
        "rtmpose-s",
        "https://download.openmmlab.com/mmpose/v1/projects/rtmposev1/onnx_sdk/rtmpose-s_simcc-body7_pt-body7_420e-256x192-acd4a1ef_20230504.zip",
        hex_sha256("7673922e531014906ca4f0f239b7e233b740146a10b632deaa2a28d45470d802"),
        20_496_303,
        21_890_172,
    );

    /// YOLOX-nano, the fast person detector (416×416 input).
    pub const YOLOX_NANO: Self = Self::new(
        "yolox-nano",
        "https://download.openmmlab.com/mmpose/v1/projects/rtmposev1/onnx_sdk/yolox_nano_8xb8-300e_humanart-40f6f0d0.zip",
        hex_sha256("cd4fbef13d5325fb550e06ac70c8dc06b082f206ea24abc5bc4b1e60652a2596"),
        3_481_706,
        3_722_395,
    );

    /// YOLOX-tiny, the stronger person detector (416×416 input).
    pub const YOLOX_TINY: Self = Self::new(
        "yolox-tiny",
        "https://download.openmmlab.com/mmpose/v1/projects/rtmposev1/onnx_sdk/yolox_tiny_8xb8-300e_humanart-6f3252f9.zip",
        hex_sha256("36e09ca555916253fa1b5d51bec01e48e98e1f0af966c51ce3e844d8c8fc4cfc"),
        18_887_737,
        20_283_006,
    );

    /// Every model the app uses, in the order the installer lists them.
    pub const ALL: [Self; 3] = [Self::RTMPOSE_S, Self::YOLOX_NANO, Self::YOLOX_TINY];

    /// A model archive: the folder name of the model, where the archive is published, its
    /// SHA-256 checksum and size, and the size of the model file inside it.
    #[must_use]
    pub const fn new(
        name: &'static str,
        url: &'static str,
        sha256: [u8; 32],
        archive_size: u64,
        model_size: u64,
    ) -> Self {
        Self {
            name,
            url,
            sha256,
            archive_size,
            model_size,
        }
    }

    /// The name of the model, also the name of its folder in the store.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Where the archive is published.
    #[must_use]
    pub const fn url(&self) -> &'static str {
        self.url
    }

    /// The SHA-256 checksum of the archive.
    #[must_use]
    pub const fn sha256(&self) -> [u8; 32] {
        self.sha256
    }

    /// The size of the archive, in bytes.
    #[must_use]
    pub const fn archive_size(&self) -> u64 {
        self.archive_size
    }

    /// The size of the model file inside the archive, in bytes.
    #[must_use]
    pub const fn model_size(&self) -> u64 {
        self.model_size
    }
}

/// Decodes a SHA-256 checksum written as 64 hexadecimal digits, at compile time.
///
/// # Panics
///
/// Panics (a compile error in a constant) when the text is not 64 hexadecimal digits.
#[must_use]
pub const fn hex_sha256(hex: &str) -> [u8; 32] {
    const fn digit(byte: u8) -> u8 {
        match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => panic!("a SHA-256 checksum has only hexadecimal digits"),
        }
    }
    let bytes = hex.as_bytes();
    assert!(bytes.len() == 64, "a SHA-256 checksum has 64 digits");
    let mut out = [0; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = digit(bytes[2 * i]) << 4 | digit(bytes[2 * i + 1]);
        i += 1;
    }
    out
}

/// Port of the model store: fetches a file over HTTP(S).
pub trait HttpClient {
    /// Writes the body of the response to a GET of `url` into `sink`, and returns the number
    /// of bytes written.
    ///
    /// # Errors
    ///
    /// Returns an error when the request fails, the server answers with an error status, or
    /// writing into `sink` fails.
    fn download(&self, url: &str, sink: &mut dyn Write) -> io::Result<u64>;
}

/// The real HTTP client, with the TLS implementation of the operating system.
#[derive(Debug, Clone)]
pub struct UreqHttpClient {
    agent: ureq::Agent,
}

impl Default for UreqHttpClient {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .build(),
            )
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .build();
        Self {
            agent: config.into(),
        }
    }
}

impl HttpClient for UreqHttpClient {
    fn download(&self, url: &str, sink: &mut dyn Write) -> io::Result<u64> {
        let response = self.agent.get(url).call().map_err(io::Error::other)?;
        io::copy(&mut response.into_body().into_reader(), sink)
    }
}

/// Why the model store could not provide a model.
#[derive(Debug)]
pub enum ModelStoreError {
    /// The archive could not be downloaded.
    Download {
        /// The model.
        model: &'static str,
        /// What went wrong.
        source: io::Error,
    },
    /// The downloaded archive is not the published one: its size or checksum differs.
    Corrupt {
        /// The model.
        model: &'static str,
    },
    /// The archive could not be read, or does not hold the expected model file.
    Archive {
        /// The model.
        model: &'static str,
        /// What went wrong.
        detail: String,
    },
    /// A file in the store could not be read or written.
    Io {
        /// The file or folder.
        path: PathBuf,
        /// What went wrong.
        source: io::Error,
    },
}

impl fmt::Display for ModelStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Download { model, source } => {
                write!(f, "could not download the {model} model: {source}")
            }
            Self::Corrupt { model } => write!(
                f,
                "the downloaded {model} model does not match the published one"
            ),
            Self::Archive { model, detail } => {
                write!(f, "could not extract the {model} model: {detail}")
            }
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for ModelStoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Download { source, .. } | Self::Io { source, .. } => Some(source),
            Self::Corrupt { .. } | Self::Archive { .. } => None,
        }
    }
}

impl From<ModelStoreError> for PoseEstimatorError {
    fn from(error: ModelStoreError) -> Self {
        Self::ModelUnavailable(error.to_string())
    }
}

/// The folder that holds the models, downloading each one the first time it is needed, unless
/// the installation ships it.
#[derive(Debug, Clone)]
pub struct ModelStore<H = UreqHttpClient> {
    root: PathBuf,
    shipped: Option<PathBuf>,
    http: H,
}

impl ModelStore {
    /// A store in `root` that downloads with the real HTTP client.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self::with_http_client(root, UreqHttpClient::default())
    }
}

impl<H: HttpClient> ModelStore<H> {
    /// A store in `root` that downloads with `http`.
    #[must_use]
    pub fn with_http_client(root: impl Into<PathBuf>, http: H) -> Self {
        Self {
            root: root.into(),
            shipped: None,
            http,
        }
    }

    /// The same store, taking a model from `folder` first, where the installer put the models
    /// it ships, with the layout of the store. The folder is only read.
    #[must_use]
    pub fn with_shipped_models(mut self, folder: impl Into<PathBuf>) -> Self {
        self.shipped = Some(folder.into());
        self
    }

    /// The folder that holds the models.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where the model file of `model` is, or will be once downloaded.
    #[must_use]
    pub fn model_file(&self, model: ModelArchive) -> PathBuf {
        self.root.join(model.name).join(MODEL_FILE)
    }

    /// The model file of `model`: the copy shipped with the installation when it has the
    /// expected size, otherwise the one in the store, downloaded and extracted first when it is
    /// missing.
    ///
    /// A model file of the wrong size in the store, left over by an interrupted run, is
    /// replaced. A shipped copy of the wrong size is ignored, never changed.
    ///
    /// # Errors
    ///
    /// Returns a [`ModelStoreError`] when the model must be downloaded and the download, the
    /// checksum or the extraction fails, or when the store cannot be written. Nothing partial
    /// is left behind as a model file.
    pub fn ensure(&self, model: ModelArchive) -> Result<PathBuf, ModelStoreError> {
        let complete = |file: &Path| {
            fs::metadata(file).is_ok_and(|meta| meta.is_file() && meta.len() == model.model_size)
        };
        if let Some(shipped) = &self.shipped {
            let file = shipped.join(model.name).join(MODEL_FILE);
            if complete(&file) {
                return Ok(file);
            }
        }
        let file = self.model_file(model);
        if complete(&file) {
            return Ok(file);
        }
        let folder = self.root.join(model.name);
        fs::create_dir_all(&folder).map_err(|source| io_error(&folder, source))?;
        let archive = folder.join(format!("{}.zip.part", model.name));
        let result = self
            .download(model, &archive)
            .and_then(|()| extract(model, &archive, &file));
        // Best effort: the archive is not needed once the model file is out, or on failure.
        let _ = fs::remove_file(&archive);
        result.map(|()| file)
    }

    fn download(&self, model: ModelArchive, archive: &Path) -> Result<(), ModelStoreError> {
        let created = File::create(archive).map_err(|source| io_error(archive, source))?;
        let mut sink = VerifyingWriter::new(BufWriter::new(created), model.archive_size);
        let result = self
            .http
            .download(model.url, &mut sink)
            .and_then(|_| sink.inner.flush());
        if sink.written > model.archive_size {
            return Err(ModelStoreError::Corrupt { model: model.name });
        }
        result.map_err(|source| ModelStoreError::Download {
            model: model.name,
            source,
        })?;
        if sink.written != model.archive_size || sink.hash.finalize() != model.sha256 {
            return Err(ModelStoreError::Corrupt { model: model.name });
        }
        Ok(())
    }
}

/// Extracts the model file of `model` from the verified `archive` into `file`.
fn extract(model: ModelArchive, archive: &Path, file: &Path) -> Result<(), ModelStoreError> {
    let archive_error = |detail: String| ModelStoreError::Archive {
        model: model.name,
        detail,
    };
    let opened = File::open(archive).map_err(|source| io_error(archive, source))?;
    let mut zip = zip::ZipArchive::new(opened).map_err(|error| archive_error(error.to_string()))?;
    let index = (0..zip.len())
        .find(|&i| {
            zip.name_for_index(i)
                .and_then(Result::ok)
                .is_some_and(|name| name == MODEL_FILE || name.ends_with(&format!("/{MODEL_FILE}")))
        })
        .ok_or_else(|| archive_error(format!("the archive holds no {MODEL_FILE}")))?;
    let entry = zip
        .by_index(index)
        .map_err(|error| archive_error(error.to_string()))?;
    let partial = file.with_extension("onnx.part");
    let written = File::create(&partial)
        .and_then(|out| {
            let mut out = BufWriter::new(out);
            let written = io::copy(&mut entry.take(model.model_size + 1), &mut out)?;
            out.flush()?;
            Ok(written)
        })
        .map_err(|error| {
            let _ = fs::remove_file(&partial);
            archive_error(error.to_string())
        })?;
    if written != model.model_size {
        let _ = fs::remove_file(&partial);
        return Err(archive_error(format!(
            "{MODEL_FILE} has {written} bytes, expected {}",
            model.model_size
        )));
    }
    fs::rename(&partial, file).map_err(|source| {
        let _ = fs::remove_file(&partial);
        io_error(file, source)
    })
}

fn io_error(path: &Path, source: io::Error) -> ModelStoreError {
    ModelStoreError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Writes through to a file while counting and hashing the bytes, and refuses to write more
/// than the expected size, so that a wrong download cannot fill the disk.
struct VerifyingWriter<W> {
    inner: W,
    hash: hmac_sha256::Hash,
    written: u64,
    limit: u64,
}

impl<W: Write> VerifyingWriter<W> {
    fn new(inner: W, limit: u64) -> Self {
        Self {
            inner,
            hash: hmac_sha256::Hash::new(),
            written: 0,
            limit,
        }
    }
}

impl<W: Write> Write for VerifyingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let len = u64::try_from(buf.len()).unwrap_or(u64::MAX);
        if self.written.saturating_add(len) > self.limit {
            self.written = self.written.saturating_add(len);
            return Err(io::Error::other("the download is larger than expected"));
        }
        let count = self.inner.write(buf)?;
        self.hash.update(&buf[..count]);
        self.written += u64::try_from(count).unwrap_or(u64::MAX);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicU64, Ordering};

    use zip::write::SimpleFileOptions;

    use super::*;

    /// A fresh temporary folder, deleted with everything in it when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "ballaconme-test-models-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// An HTTP client that serves a fixed body, or fails, and counts its downloads.
    struct FakeHttp {
        body: Result<Vec<u8>, io::ErrorKind>,
        downloads: Cell<usize>,
    }

    impl FakeHttp {
        fn serving(body: Vec<u8>) -> Self {
            Self {
                body: Ok(body),
                downloads: Cell::new(0),
            }
        }

        fn failing(kind: io::ErrorKind) -> Self {
            Self {
                body: Err(kind),
                downloads: Cell::new(0),
            }
        }
    }

    impl HttpClient for FakeHttp {
        fn download(&self, _url: &str, sink: &mut dyn Write) -> io::Result<u64> {
            self.downloads.set(self.downloads.get() + 1);
            let body = self.body.as_ref().map_err(|&kind| io::Error::from(kind))?;
            // Write in small pieces, like a network stream.
            for piece in body.chunks(7) {
                sink.write_all(piece)?;
            }
            Ok(body.len() as u64)
        }
    }

    const MODEL_BYTES: &[u8] = b"not really an onnx model";

    /// A zip archive with the given entries.
    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        for (name, content) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    /// The archive as published: the model file in nested folders, plus other files.
    fn published_archive() -> Vec<u8> {
        zip_of(&[
            ("20230928/yolox_onnx/test/deploy.json", b"{}"),
            ("20230928/yolox_onnx/test/end2end.onnx", MODEL_BYTES),
        ])
    }

    /// The description of `archive`, as if it had been published.
    fn model_for(archive: &[u8]) -> ModelArchive {
        ModelArchive::new(
            "test-model",
            "https://example.org/test-model.zip",
            hmac_sha256::Hash::hash(archive),
            archive.len() as u64,
            MODEL_BYTES.len() as u64,
        )
    }

    fn store(dir: &TempDir, http: FakeHttp) -> ModelStore<FakeHttp> {
        ModelStore::with_http_client(&dir.0, http)
    }

    fn folder_entries(dir: &TempDir) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir.0.join("test-model")).map_or_else(
            |_| Vec::new(),
            |entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            },
        );
        names.sort();
        names
    }

    #[test]
    fn downloads_verifies_and_extracts_a_missing_model() {
        let dir = TempDir::new();
        let archive = published_archive();
        let model = model_for(&archive);
        let store = store(&dir, FakeHttp::serving(archive));
        let file = store.ensure(model).unwrap();
        assert_eq!(file, dir.0.join("test-model").join("end2end.onnx"));
        assert_eq!(fs::read(&file).unwrap(), MODEL_BYTES);
        assert_eq!(
            folder_entries(&dir),
            vec!["end2end.onnx"],
            "the archive is removed"
        );
    }

    #[test]
    fn uses_a_model_already_in_the_store_without_downloading() {
        let dir = TempDir::new();
        let archive = published_archive();
        let model = model_for(&archive);
        let store = store(&dir, FakeHttp::serving(archive));
        store.ensure(model).unwrap();
        store.ensure(model).unwrap();
        assert_eq!(store.http.downloads.get(), 1);
    }

    #[test]
    fn replaces_a_model_file_of_the_wrong_size() {
        let dir = TempDir::new();
        let archive = published_archive();
        let model = model_for(&archive);
        let store = store(&dir, FakeHttp::serving(archive));
        fs::create_dir_all(dir.0.join("test-model")).unwrap();
        fs::write(store.model_file(model), b"trunc").unwrap();
        let file = store.ensure(model).unwrap();
        assert_eq!(fs::read(file).unwrap(), MODEL_BYTES);
        assert_eq!(store.http.downloads.get(), 1);
    }

    #[test]
    fn accepts_a_model_file_at_the_root_of_the_archive() {
        let dir = TempDir::new();
        let archive = zip_of(&[("end2end.onnx", MODEL_BYTES)]);
        let model = model_for(&archive);
        let file = store(&dir, FakeHttp::serving(archive))
            .ensure(model)
            .unwrap();
        assert_eq!(fs::read(file).unwrap(), MODEL_BYTES);
    }

    #[test]
    fn rejects_an_archive_with_the_wrong_checksum() {
        let dir = TempDir::new();
        let archive = published_archive();
        let mut tampered = archive.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        let model = model_for(&archive);
        let error = store(&dir, FakeHttp::serving(tampered))
            .ensure(model)
            .unwrap_err();
        assert!(matches!(
            error,
            ModelStoreError::Corrupt {
                model: "test-model"
            }
        ));
        assert_eq!(folder_entries(&dir), Vec::<String>::new());
    }

    #[test]
    fn rejects_an_archive_that_is_too_short() {
        let dir = TempDir::new();
        let archive = published_archive();
        let model = model_for(&archive);
        let short = archive[..archive.len() - 1].to_vec();
        let error = store(&dir, FakeHttp::serving(short))
            .ensure(model)
            .unwrap_err();
        assert!(matches!(error, ModelStoreError::Corrupt { .. }));
    }

    #[test]
    fn stops_a_download_larger_than_the_archive() {
        let dir = TempDir::new();
        let archive = published_archive();
        let model = model_for(&archive);
        let mut long = archive.clone();
        long.extend_from_slice(&[0; 100]);
        let error = store(&dir, FakeHttp::serving(long))
            .ensure(model)
            .unwrap_err();
        assert!(matches!(error, ModelStoreError::Corrupt { .. }));
        assert_eq!(folder_entries(&dir), Vec::<String>::new());
    }

    #[test]
    fn reports_a_failed_download() {
        let dir = TempDir::new();
        let model = model_for(&published_archive());
        let error = store(&dir, FakeHttp::failing(io::ErrorKind::ConnectionRefused))
            .ensure(model)
            .unwrap_err();
        match error {
            ModelStoreError::Download { model, source } => {
                assert_eq!(model, "test-model");
                assert_eq!(source.kind(), io::ErrorKind::ConnectionRefused);
            }
            other => panic!("unexpected error {other:?}"),
        }
        assert_eq!(folder_entries(&dir), Vec::<String>::new());
    }

    #[test]
    fn reports_an_archive_without_the_model_file() {
        let dir = TempDir::new();
        let archive = zip_of(&[("deploy.json", b"{}"), ("not-end2end.onnx", MODEL_BYTES)]);
        let model = model_for(&archive);
        let error = store(&dir, FakeHttp::serving(archive))
            .ensure(model)
            .unwrap_err();
        assert!(matches!(error, ModelStoreError::Archive { .. }));
        assert_eq!(folder_entries(&dir), Vec::<String>::new());
    }

    #[test]
    fn reports_a_model_file_of_the_wrong_size_in_the_archive() {
        let dir = TempDir::new();
        let archive = zip_of(&[("end2end.onnx", b"short")]);
        let model = model_for(&archive);
        let error = store(&dir, FakeHttp::serving(archive))
            .ensure(model)
            .unwrap_err();
        assert!(matches!(error, ModelStoreError::Archive { .. }));
        assert_eq!(folder_entries(&dir), Vec::<String>::new());
    }

    #[test]
    fn reports_an_archive_that_is_not_a_zip() {
        let dir = TempDir::new();
        let archive = b"<html>not found</html>".to_vec();
        let model = model_for(&archive);
        let error = store(&dir, FakeHttp::serving(archive))
            .ensure(model)
            .unwrap_err();
        assert!(matches!(error, ModelStoreError::Archive { .. }));
    }

    #[test]
    fn reports_a_store_that_cannot_be_created() {
        let dir = TempDir::new();
        fs::create_dir_all(&dir.0).unwrap();
        let blocker = dir.0.join("blocker");
        fs::write(&blocker, b"a file, not a folder").unwrap();
        let archive = published_archive();
        let model = model_for(&archive);
        let error = ModelStore::with_http_client(&blocker, FakeHttp::serving(archive))
            .ensure(model)
            .unwrap_err();
        assert!(matches!(error, ModelStoreError::Io { .. }));
    }

    #[test]
    fn makes_every_failure_a_model_unavailable_error() {
        let error = PoseEstimatorError::from(ModelStoreError::Corrupt {
            model: "yolox-nano",
        });
        assert_eq!(
            error,
            PoseEstimatorError::ModelUnavailable(
                "the downloaded yolox-nano model does not match the published one".into()
            )
        );
    }

    #[test]
    fn explains_each_failure_and_its_source() {
        use std::error::Error as _;
        let download = ModelStoreError::Download {
            model: "rtmpose-s",
            source: io::Error::other("timed out"),
        };
        assert_eq!(
            download.to_string(),
            "could not download the rtmpose-s model: timed out"
        );
        assert!(download.source().is_some());
        let archive = ModelStoreError::Archive {
            model: "rtmpose-s",
            detail: "bad zip".into(),
        };
        assert_eq!(
            archive.to_string(),
            "could not extract the rtmpose-s model: bad zip"
        );
        assert!(archive.source().is_none());
        let io = ModelStoreError::Io {
            path: PathBuf::from("models"),
            source: io::Error::other("denied"),
        };
        assert_eq!(io.to_string(), "models: denied");
    }

    /// Writes `bytes` as the model file of the test model under `folder`.
    fn put_model(folder: &Path, bytes: &[u8]) -> PathBuf {
        let file = folder.join("test-model").join("end2end.onnx");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, bytes).unwrap();
        file
    }

    #[test]
    fn takes_a_shipped_model_without_downloading_or_writing_the_store() {
        let dir = TempDir::new();
        let archive = published_archive();
        let model = model_for(&archive);
        let shipped = put_model(&dir.0.join("install").join("models"), MODEL_BYTES);
        let store = ModelStore::with_http_client(dir.0.join("store"), FakeHttp::serving(archive))
            .with_shipped_models(dir.0.join("install").join("models"));
        assert_eq!(store.ensure(model).unwrap(), shipped);
        assert_eq!(store.http.downloads.get(), 0);
        assert!(
            !dir.0.join("store").exists(),
            "the store is not even created"
        );
    }

    #[test]
    fn prefers_the_shipped_model_to_the_one_in_the_store() {
        let dir = TempDir::new();
        let archive = published_archive();
        let model = model_for(&archive);
        put_model(&dir.0.join("store"), MODEL_BYTES);
        let shipped = put_model(&dir.0.join("shipped"), MODEL_BYTES);
        let store = ModelStore::with_http_client(dir.0.join("store"), FakeHttp::serving(archive))
            .with_shipped_models(dir.0.join("shipped"));
        assert_eq!(store.ensure(model).unwrap(), shipped);
    }

    #[test]
    fn ignores_a_shipped_model_of_the_wrong_size_and_leaves_it_alone() {
        let dir = TempDir::new();
        let archive = published_archive();
        let model = model_for(&archive);
        let shipped = put_model(&dir.0.join("shipped"), b"damaged");
        let store = ModelStore::with_http_client(dir.0.join("store"), FakeHttp::serving(archive))
            .with_shipped_models(dir.0.join("shipped"));
        let file = store.ensure(model).unwrap();
        assert_eq!(
            file,
            dir.0.join("store").join("test-model").join("end2end.onnx")
        );
        assert_eq!(fs::read(file).unwrap(), MODEL_BYTES);
        assert_eq!(fs::read(shipped).unwrap(), b"damaged");
        assert_eq!(store.http.downloads.get(), 1);
    }

    #[test]
    fn falls_back_to_the_store_when_the_shipped_folder_is_missing() {
        let dir = TempDir::new();
        let archive = published_archive();
        let model = model_for(&archive);
        let in_store = put_model(&dir.0.join("store"), MODEL_BYTES);
        let store = ModelStore::with_http_client(
            dir.0.join("store"),
            FakeHttp::failing(io::ErrorKind::NotConnected),
        )
        .with_shipped_models(dir.0.join("not-installed"));
        assert_eq!(store.ensure(model).unwrap(), in_store);
        assert_eq!(store.http.downloads.get(), 0);
    }

    #[test]
    fn reports_a_failed_download_when_neither_folder_has_the_model_offline() {
        let dir = TempDir::new();
        let model = model_for(&published_archive());
        let store = ModelStore::with_http_client(
            dir.0.join("store"),
            FakeHttp::failing(io::ErrorKind::NotConnected),
        )
        .with_shipped_models(dir.0.join("shipped"));
        assert!(matches!(
            store.ensure(model),
            Err(ModelStoreError::Download { .. })
        ));
    }

    #[test]
    fn describes_each_published_archive() {
        let archive = published_archive();
        let model = model_for(&archive);
        assert_eq!(model.sha256(), hmac_sha256::Hash::hash(&archive));
        assert_eq!(model.archive_size(), archive.len() as u64);
        assert_eq!(model.model_size(), MODEL_BYTES.len() as u64);
        assert_eq!(
            ModelArchive::ALL.map(|model| model.name()),
            ["rtmpose-s", "yolox-nano", "yolox-tiny"]
        );
    }

    #[test]
    fn places_each_model_in_its_own_folder() {
        let store = ModelStore::new("models");
        assert_eq!(store.root(), Path::new("models"));
        assert_eq!(
            store.model_file(ModelArchive::RTMPOSE_S),
            Path::new("models").join("rtmpose-s").join("end2end.onnx")
        );
        assert_ne!(
            store.model_file(ModelArchive::YOLOX_NANO),
            store.model_file(ModelArchive::YOLOX_TINY)
        );
    }

    #[test]
    fn publishes_every_model_from_the_mmpose_onnx_sdk() {
        for model in [
            ModelArchive::RTMPOSE_S,
            ModelArchive::YOLOX_NANO,
            ModelArchive::YOLOX_TINY,
        ] {
            assert!(model.url().starts_with(
                "https://download.openmmlab.com/mmpose/v1/projects/rtmposev1/onnx_sdk/"
            ));
            assert!(
                Path::new(model.url())
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
            );
            assert_ne!(model.name(), "");
        }
    }

    #[test]
    fn decodes_hexadecimal_checksums() {
        let checksum =
            hex_sha256("00ff10AB000000000000000000000000000000000000000000000000000000fe");
        assert_eq!(&checksum[..4], &[0x00, 0xff, 0x10, 0xab]);
        assert_eq!(checksum[31], 0xfe);
    }

    #[test]
    #[should_panic(expected = "64 digits")]
    fn rejects_a_checksum_of_the_wrong_length() {
        let _ = hex_sha256("abcd");
    }

    #[test]
    #[should_panic(expected = "hexadecimal digits")]
    fn rejects_a_checksum_with_other_characters() {
        let _ = hex_sha256("zz00000000000000000000000000000000000000000000000000000000000000");
    }
}
