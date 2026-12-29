//! The colleagues' server's API (ADR 0033, section 6) over HTTPS, with the operating system's
//! TLS, the size caps and the timeouts. Every answer is checked before anything of it is used.

use core::time::Duration;
use std::io::Read;

use choreography::{
    AnalysisKey, AnalysisProfile, CommunityEntry, CommunityPage, CommunityQuery, Sha256Digest,
    ShareDate, Shared, SharedAnalysesError, VideoSourceId, VideoTitle,
};
use serde::Deserialize;
use storage::MAX_COMPRESSED_BYTES;
use ureq::Agent;
use ureq::http::Response;

use crate::access_key::AccessKey;
use crate::invitation::ServerAddress;
use crate::server_access::KeyLabel;

/// The media type of a shared analysis document.
pub const ANALYSIS_MEDIA_TYPE: &str = "application/vnd.ballaconme.analysis+json";

/// The largest answer other than an analysis: a status, a page of the community library, a
/// problem's details.
const MAX_SMALL_BODY: u64 = 1024 * 1024;

/// How much of a download is read at a time: progress is told after each.
const CHUNK: usize = 64 * 1024;

/// How long the server may take, so that it never makes the game wait (ADR 0033, section 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    /// To resolve the server's name and connect, TLS included: 3 s.
    pub connect: Duration,
    /// For the answer's headers, once the request is sent: 5 s.
    pub headers: Duration,
    /// For a body that stalls: 10 s without a byte.
    pub stall: Duration,
    /// For a whole body: 30 s, about 2 MB on a slow school network.
    pub body: Duration,
    /// For a whole upload, answer included, in the background: 60 s.
    pub upload: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(3),
            headers: Duration::from_secs(5),
            stall: Duration::from_secs(10),
            body: Duration::from_secs(30),
            upload: Duration::from_secs(60),
        }
    }
}

/// What `GET /v1/status` answers for a key the server knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerStatus {
    /// The label the product owner gave the key.
    pub label: KeyLabel,
}

/// Why `GET /v1/status` did not tell the key's label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusError {
    /// The server could not be reached, or failed. Holds why.
    Unreachable(String),
    /// The server does not know the key.
    KeyRefused,
    /// Something answered that is no colleagues' server of this version. Holds why.
    NotAServer(String),
}

/// A request's answer, the body still to read.
type Answer = Response<ureq::Body>;

/// The HTTP side of the colleagues' server: two agents, one with the short timeouts of a
/// preparation, one for uploads in the background. No redirects are followed, so that the key
/// never goes anywhere else.
#[derive(Debug, Clone)]
pub struct ServerApi {
    lookups: Agent,
    uploads: Agent,
}

impl ServerApi {
    /// The API with `timeouts`, for every server.
    #[must_use]
    pub fn new(timeouts: Timeouts) -> Self {
        let user_agent = format!("ballaconme/{}", env!("CARGO_PKG_VERSION"));
        let agent = |total: Option<Duration>, headers: Duration, stall: Duration| -> Agent {
            Agent::config_builder()
                .tls_config(
                    ureq::tls::TlsConfig::builder()
                        .provider(ureq::tls::TlsProvider::NativeTls)
                        .build(),
                )
                .http_status_as_error(false)
                .max_redirects(0)
                .user_agent(user_agent.as_str())
                .timeout_resolve(Some(timeouts.connect))
                .timeout_connect(Some(timeouts.connect))
                .timeout_send_request(Some(timeouts.headers))
                .timeout_recv_response(Some(headers))
                .timeout_per_read(Some(stall))
                .timeout_recv_body(Some(timeouts.body))
                .timeout_global(total)
                .build()
                .into()
        };
        Self {
            lookups: agent(None, timeouts.headers, timeouts.stall),
            // The server checks an upload before it answers, one at a time: it may take a while.
            uploads: agent(Some(timeouts.upload), timeouts.upload, timeouts.upload),
        }
    }

    /// `GET /v1/status`: the label of `key`, which tells that the server is a colleagues' server
    /// and knows the key.
    ///
    /// # Errors
    ///
    /// Returns a [`StatusError`] for anything but a valid status.
    pub fn status(
        &self,
        server: &ServerAddress,
        key: &AccessKey,
    ) -> Result<ServerStatus, StatusError> {
        #[derive(Deserialize)]
        struct StatusDto {
            label: String,
        }
        let url = format!("{}/v1/status", server.base_url());
        let answer = self
            .lookups
            .get(&url)
            .header("Authorization", bearer(key))
            .header("Accept", "application/json")
            .call()
            .map_err(|error| StatusError::Unreachable(error.to_string()))?;
        let status = answer.status().as_u16();
        match status {
            200 => {}
            401 => return Err(StatusError::KeyRefused),
            408 | 429 | 500..=599 => {
                return Err(StatusError::Unreachable(format!(
                    "the server answered {status}"
                )));
            }
            _ => {
                return Err(StatusError::NotAServer(format!(
                    "the server answered {status}"
                )));
            }
        }
        let body = small_body(answer).map_err(StatusError::Unreachable)?;
        let dto: StatusDto = serde_json::from_slice(&body)
            .map_err(|_| StatusError::NotAServer("the status is not the expected JSON".into()))?;
        let label = KeyLabel::new(&dto.label)
            .map_err(|_| StatusError::NotAServer("the key's label is not valid".into()))?;
        Ok(ServerStatus { label })
    }

    /// `GET /v1/analyses/{key}`: the stored gzip bytes of the analysis `analysis`, their SHA-256
    /// checked against the `ETag`, or `None` when the server has none. `on_chunk` hears how many
    /// bytes came, and the total when the server tells it; the download stops once `stop` says so.
    ///
    /// # Errors
    ///
    /// Returns [`SharedAnalysesError::KeyRefused`] for `401`, `Unreachable` for no answer, a
    /// timeout, `429` or `5xx`, `Refused` for another refusal, and `Invalid` for a body over
    /// the size limit, an `ETag` that does not match or another answer.
    pub fn fetch(
        &self,
        server: &ServerAddress,
        key: &AccessKey,
        analysis: AnalysisKey,
        on_chunk: &mut dyn FnMut(u64, Option<u64>),
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Vec<u8>>, SharedAnalysesError> {
        let url = analysis_url(server, analysis);
        let answer = self
            .lookups
            .get(&url)
            .header("Authorization", bearer(key))
            .header("Accept", ANALYSIS_MEDIA_TYPE)
            .call()
            .map_err(unreachable)?;
        match answer.status().as_u16() {
            200 => {}
            404 => return Ok(None),
            status => return Err(failure(status, answer)),
        }
        let etag = header(&answer, "etag");
        let mut body = answer.into_body();
        let total = body.content_length();
        if total.is_some_and(|total| total > MAX_COMPRESSED_BYTES as u64) {
            return Err(SharedAnalysesError::Invalid(format!(
                "the analysis is {} bytes, more than {MAX_COMPRESSED_BYTES}",
                total.unwrap_or_default()
            )));
        }
        let mut reader = body.as_reader();
        let mut bytes = Vec::with_capacity(
            total.map_or(CHUNK, |total| usize::try_from(total).unwrap_or(CHUNK)),
        );
        let mut chunk = vec![0; CHUNK];
        on_chunk(0, total);
        loop {
            if stop() {
                return Err(SharedAnalysesError::Unreachable(
                    "the download was cancelled".into(),
                ));
            }
            let read = reader
                .read(&mut chunk)
                .map_err(|error| unreachable_io(&error))?;
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..read]);
            if bytes.len() > MAX_COMPRESSED_BYTES {
                return Err(SharedAnalysesError::Invalid(format!(
                    "the analysis is more than {MAX_COMPRESSED_BYTES} bytes"
                )));
            }
            on_chunk(bytes.len() as u64, total);
        }
        let expected = etag.as_deref().and_then(etag_digest).ok_or_else(|| {
            SharedAnalysesError::Invalid("the analysis has no SHA-256 ETag".into())
        })?;
        if Sha256Digest::of(&bytes) != expected {
            return Err(SharedAnalysesError::Invalid(
                "the analysis does not match its ETag".into(),
            ));
        }
        Ok(Some(bytes))
    }

    /// Offers the gzip document `gzip` of the analysis `analysis`: `HEAD` first, which tells an
    /// analysis already there without sending it, then `PUT` with `If-None-Match: *`, so that the
    /// first upload wins.
    ///
    /// # Errors
    ///
    /// Returns [`SharedAnalysesError::KeyRefused`] for `401`, `Unreachable` for no answer, a
    /// timeout, `429` or `5xx`, `Refused` with the problem's code for a refusal for good (`400`,
    /// `411`, `413`, `415`, `422`…), and `Invalid` for an answer that makes no sense.
    pub fn upload(
        &self,
        server: &ServerAddress,
        key: &AccessKey,
        analysis: AnalysisKey,
        gzip: &[u8],
    ) -> Result<Shared, SharedAnalysesError> {
        let url = analysis_url(server, analysis);
        let head = self
            .uploads
            .head(&url)
            .header("Authorization", bearer(key))
            .call()
            .map_err(unreachable)?;
        match head.status().as_u16() {
            200 => return Ok(Shared::AlreadyThere),
            404 => {}
            status => return Err(failure(status, head)),
        }
        let answer = self
            .uploads
            .put(&url)
            .header("Authorization", bearer(key))
            .header("Content-Type", ANALYSIS_MEDIA_TYPE)
            .header("Content-Encoding", "gzip")
            .header("If-None-Match", "*")
            .send(gzip)
            .map_err(unreachable)?;
        match answer.status().as_u16() {
            201 => {
                let sent = Sha256Digest::of(gzip);
                match header(&answer, "etag").as_deref().map(etag_digest) {
                    Some(Some(stored)) if stored != sent => Err(SharedAnalysesError::Invalid(
                        "the server stored other bytes than those sent".into(),
                    )),
                    _ => Ok(Shared::Stored),
                }
            }
            412 => Ok(Shared::AlreadyThere),
            status => Err(failure(status, answer)),
        }
    }

    /// `GET /v1/analyses?profile=&q=&page=&per_page=`: one page of the community library of
    /// `profile`, each entry checked to be of that profile.
    ///
    /// # Errors
    ///
    /// As [`fetch`](Self::fetch), and `Invalid` for a page that is not one of `profile`.
    pub fn list(
        &self,
        server: &ServerAddress,
        key: &AccessKey,
        profile: &AnalysisProfile,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, SharedAnalysesError> {
        let url = format!("{}/v1/analyses", server.base_url());
        let mut request = self
            .lookups
            .get(&url)
            .header("Authorization", bearer(key))
            .header("Accept", "application/json")
            .query("profile", profile.id().to_string())
            .query("page", query.page().to_string())
            .query("per_page", query.per_page().to_string());
        if let Some(search) = query.search() {
            request = request.query("q", search.as_str());
        }
        let answer = request.call().map_err(unreachable)?;
        match answer.status().as_u16() {
            200 => {}
            status => return Err(failure(status, answer)),
        }
        let body = small_body(answer).map_err(SharedAnalysesError::Unreachable)?;
        page_of(&body, profile)
    }
}

/// The page of the community library of `profile` in the JSON `body`.
fn page_of(body: &[u8], profile: &AnalysisProfile) -> Result<CommunityPage, SharedAnalysesError> {
    #[derive(Deserialize)]
    struct PageDto {
        page: u32,
        per_page: u32,
        total: u64,
        entries: Vec<EntryDto>,
    }
    #[derive(Deserialize)]
    struct EntryDto {
        key: String,
        video_source: String,
        title: String,
        duration_secs: f64,
        shared_on: String,
        downloads: u64,
    }
    let invalid = |what: String| SharedAnalysesError::Invalid(what);
    let page: PageDto = serde_json::from_slice(body)
        .map_err(|error| invalid(format!("the page is not the expected JSON: {error}")))?;
    let entries = page
        .entries
        .into_iter()
        .map(|entry| {
            let key = AnalysisKey::parse(&entry.key).map_err(|error| invalid(error.to_string()))?;
            let source = VideoSourceId::parse(&entry.video_source)
                .map_err(|error| invalid(error.to_string()))?;
            if profile.key_of(&source).ok() != Some(key) {
                return Err(invalid(format!(
                    "the entry {key} is not of this app's analysis profile"
                )));
            }
            let title =
                VideoTitle::new(&entry.title).map_err(|error| invalid(error.to_string()))?;
            let duration = Duration::try_from_secs_f64(entry.duration_secs)
                .map_err(|error| invalid(format!("the entry's length: {error}")))?;
            let shared_on =
                ShareDate::parse(&entry.shared_on).map_err(|error| invalid(error.to_string()))?;
            CommunityEntry::new(key, source, title, duration, shared_on, entry.downloads)
                .map_err(|error| invalid(error.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    CommunityPage::new(page.page, page.per_page, page.total, entries)
        .map_err(|error| invalid(error.to_string()))
}

/// The address of the analysis `analysis` on `server`.
fn analysis_url(server: &ServerAddress, analysis: AnalysisKey) -> String {
    format!("{}/v1/analyses/{analysis}", server.base_url())
}

/// The `Authorization` header of `key`.
fn bearer(key: &AccessKey) -> String {
    format!("Bearer {}", key.header_value())
}

/// The header `name` of `answer`, when it is text.
fn header(answer: &Answer, name: &str) -> Option<String> {
    answer
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(ToOwned::to_owned)
}

/// The digest an `ETag` of the form `"sha256-<hex>"` names.
fn etag_digest(etag: &str) -> Option<Sha256Digest> {
    let etag = etag.trim();
    let etag = etag.strip_prefix("W/").unwrap_or(etag);
    let hex = etag
        .strip_prefix('"')?
        .strip_suffix('"')?
        .strip_prefix("sha256-")?;
    Sha256Digest::parse(hex).ok()
}

/// The body of a small answer, read whole within [`MAX_SMALL_BODY`].
fn small_body(answer: Answer) -> Result<Vec<u8>, String> {
    let mut body = answer.into_body();
    body.with_config()
        .limit(MAX_SMALL_BODY)
        .read_to_vec()
        .map_err(|error| error.to_string())
}

/// The failure an answer of `status` tells: `401` is the key refused; a timeout, `429` and
/// `5xx` mean the server cannot serve now; another `4xx` is a refusal for good, with the stable
/// code of its problem details; anything else makes no sense here.
fn failure(status: u16, answer: Answer) -> SharedAnalysesError {
    match status {
        401 => SharedAnalysesError::KeyRefused,
        408 | 429 | 500..=599 => {
            SharedAnalysesError::Unreachable(format!("the server answered {status}"))
        }
        400..=499 => SharedAnalysesError::Refused(
            small_body(answer)
                .ok()
                .and_then(|body| problem_code(&body))
                .unwrap_or_else(|| status.to_string()),
        ),
        _ => SharedAnalysesError::Invalid(format!("the server answered {status}")),
    }
}

/// The stable `code` of problem details (RFC 9457), when it is a plain word.
fn problem_code(body: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct ProblemDto {
        code: String,
    }
    let problem: ProblemDto = serde_json::from_slice(body).ok()?;
    let plain = !problem.code.is_empty()
        && problem.code.len() <= 64
        && problem
            .code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric());
    plain.then_some(problem.code)
}

/// A request that got no answer: no network, no name, a refused certificate, a timeout.
#[expect(
    clippy::needless_pass_by_value,
    reason = "used with map_err, which hands the error over"
)]
fn unreachable(error: ureq::Error) -> SharedAnalysesError {
    SharedAnalysesError::Unreachable(error.to_string())
}

/// A body that stopped coming.
fn unreachable_io(error: &std::io::Error) -> SharedAnalysesError {
    SharedAnalysesError::Unreachable(format!("the download stopped: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_as_little_as_the_decision_says() {
        let timeouts = Timeouts::default();
        assert_eq!(timeouts.connect, Duration::from_secs(3));
        assert_eq!(timeouts.headers, Duration::from_secs(5));
        assert_eq!(timeouts.stall, Duration::from_secs(10));
        assert_eq!(timeouts.body, Duration::from_secs(30));
        assert_eq!(timeouts.upload, Duration::from_secs(60));
    }

    #[test]
    fn reads_the_digest_of_an_etag() {
        let digest = Sha256Digest::of(b"gzip");
        assert_eq!(etag_digest(&format!("\"sha256-{digest}\"")), Some(digest));
        assert_eq!(
            etag_digest(&format!(" W/\"sha256-{digest}\" ")),
            Some(digest)
        );
        assert_eq!(etag_digest(&format!("sha256-{digest}")), None);
        assert_eq!(etag_digest(&format!("\"md5-{digest}\"")), None);
        assert_eq!(etag_digest("\"sha256-abc\""), None);
        assert_eq!(etag_digest(""), None);
    }

    #[test]
    fn reads_the_code_of_problem_details_only_when_plain() {
        let body = br#"{"type":"about:blank","title":"x","status":422,"code":"keyMismatch"}"#;
        assert_eq!(problem_code(body).as_deref(), Some("keyMismatch"));
        assert_eq!(problem_code(br#"{"code":"a b"}"#), None);
        assert_eq!(problem_code(br#"{"code":""}"#), None);
        assert_eq!(
            problem_code(format!(r#"{{"code":"{}"}}"#, "a".repeat(65)).as_bytes()),
            None
        );
        assert_eq!(problem_code(b"not json"), None);
    }

    #[test]
    fn names_an_analysis_by_its_key_under_v1() {
        let server = ServerAddress::parse("https://ballaconme.example.org").unwrap();
        let key = AnalysisKey::parse(&"ab".repeat(32)).unwrap();
        assert_eq!(
            analysis_url(&server, key),
            format!(
                "https://ballaconme.example.org/v1/analyses/{}",
                "ab".repeat(32)
            )
        );
    }
}
