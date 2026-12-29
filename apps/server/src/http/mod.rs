//! The HTTP API of ADR 0033, section 6: thin handlers over the [`AnalysisService`].
//!
//! The request log tells the method, the route template, the status, the problem code and the
//! duration: never an address, a key, a label, a title or a video.

mod problem;
#[cfg(test)]
mod tests;

use core::time::Duration;
use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::rejection::QueryRejection;
use axum::extract::{ConnectInfo, Extension, MatchedPath, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use choreography::{AnalysisKey, CommunityPage, CommunityQuery, ProfileId, Sha256Digest};
use futures_util::StreamExt;
use serde::Serialize;
use storage::{MAX_COMPRESSED_BYTES, MAX_DOCUMENT_BYTES};
use tokio::sync::Semaphore;

pub use problem::{PROBLEM_MEDIA_TYPE, Problem, ProblemCode};

use crate::limits::{Action, FailedAuthentications, KeyLimits};
use crate::service::{AnalysisService, StoredAnalysis, Teacher, UploadError};

/// The media type of a shared analysis document.
pub const ANALYSIS_MEDIA_TYPE: &str = "application/vnd.ballaconme.analysis+json";

/// The server's version, as `GET /v1/status` tells it.
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The bytes read from an analysis file at a time while it is sent.
const CHUNK_BYTES: usize = 64 * 1024;

/// How the API waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiTimings {
    /// How long an upload waits for the one being checked: 10 s.
    pub upload_wait: Duration,
    /// How long the body of an upload may take to arrive: 120 s.
    pub body_timeout: Duration,
}

impl Default for ApiTimings {
    fn default() -> Self {
        Self {
            upload_wait: Duration::from_secs(10),
            body_timeout: Duration::from_secs(120),
        }
    }
}

/// The API: the service, the rate limits and the gate that lets one upload in at a time.
#[derive(Clone)]
pub struct Api {
    service: Arc<AnalysisService>,
    key_limits: Arc<KeyLimits>,
    failures: Arc<FailedAuthentications>,
    upload_gate: Arc<Semaphore>,
    timings: ApiTimings,
}

impl Api {
    /// The API over `service`.
    #[must_use]
    pub fn new(service: Arc<AnalysisService>, timings: ApiTimings) -> Self {
        Self {
            service,
            key_limits: Arc::new(KeyLimits::default()),
            failures: Arc::new(FailedAuthentications::default()),
            upload_gate: Arc::new(Semaphore::new(1)),
            timings,
        }
    }

    /// The router of every route of the API.
    pub fn router(&self) -> Router {
        let v1 = Router::new()
            .route("/v1/status", get(status))
            .route("/v1/analyses", get(list))
            .route(
                "/v1/analyses/{key}",
                get(download).head(head_analysis).put(upload),
            )
            .route_layer(middleware::from_fn_with_state(self.clone(), authenticate));
        Router::new()
            .route("/", get(home))
            .route("/robots.txt", get(robots))
            .merge(v1)
            .fallback(not_found)
            .method_not_allowed_fallback(method_not_allowed)
            .with_state(self.clone())
            .layer(middleware::map_response(common_headers))
            .layer(middleware::from_fn(log_request))
    }

    /// Forgets the addresses of failed authentications that no longer count. The server
    /// calls it every minute.
    pub fn forget_old_addresses(&self) {
        self.failures.forget_old(self.service.now());
    }

    /// How many addresses of failed authentications are held in memory.
    #[must_use]
    pub fn held_addresses(&self) -> usize {
        self.failures.held()
    }
}

/// Runs `work` on a thread that may block: the index and the files are synchronous.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Problem> {
    tokio::task::spawn_blocking(work).await.map_err(|_| {
        tracing::error!("a blocking task failed");
        Problem::internal()
    })
}

/// Logs the cause of a failure and gives the problem the client sees.
fn failed(error: &impl core::fmt::Display) -> Problem {
    tracing::error!("{error}");
    Problem::internal()
}

/// The address of the client: the last one `X-Forwarded-For` lists, which the reverse proxy
/// wrote, else the peer's. Used for the rate limit of failed authentications only, held in
/// memory, never logged.
fn client_address(request: &Request) -> IpAddr {
    let forwarded = request
        .headers()
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|address| address.trim().parse::<IpAddr>().ok())
        .next_back();
    forwarded
        .or_else(|| {
            request
                .extensions()
                .get::<ConnectInfo<SocketAddr>>()
                .map(|ConnectInfo(peer)| peer.ip())
        })
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
}

/// The bearer token of `headers`, if any.
fn bearer(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?.trim();
    let (scheme, token) = value.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| token.trim().to_owned())
}

/// Lets in the requests of a known, unrevoked access key, with the [`Teacher`] in their
/// extensions; refuses the others with `401`, and an address after ten failures a minute
/// with `429`.
async fn authenticate(State(api): State<Api>, mut request: Request, next: Next) -> Response {
    let now = api.service.now();
    let address = client_address(&request);
    if let Err(retry_after) = api.failures.check(address, now) {
        return Problem::rate_limited(retry_after).into_response();
    }
    let teacher = match bearer(request.headers()) {
        None => None,
        Some(token) => {
            let service = api.service.clone();
            match blocking(move || service.authenticate(&token)).await {
                Ok(Ok(teacher)) => teacher,
                Ok(Err(error)) => return failed(&error).into_response(),
                Err(problem) => return problem.into_response(),
            }
        }
    };
    let Some(teacher) = teacher else {
        api.failures.record(address, now);
        return Problem::unauthorized().into_response();
    };
    request.extensions_mut().insert(teacher);
    next.run(request).await
}

/// Adds the headers every response carries.
async fn common_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert("x-robots-tag", HeaderValue::from_static("noindex"));
    response
}

/// Logs one line per request: the method, the route template, the status, the problem code
/// and the duration. Never the address, the path itself, a header or a body.
async fn log_request(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "(unknown)".to_owned(), |path| path.as_str().to_owned());
    let started = Instant::now();
    let response = next.run(request).await;
    let code = response
        .extensions()
        .get::<ProblemCode>()
        .map_or("-", |code| code.0);
    tracing::info!(
        method = %method,
        route = %route,
        status = response.status().as_u16(),
        code = %code,
        millis = started.elapsed().as_millis(),
        "request"
    );
    response
}

async fn home() -> Html<&'static str> {
    Html(include_str!("home.html"))
}

async fn robots() -> ([(header::HeaderName, &'static str); 1], &'static str) {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "User-agent: *\nDisallow: /\n",
    )
}

async fn not_found() -> Problem {
    Problem::not_found()
}

async fn method_not_allowed() -> Problem {
    Problem::method_not_allowed()
}

/// The answer of `GET /v1/status`.
#[derive(Serialize)]
struct StatusBody {
    label: String,
    server: &'static str,
    max_compressed_bytes: usize,
    max_bytes: usize,
}

async fn status(Extension(teacher): Extension<Teacher>) -> Response {
    axum::Json(StatusBody {
        label: teacher
            .label
            .map_or_else(String::new, |label| label.as_str().to_owned()),
        server: SERVER_VERSION,
        max_compressed_bytes: MAX_COMPRESSED_BYTES,
        max_bytes: MAX_DOCUMENT_BYTES,
    })
    .into_response()
}

/// The headers that describe a stored analysis file.
fn analysis_headers(stored: StoredAnalysis) -> [(header::HeaderName, HeaderValue); 4] {
    [
        (
            header::ETAG,
            HeaderValue::from_str(&stored.etag()).unwrap_or(HeaderValue::from_static("\"\"")),
        ),
        (header::CONTENT_LENGTH, HeaderValue::from(stored.bytes)),
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static(ANALYSIS_MEDIA_TYPE),
        ),
        (header::CONTENT_ENCODING, HeaderValue::from_static("gzip")),
    ]
}

async fn head_analysis(State(api): State<Api>, Path(key): Path<String>) -> Response {
    let Ok(key) = AnalysisKey::parse(&key) else {
        return Problem::not_found().into_response();
    };
    let service = api.service.clone();
    match blocking(move || service.find(key)).await {
        Ok(Ok(Some(stored))) => (StatusCode::OK, analysis_headers(stored)).into_response(),
        Ok(Ok(None)) => Problem::not_found().into_response(),
        Ok(Err(error)) => failed(&error).into_response(),
        Err(problem) => problem.into_response(),
    }
}

async fn download(
    State(api): State<Api>,
    Extension(teacher): Extension<Teacher>,
    Path(key): Path<String>,
) -> Response {
    if let Err(retry_after) = api
        .key_limits
        .allow(teacher.id, Action::Download, api.service.now())
    {
        return Problem::rate_limited(retry_after).into_response();
    }
    let Ok(key) = AnalysisKey::parse(&key) else {
        return Problem::not_found().into_response();
    };
    let service = api.service.clone();
    match blocking(move || service.download(key)).await {
        Ok(Ok(Some((stored, file)))) => {
            (StatusCode::OK, analysis_headers(stored), body_of(file)).into_response()
        }
        Ok(Ok(None)) => Problem::not_found().into_response(),
        Ok(Err(error)) => failed(&error).into_response(),
        Err(problem) => problem.into_response(),
    }
}

/// A body streamed from `reader`, a chunk at a time, each read on a thread that may block.
fn body_of(reader: Box<dyn Read + Send>) -> Body {
    let chunks = futures_util::stream::unfold(Some(reader), |reader| async move {
        let mut reader = reader?;
        let read = tokio::task::spawn_blocking(move || {
            let mut chunk = vec![0; CHUNK_BYTES];
            let read = reader.read(&mut chunk)?;
            chunk.truncate(read);
            Ok::<_, io::Error>((reader, chunk))
        })
        .await
        .map_err(io::Error::other)
        .and_then(|read| read);
        match read {
            Ok((_, chunk)) if chunk.is_empty() => None,
            Ok((reader, chunk)) => Some((Ok(Bytes::from(chunk)), Some(reader))),
            Err(error) => Some((Err(error), None)),
        }
    });
    Body::from_stream(chunks)
}

/// The answer of `GET /v1/analyses`.
#[derive(Serialize)]
struct PageBody {
    page: u32,
    per_page: u32,
    total: u64,
    entries: Vec<EntryBody>,
}

/// One entry of [`PageBody`].
#[derive(Serialize)]
struct EntryBody {
    key: String,
    video_source: String,
    title: String,
    duration_secs: f64,
    shared_on: String,
    downloads: u64,
}

impl PageBody {
    fn of(page: &CommunityPage) -> Self {
        Self {
            page: page.page(),
            per_page: page.per_page(),
            total: page.total(),
            entries: page
                .entries()
                .iter()
                .map(|entry| EntryBody {
                    key: entry.key().to_string(),
                    video_source: entry.source().as_str().to_owned(),
                    title: entry.title().as_str().to_owned(),
                    duration_secs: entry.duration().as_secs_f64(),
                    shared_on: entry.shared_on().to_string(),
                    downloads: entry.downloads(),
                })
                .collect(),
        }
    }
}

/// The profile and the query of the parameters of `GET /v1/analyses`.
fn list_query(parameters: &[(String, String)]) -> Result<(ProfileId, CommunityQuery), Problem> {
    let parameter = |name: &str| {
        parameters
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let number = |name: &str, default: u32| match parameter(name) {
        None => Ok(default),
        Some(text) => text
            .parse::<u32>()
            .map_err(|_| Problem::invalid_query(&format!("`{name}` is not a whole number"))),
    };
    let profile = parameter("profile")
        .ok_or_else(|| Problem::invalid_query("`profile` is required"))
        .and_then(|text| {
            ProfileId::parse(text).map_err(|_| {
                Problem::invalid_query("`profile` is not 64 lowercase hexadecimal digits")
            })
        })?;
    let query = CommunityQuery::new(
        number("page", 1)?,
        number("per_page", CommunityQuery::DEFAULT_PER_PAGE)?,
    )
    .map_err(|error| Problem::invalid_query(&error.to_string()))?;
    let query = match parameter("q") {
        Some(text) => query.with_search(text),
        None => query,
    };
    Ok((profile, query))
}

async fn list(
    State(api): State<Api>,
    Extension(teacher): Extension<Teacher>,
    parameters: Result<Query<Vec<(String, String)>>, QueryRejection>,
) -> Response {
    if let Err(retry_after) = api
        .key_limits
        .allow(teacher.id, Action::ListPage, api.service.now())
    {
        return Problem::rate_limited(retry_after).into_response();
    }
    let Ok(Query(parameters)) = parameters else {
        return Problem::invalid_query("the query cannot be read").into_response();
    };
    let (profile, query) = match list_query(&parameters) {
        Ok(asked) => asked,
        Err(problem) => return problem.into_response(),
    };
    let service = api.service.clone();
    match blocking(move || service.browse(profile, &query)).await {
        Ok(Ok(page)) => axum::Json(PageBody::of(&page)).into_response(),
        Ok(Err(error)) => failed(&error).into_response(),
        Err(problem) => problem.into_response(),
    }
}

/// Whether the header `name` of `headers` is `expected`, without case or parameters.
fn header_is(headers: &HeaderMap, name: header::HeaderName, expected: &str) -> bool {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case(expected))
}

/// Checks the `sha-256` digest of `Content-Digest` (RFC 9530) against `body`, when sent.
fn check_digest(headers: &HeaderMap, body: &[u8]) -> Result<(), Problem> {
    let Some(value) = headers.get("content-digest") else {
        return Ok(());
    };
    let value = value
        .to_str()
        .map_err(|_| Problem::malformed("Content-Digest cannot be read"))?;
    let Some(digest) = value.split(',').find_map(|member| {
        let (algorithm, digest) = member.trim().split_once('=')?;
        algorithm
            .trim()
            .eq_ignore_ascii_case("sha-256")
            .then_some(digest.trim())
    }) else {
        return Ok(());
    };
    let expected = digest
        .strip_prefix(':')
        .and_then(|digest| digest.strip_suffix(':'))
        .and_then(|digest| BASE64.decode(digest).ok())
        .ok_or_else(|| Problem::malformed("the sha-256 of Content-Digest cannot be read"))?;
    if expected != Sha256Digest::of(body).bytes() {
        return Err(Problem::digest_mismatch());
    }
    Ok(())
}

/// Reads the body, at most `cap` bytes and exactly `length`.
async fn read_body(body: Body, length: usize, cap: usize) -> Result<Vec<u8>, Problem> {
    let mut chunks = body.into_data_stream();
    let mut bytes = Vec::with_capacity(length.min(cap));
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|_| Problem::malformed("the body could not be read"))?;
        if bytes.len() + chunk.len() > cap {
            return Err(Problem::too_large(&format!(
                "the analysis is more than {cap} bytes compressed"
            )));
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.len() != length {
        return Err(Problem::malformed(
            "the body is not as long as its Content-Length",
        ));
    }
    Ok(bytes)
}

async fn upload(
    State(api): State<Api>,
    Extension(teacher): Extension<Teacher>,
    Path(key): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    match upload_steps(&api, &teacher, &key, &headers, body).await {
        Ok(stored) => {
            let location = format!("/v1/analyses/{key}");
            (
                StatusCode::CREATED,
                [
                    (
                        header::ETAG,
                        HeaderValue::from_str(&stored.etag())
                            .unwrap_or(HeaderValue::from_static("\"\"")),
                    ),
                    (
                        header::LOCATION,
                        HeaderValue::from_str(&location).unwrap_or(HeaderValue::from_static("/")),
                    ),
                ],
            )
                .into_response()
        }
        Err(problem) => problem.into_response(),
    }
}

/// The checks of an upload, in the order of ADR 0033, section 5, then the storing.
async fn upload_steps(
    api: &Api,
    teacher: &Teacher,
    key: &str,
    headers: &HeaderMap,
    body: Body,
) -> Result<StoredAnalysis, Problem> {
    // 1. A known key (checked by `authenticate`), within the rate limits.
    api.key_limits
        .allow(teacher.id, Action::Upload, api.service.now())
        .map_err(Problem::rate_limited)?;
    // 2. The key of the address.
    let key = AnalysisKey::parse(key).map_err(|_| Problem::not_found())?;
    // 3. The media type, the encoding and the length.
    if !header_is(headers, header::CONTENT_TYPE, ANALYSIS_MEDIA_TYPE)
        || !header_is(headers, header::CONTENT_ENCODING, "gzip")
    {
        return Err(Problem::unsupported_media_type());
    }
    let length = headers
        .get(header::CONTENT_LENGTH)
        .ok_or_else(Problem::length_required)?
        .to_str()
        .ok()
        .and_then(|length| length.parse::<u64>().ok())
        .ok_or_else(|| Problem::malformed("Content-Length is not a number"))?;
    let length = usize::try_from(length)
        .ok()
        .filter(|length| *length <= MAX_COMPRESSED_BYTES)
        .ok_or_else(|| {
            Problem::too_large(&format!(
                "the analysis is {length} bytes compressed, more than {MAX_COMPRESSED_BYTES}"
            ))
        })?;
    // 4. Not stored yet, before the body is read.
    let is_stored = |api: &Api| {
        let service = api.service.clone();
        async move {
            match blocking(move || service.is_stored(key)).await? {
                Ok(true) => Err(Problem::already_stored()),
                Ok(false) => Ok(()),
                Err(error) => Err(failed(&error)),
            }
        }
    };
    is_stored(api).await?;
    // One upload is read and checked at a time: that bounds the memory.
    let _permit = tokio::time::timeout(api.timings.upload_wait, api.upload_gate.acquire())
        .await
        .map_err(|_| Problem::busy())?
        .map_err(|_| Problem::internal())?;
    is_stored(api).await?;
    // 5. The body, within the cap, then 5 to 8 in the service.
    let gzip = tokio::time::timeout(
        api.timings.body_timeout,
        read_body(body, length, MAX_COMPRESSED_BYTES),
    )
    .await
    .map_err(|_| Problem::timeout())??;
    check_digest(headers, &gzip)?;
    let service = api.service.clone();
    let teacher = teacher.id;
    match blocking(move || service.store(teacher, key, &gzip)).await? {
        Ok(stored) => Ok(stored),
        Err(UploadError::AlreadyStored) => Err(Problem::already_stored()),
        Err(UploadError::Invalid(error)) => Err(Problem::invalid_document(&error)),
        Err(UploadError::KeyMismatch) => Err(Problem::key_mismatch()),
        Err(UploadError::QuotaExceeded) => Err(Problem::quota_exceeded()),
        Err(UploadError::Failed(error)) => Err(failed(&error)),
    }
}
