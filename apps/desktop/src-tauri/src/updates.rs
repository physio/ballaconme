//! The app's own updates (ADR 0031), behind the Tauri updater plugin: checking the manifest the
//! release workflow publishes on GitHub Releases, downloading the installer of a newer version
//! with its signature verified, and running it.
//!
//! Only two kinds of request leave the computer: the manifest (`latest.json`) and, when the
//! teacher says yes, the installer it names. Neither carries anything about the players or the
//! use of the game: the manifest's address is fixed, without the installed version, and the
//! requests send the plugin's own user agent.
//!
//! The installer is per user (ADR 0029), and runs passively (a progress bar, no questions, no
//! administrator rights): the app exits as it starts, and the installer starts the new version
//! when it is done (`/R`). The UI asks only on the home screen, never during a preparation or a
//! round.

use core::cmp::Ordering;
use core::time::Duration;
use std::sync::{Mutex, PoisonError};

use futures_util::future::{AbortHandle, Abortable};
use semver::Version;
use tauri::ipc::Channel;
use tauri::{AppHandle, Runtime, Url};
use tauri_plugin_updater::{Error as UpdaterError, Update, UpdaterExt};

use crate::ipc::ErrorCode;
use crate::ipc::{IpcError, UpdateCheck, UpdateProgress};

/// How long a check for updates may take: past it, the network is as good as missing.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(15);

/// The environment variable that points development builds at another manifest, to try an
/// update end to end with a local server. Release builds ignore it.
pub const ENDPOINT_VARIABLE: &str = "BALLACONME_UPDATE_ENDPOINT";

/// The least progress worth telling the UI about: one in a hundred of the installer, or this
/// many bytes when its size is unknown.
const PROGRESS_STEP_BYTES: u64 = 1 << 20;

/// Whether `published` is a newer version than `installed`, by semantic versioning precedence:
/// a pre-release comes before its release (`0.1.0-alpha.2` < `0.1.0`), pre-releases compare
/// identifier by identifier (`alpha.2` < `alpha.10`), and build metadata does not count.
#[must_use]
pub fn is_newer(published: &Version, installed: &Version) -> bool {
    published.cmp_precedence(installed) == Ordering::Greater
}

/// The manifest address that replaces the configured one, from `value` (the
/// [`ENDPOINT_VARIABLE`] of a development build): `None` when unset, blank or not an address.
#[must_use]
pub fn endpoint_override(value: Option<&str>) -> Option<Url> {
    let value = value?.trim();
    if value.is_empty() {
        return None;
    }
    match Url::parse(value) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => Some(url),
        _ => {
            eprintln!("ignoring {ENDPOINT_VARIABLE}: {value} is no http or https address");
            None
        }
    }
}

/// The manifest address set by [`ENDPOINT_VARIABLE`] in a development build; always `None` in a
/// release build, which only ever asks the configured endpoint.
#[must_use]
pub fn endpoint_from_environment() -> Option<Url> {
    if cfg!(debug_assertions) {
        endpoint_override(std::env::var(ENDPOINT_VARIABLE).ok().as_deref())
    } else {
        None
    }
}

/// Why a check for updates failed: the network, or anything else (no manifest published, a
/// manifest without this platform, a configuration error).
#[must_use]
pub fn check_error(error: &UpdaterError) -> IpcError {
    match error {
        UpdaterError::Reqwest(_) => IpcError::new(
            ErrorCode::Network,
            format!("cannot reach the update manifest: {error}"),
        ),
        _ => IpcError::new(
            ErrorCode::UpdateFailed,
            format!("cannot check for updates: {error}"),
        ),
    }
}

/// Why downloading or installing the update failed: the network, or anything else (the server
/// refused the download, the signature does not match, the installer could not start).
#[must_use]
pub fn install_error(error: &UpdaterError) -> IpcError {
    match error {
        UpdaterError::Reqwest(_) => IpcError::new(
            ErrorCode::Network,
            format!("the update download failed: {error}"),
        ),
        _ => IpcError::new(
            ErrorCode::UpdateFailed,
            format!("the update could not be installed: {error}"),
        ),
    }
}

/// Counts the bytes of the download and decides when the UI hears of them: at the first chunk,
/// then at every step (a hundredth of the installer, or a mebibyte when its size is unknown),
/// so that a download of a hundred megabytes is a hundred messages, not thousands.
#[derive(Debug, Default)]
pub struct DownloadMeter {
    downloaded: u64,
    told: Option<u64>,
}

impl DownloadMeter {
    /// Counts a chunk of `chunk` bytes of an installer of `total` bytes (when known), and
    /// returns the progress to tell, if any.
    pub fn add(&mut self, chunk: usize, total: Option<u64>) -> Option<UpdateProgress> {
        self.downloaded = self
            .downloaded
            .saturating_add(u64::try_from(chunk).unwrap_or(u64::MAX));
        let step = total
            .filter(|&total| total > 0)
            .map_or(PROGRESS_STEP_BYTES, |total| (total / 100).max(1));
        let due = match self.told {
            None => true,
            Some(told) => {
                self.downloaded - told >= step || total.is_some_and(|t| self.downloaded >= t)
            }
        };
        if !due {
            return None;
        }
        self.told = Some(self.downloaded);
        Some(UpdateProgress::Downloading {
            downloaded_bytes: self.downloaded,
            total_bytes: total,
        })
    }
}

/// Runs the downloaded and verified installer `bytes` of `update`. In the app it never returns
/// on success: on Windows the app exits as the installer starts, elsewhere it restarts.
pub type Installer<R> =
    Box<dyn Fn(&AppHandle<R>, &Update, Vec<u8>) -> Result<(), IpcError> + Send + Sync>;

/// The real installer: the updater plugin's, then a restart where the plugin does not exit
/// the app itself.
pub fn plugin_installer<R: Runtime>() -> Installer<R> {
    Box::new(|app, update, bytes| {
        update
            .install(bytes)
            .map_err(|error| install_error(&error))?;
        // Windows never gets here: the installer replaces the app and starts it again (`/R`).
        app.restart()
    })
}

/// The app's updates, as Tauri manages them: the update found by the last check, and the
/// download in progress.
pub struct AppUpdates<R: Runtime> {
    endpoint: Option<Url>,
    installer: Installer<R>,
    found: Mutex<Option<Update>>,
    download: Mutex<Option<AbortHandle>>,
}

impl<R: Runtime> AppUpdates<R> {
    /// Updates from the configured manifest, or from `endpoint` instead (a development build's
    /// [`endpoint_from_environment`]), installed by `installer`.
    #[must_use]
    pub fn new(endpoint: Option<Url>, installer: Installer<R>) -> Self {
        Self {
            endpoint,
            installer,
            found: Mutex::new(None),
            download: Mutex::new(None),
        }
    }

    /// Asks the manifest whether a newer version is published, and remembers it for
    /// [`Self::install`].
    ///
    /// # Errors
    ///
    /// `network` when the manifest cannot be reached, `updateFailed` otherwise (none is
    /// published, it lacks this platform, the configuration is wrong).
    pub async fn check(&self, app: &AppHandle<R>) -> Result<UpdateCheck, IpcError> {
        let mut builder = app
            .updater_builder()
            .version_comparator(|installed, release| is_newer(&release.version, &installed))
            .timeout(CHECK_TIMEOUT);
        if let Some(endpoint) = &self.endpoint {
            builder = builder
                .endpoints(vec![endpoint.clone()])
                .map_err(|error| check_error(&error))?;
        }
        let updater = builder.build().map_err(|error| check_error(&error))?;
        let found = updater.check().await.map_err(|error| check_error(&error))?;
        let current_version = app.package_info().version.to_string();
        let answer = match &found {
            Some(update) => {
                UpdateCheck::available(&current_version, &update.version, update.body.as_deref())
            }
            None => UpdateCheck::UpToDate { current_version },
        };
        *lock(&self.found) = found;
        Ok(answer)
    }

    /// Downloads the update the last check found, telling `on_progress`, verifies its signature
    /// and runs its installer: the app then closes and starts again in the new version.
    ///
    /// # Errors
    ///
    /// `invalidRequest` when no update was found, `busy` while another download runs,
    /// `cancelled` when [`Self::cancel`] stops the download, `network` when the download
    /// fails, `updateFailed` when the signature does not match or the installer cannot run. The
    /// installed version stays in every case.
    pub async fn install(
        &self,
        app: &AppHandle<R>,
        on_progress: &Channel<UpdateProgress>,
    ) -> Result<(), IpcError> {
        let Some(update) = lock(&self.found).clone() else {
            return Err(IpcError::new(
                ErrorCode::InvalidRequest,
                "no update was found: check for updates first",
            ));
        };
        let registration = {
            let mut download = lock(&self.download);
            if download.is_some() {
                return Err(IpcError::new(
                    ErrorCode::Busy,
                    "the update is already downloading",
                ));
            }
            let (handle, registration) = AbortHandle::new_pair();
            *download = Some(handle);
            registration
        };
        let mut meter = DownloadMeter::default();
        let downloaded = Abortable::new(
            update.download(
                |chunk, total| {
                    if let Some(progress) = meter.add(chunk, total) {
                        // A closed channel only means the UI stopped listening.
                        let _ = on_progress.send(progress);
                    }
                },
                || (),
            ),
            registration,
        )
        .await;
        lock(&self.download).take();
        let bytes = match downloaded {
            Err(_aborted) => {
                return Err(IpcError::new(
                    ErrorCode::Cancelled,
                    "the update download was cancelled",
                ));
            }
            Ok(Err(error)) => return Err(install_error(&error)),
            Ok(Ok(bytes)) => bytes,
        };
        let _ = on_progress.send(UpdateProgress::Installing);
        (self.installer)(app, &update, bytes)
    }

    /// Stops the download in progress, if any: [`Self::install`] then fails with `cancelled`.
    pub fn cancel(&self) {
        if let Some(download) = lock(&self.download).take() {
            download.abort();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn finds_a_newer_release_newer() {
        assert!(is_newer(&version("0.2.0"), &version("0.1.0")));
        assert!(is_newer(&version("1.0.0"), &version("0.9.9")));
    }

    #[test]
    fn orders_the_alphas_of_a_version_and_the_version_after_them() {
        assert!(is_newer(
            &version("0.1.0-alpha.2"),
            &version("0.1.0-alpha.1")
        ));
        assert!(is_newer(&version("0.1.0"), &version("0.1.0-alpha.2")));
        assert!(is_newer(
            &version("0.1.0-beta.1"),
            &version("0.1.0-alpha.9")
        ));
        assert!(is_newer(
            &version("0.1.0-alpha.10"),
            &version("0.1.0-alpha.2")
        ));
        assert!(!is_newer(&version("0.1.0-alpha.2"), &version("0.1.0")));
    }

    #[test]
    fn never_offers_the_same_or_an_older_version() {
        assert!(!is_newer(&version("0.1.0"), &version("0.1.0")));
        assert!(!is_newer(
            &version("0.1.0-alpha.1"),
            &version("0.1.0-alpha.1")
        ));
        assert!(!is_newer(&version("0.0.9"), &version("0.1.0")));
    }

    #[test]
    fn ignores_build_metadata() {
        assert!(!is_newer(&version("0.1.0+2"), &version("0.1.0+1")));
        assert!(!is_newer(&version("0.1.0+1"), &version("0.1.0")));
    }

    #[test]
    fn takes_an_http_or_https_endpoint_override() {
        assert_eq!(
            endpoint_override(Some(" http://127.0.0.1:8765/latest.json ")),
            Some(Url::parse("http://127.0.0.1:8765/latest.json").unwrap())
        );
        assert!(endpoint_override(Some("https://example.org/latest.json")).is_some());
    }

    #[test]
    fn ignores_a_missing_blank_or_wrong_endpoint_override() {
        assert_eq!(endpoint_override(None), None);
        assert_eq!(endpoint_override(Some("  ")), None);
        assert_eq!(endpoint_override(Some("not an address")), None);
        assert_eq!(endpoint_override(Some("file:///C:/latest.json")), None);
    }

    #[test]
    fn tells_a_failed_check_from_the_network() {
        assert_eq!(
            check_error(&UpdaterError::ReleaseNotFound).code,
            ErrorCode::UpdateFailed
        );
        assert_eq!(
            check_error(&UpdaterError::TargetsNotFound(vec![
                "windows-x86_64".into()
            ]))
            .code,
            ErrorCode::UpdateFailed
        );
    }

    #[test]
    fn reports_a_bad_signature_or_a_refused_download_as_a_failed_update() {
        assert_eq!(
            install_error(&UpdaterError::MissingSignedVersion).code,
            ErrorCode::UpdateFailed
        );
        assert_eq!(
            install_error(&UpdaterError::Network("404 Not Found".into())).code,
            ErrorCode::UpdateFailed
        );
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "takes what DownloadMeter::add returns"
    )]
    fn downloaded(progress: Option<UpdateProgress>) -> Option<u64> {
        match progress {
            Some(UpdateProgress::Downloading {
                downloaded_bytes, ..
            }) => Some(downloaded_bytes),
            _ => None,
        }
    }

    #[test]
    fn tells_the_download_in_hundredths_of_the_installer() {
        let mut meter = DownloadMeter::default();
        let total = Some(10_000);
        assert_eq!(
            downloaded(meter.add(10, total)),
            Some(10),
            "the first chunk"
        );
        assert_eq!(downloaded(meter.add(50, total)), None);
        assert_eq!(downloaded(meter.add(50, total)), Some(110));
        assert_eq!(downloaded(meter.add(99, total)), None);
        assert_eq!(
            downloaded(meter.add(9_791, total)),
            Some(10_000),
            "the last"
        );
    }

    #[test]
    fn tells_a_download_of_unknown_size_every_mebibyte() {
        let mut meter = DownloadMeter::default();
        assert_eq!(downloaded(meter.add(1, None)), Some(1));
        assert_eq!(downloaded(meter.add(1 << 19, None)), None);
        assert_eq!(downloaded(meter.add(1 << 19, None)), Some(1 + (1 << 20)));
    }

    #[test]
    fn tells_every_chunk_of_a_tiny_or_empty_installer() {
        let mut meter = DownloadMeter::default();
        assert_eq!(downloaded(meter.add(0, Some(0))), Some(0));
        assert_eq!(downloaded(meter.add(1, Some(50))), Some(1));
        assert_eq!(downloaded(meter.add(1, Some(50))), Some(2));
    }

    // The whole path through the updater plugin, against a local server: a mock app whose
    // updater trusts a throwaway key pair made for these tests (its private key was never kept),
    // and an installer that only records what it would run.

    use std::sync::Arc;

    use serde_json::json;
    use tauri::ipc::InvokeResponseBody;
    use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
    use tauri::{App, Manager};

    use crate::test_support::{Route, TestServer};

    /// The public key of the throwaway pair.
    const TEST_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDJFMjZBMTgxQTg0Qjc2RUQKUldUdGRrdW9nYUVtTGdaMEw4NnByUXVCY3QxUjdnUVJsU2dIRlVnNC9xNy9McjFwMHNpNWFyUHMK";
    /// The pretend installer, and its signature by the throwaway key, bound to 0.1.0-alpha.2.
    const TEST_INSTALLER: &[u8] = b"Ballaconme test installer 0.1.0-alpha.2\n";
    const TEST_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUdGRrdW9nYUVtTHVWYllEOXYyR3BZRXd5ano2NjZIbWRLMGxJd0Uwc1UvZ1hVNUxCZUtBK2s5ZDNvbXduUmNmdWczamk2OFlWa2QvUVVPNjJTakhHeng3czc1eVNHZlFjPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MzczODM1CWZpbGU6cGF5bG9hZC5iaW4JdmVyc2lvbjowLjEuMC1hbHBoYS4yCjNyaUJ4elBza1Q5OFVZUDIyS2pqUHBZYWRiMlIvR2hxMTlOcGhzcXcrZHhDdGJZd0gycDdDUWw1aXl4YUZFeXVFWTRIOWxJOGtzVGVNNloxT09MMkN3PT0K";

    /// What the recording installer was given.
    type Installed = Arc<Mutex<Vec<Vec<u8>>>>;

    /// A manifest announcing `version`, its installer at `installer_url`.
    fn manifest(version: &str, installer_url: &str, notes: Option<&str>) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "version": version,
            "notes": notes,
            "pub_date": "2027-01-15T10:00:00Z",
            "platforms": {
                "windows-x86_64": { "signature": TEST_SIGNATURE, "url": installer_url },
                "linux-x86_64": { "signature": TEST_SIGNATURE, "url": installer_url },
                "darwin-aarch64": { "signature": TEST_SIGNATURE, "url": installer_url },
                "darwin-x86_64": { "signature": TEST_SIGNATURE, "url": installer_url },
            },
        }))
        .unwrap()
    }

    /// A mock app at `installed_version` whose updates come from `endpoint`.
    fn app(installed_version: &str, endpoint: &str) -> (App<MockRuntime>, Installed) {
        let mut context = mock_context(noop_assets());
        context.config_mut().plugins.0.insert(
            "updater".into(),
            json!({
                "pubkey": TEST_PUBKEY,
                "endpoints": ["https://example.invalid/latest.json"],
                "requireSignedVersion": true,
            }),
        );
        context.package_info_mut().version = Version::parse(installed_version).unwrap();
        let installed: Installed = Arc::default();
        let record = Arc::clone(&installed);
        let recorder: Installer<MockRuntime> = Box::new(move |_app, _update, bytes| {
            lock(&record).push(bytes);
            Ok(())
        });
        let app = mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .manage(AppUpdates::new(
                Some(Url::parse(endpoint).unwrap()),
                recorder,
            ))
            .build(context)
            .unwrap();
        (app, installed)
    }

    fn updates(app: &App<MockRuntime>) -> tauri::State<'_, AppUpdates<MockRuntime>> {
        app.state::<AppUpdates<MockRuntime>>()
    }

    /// A channel that keeps what it is sent.
    fn recording_channel() -> (Channel<UpdateProgress>, Arc<Mutex<Vec<UpdateProgress>>>) {
        let sent: Arc<Mutex<Vec<UpdateProgress>>> = Arc::default();
        let keep = Arc::clone(&sent);
        let channel = Channel::new(move |body| {
            if let InvokeResponseBody::Json(json) = body {
                lock(&keep).push(serde_json::from_str(&json).unwrap());
            }
            Ok(())
        });
        (channel, sent)
    }

    #[test]
    fn offers_a_newer_alpha_and_installs_it_once_its_signature_is_verified() {
        let server = ServedUpdate::new("0.1.0-alpha.2", TEST_INSTALLER, Some(" Novità \n"));
        let (app, installed) = app("0.1.0-alpha.1", &server.manifest_url());
        let check = tauri::async_runtime::block_on(updates(&app).check(app.handle()));
        assert_eq!(
            check,
            Ok(UpdateCheck::Available {
                current_version: "0.1.0-alpha.1".into(),
                version: "0.1.0-alpha.2".into(),
                notes: Some("Novità".into()),
            })
        );
        let (channel, sent) = recording_channel();
        let result = tauri::async_runtime::block_on(updates(&app).install(app.handle(), &channel));
        assert_eq!(result, Ok(()));
        assert_eq!(*lock(&installed), vec![TEST_INSTALLER.to_vec()]);
        let sent = lock(&sent).clone();
        assert_eq!(sent.last(), Some(&UpdateProgress::Installing));
        let size = u64::try_from(TEST_INSTALLER.len()).unwrap();
        assert!(sent.contains(&UpdateProgress::Downloading {
            downloaded_bytes: size,
            total_bytes: Some(size),
        }));
    }

    #[test]
    fn answers_up_to_date_for_the_same_or_an_older_version() {
        let server = ServedUpdate::new("0.1.0-alpha.2", TEST_INSTALLER, None);
        for installed in ["0.1.0-alpha.2", "0.1.0"] {
            let (app, _) = app(installed, &server.manifest_url());
            let check = tauri::async_runtime::block_on(updates(&app).check(app.handle()));
            assert_eq!(
                check,
                Ok(UpdateCheck::UpToDate {
                    current_version: installed.into()
                })
            );
            let (channel, _) = recording_channel();
            let error =
                tauri::async_runtime::block_on(updates(&app).install(app.handle(), &channel))
                    .unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidRequest, "nothing to install");
        }
    }

    #[test]
    fn refuses_an_installer_whose_signature_does_not_match_keeping_the_installed_version() {
        let server = ServedUpdate::new("0.1.0-alpha.2", b"tampered installer", None);
        let (app, installed) = app("0.1.0-alpha.1", &server.manifest_url());
        assert!(tauri::async_runtime::block_on(updates(&app).check(app.handle())).is_ok());
        let (channel, sent) = recording_channel();
        let error = tauri::async_runtime::block_on(updates(&app).install(app.handle(), &channel))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::UpdateFailed);
        assert!(lock(&installed).is_empty());
        assert!(!lock(&sent).contains(&UpdateProgress::Installing));
    }

    #[test]
    fn refuses_a_signed_installer_announced_as_another_version() {
        // A manifest pairing a newer number with the installer signed for 0.1.0-alpha.2.
        let server = ServedUpdate::new("0.1.0-alpha.3", TEST_INSTALLER, None);
        let (app, installed) = app("0.1.0-alpha.1", &server.manifest_url());
        assert!(tauri::async_runtime::block_on(updates(&app).check(app.handle())).is_ok());
        let (channel, _) = recording_channel();
        let error = tauri::async_runtime::block_on(updates(&app).install(app.handle(), &channel))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::UpdateFailed);
        assert!(lock(&installed).is_empty());
    }

    #[test]
    fn fails_the_check_without_a_published_manifest() {
        let server = TestServer::start(Vec::new());
        let (app, _) = app("0.1.0-alpha.1", &server.url("/latest.json"));
        let error = tauri::async_runtime::block_on(updates(&app).check(app.handle())).unwrap_err();
        assert_eq!(error.code, ErrorCode::UpdateFailed);
    }

    #[test]
    fn fails_the_check_as_the_network_when_nothing_answers() {
        // A port that was free a moment ago: nothing listens there.
        let address = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let (app, _) = app("0.1.0-alpha.1", &format!("http://{address}/latest.json"));
        let error = tauri::async_runtime::block_on(updates(&app).check(app.handle())).unwrap_err();
        assert_eq!(error.code, ErrorCode::Network);
    }

    #[test]
    fn reports_a_missing_installer_as_a_failed_update() {
        let server = ServedUpdate::without_installer("0.1.0-alpha.2");
        let (app, installed) = app("0.1.0-alpha.1", &server.manifest_url());
        assert!(tauri::async_runtime::block_on(updates(&app).check(app.handle())).is_ok());
        let (channel, _) = recording_channel();
        let error = tauri::async_runtime::block_on(updates(&app).install(app.handle(), &channel))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::UpdateFailed);
        assert!(lock(&installed).is_empty());
    }

    #[test]
    fn cancels_nothing_when_nothing_downloads() {
        let server = TestServer::start(Vec::new());
        let (app, _) = app("0.1.0-alpha.1", &server.url("/latest.json"));
        updates(&app).cancel();
        assert!(lock(&updates(&app).download).is_none());
    }

    #[test]
    fn cancels_a_download_in_progress() {
        let server = ServedUpdate::stalling("0.1.0-alpha.2");
        let (app, installed) = app("0.1.0-alpha.1", &server.manifest_url());
        assert!(tauri::async_runtime::block_on(updates(&app).check(app.handle())).is_ok());
        let handle = app.handle().clone();
        let downloading = std::thread::spawn(move || {
            let (channel, _) = recording_channel();
            let updates = handle.state::<AppUpdates<MockRuntime>>();
            tauri::async_runtime::block_on(updates.install(&handle, &channel))
        });
        assert!(crate::test_support::eventually(
            core::time::Duration::from_secs(5),
            || lock(&updates(&app).download).is_some()
        ));
        updates(&app).cancel();
        let error = downloading.join().unwrap().unwrap_err();
        assert_eq!(error.code, ErrorCode::Cancelled);
        assert!(lock(&installed).is_empty());
    }

    /// A local server publishing a manifest and the installer it names.
    struct ServedUpdate {
        server: TestServer,
    }

    impl ServedUpdate {
        fn new(version: &str, installer: &[u8], notes: Option<&str>) -> Self {
            Self::serve(version, Some(installer.to_vec()), notes, false)
        }

        fn without_installer(version: &str) -> Self {
            Self::serve(version, None, None, false)
        }

        /// An installer that never finishes downloading.
        fn stalling(version: &str) -> Self {
            Self::serve(version, Some(TEST_INSTALLER.to_vec()), None, true)
        }

        fn serve(
            version: &str,
            installer: Option<Vec<u8>>,
            notes: Option<&str>,
            stall: bool,
        ) -> Self {
            // The manifest names the installer on the same server, so the port comes first.
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let installer_url = format!("http://{address}/installer.exe");
            let mut routes = vec![Route {
                path: "/latest.json".into(),
                status: 200,
                body: manifest(version, &installer_url, notes),
            }];
            if let Some(body) = installer {
                routes.push(Route {
                    path: "/installer.exe".into(),
                    status: 200,
                    body,
                });
            }
            let server = TestServer::serve(listener, routes, stall.then_some("/installer.exe"));
            Self { server }
        }

        fn manifest_url(&self) -> String {
            self.server.url("/latest.json")
        }
    }
}
