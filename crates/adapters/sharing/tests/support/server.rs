//! A small colleagues' server, in-process, as ADR 0033 (section 6) describes it: `GET /`,
//! `GET /robots.txt`, `GET /v1/status`, `HEAD`, `GET` and `PUT` of `/v1/analyses/{key}` (the
//! first upload winning with `If-None-Match: *`), the list of the community library, bearer
//! access keys and problem details. Analyses live in memory. Faults can be planted.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use choreography::{AnalysisKey, CommunitySearch, Sha256Digest, VideoTitle};
use serde_json::json;
use sharing::AccessKey;
use storage::{MAX_COMPRESSED_BYTES, decode_analysis};

/// One stored analysis and what the list shows of it.
#[derive(Clone)]
struct Stored {
    bytes: Vec<u8>,
    profile: Option<String>,
    source: String,
    title: String,
    duration_secs: f64,
    shared_on: &'static str,
    downloads: u64,
    order: u64,
}

/// What the server answers with instead of what it should.
#[derive(Clone, Default)]
pub struct Faults {
    /// Every `/v1` request answered with this status and a problem.
    pub status: Option<u16>,
    /// Every `PUT` answered with this status and a problem, after the checks of its headers.
    pub put_status: Option<u16>,
    /// `HEAD` always answers `404`, as when another teacher uploads meanwhile.
    pub head_misses: bool,
    /// The `ETag` of every analysis is another digest.
    pub wrong_etag: bool,
}

#[derive(Default)]
struct State {
    keys: BTreeMap<String, String>,
    analyses: BTreeMap<String, Stored>,
    faults: Faults,
    next_order: u64,
}

/// The server, listening on `127.0.0.1` until dropped.
pub struct TestServer {
    base: String,
    state: Arc<Mutex<State>>,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    accepted: Arc<AtomicUsize>,
    thread: Option<JoinHandle<()>>,
}

impl TestServer {
    /// A server that knows `key`, labelled `label`.
    pub fn start(key: &AccessKey, label: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        state
            .lock()
            .unwrap()
            .keys
            .insert(key.header_value().replace('-', ""), label.to_owned());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let accepted = Arc::new(AtomicUsize::new(0));
        let thread = {
            let (state, requests, stop, accepted) = (
                state.clone(),
                requests.clone(),
                stop.clone(),
                accepted.clone(),
            );
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    accepted.fetch_add(1, Ordering::SeqCst);
                    let (state, requests) = (state.clone(), requests.clone());
                    thread::spawn(move || serve(stream, &state, &requests));
                }
            })
        };
        Self {
            base,
            state,
            requests,
            stop,
            accepted,
            thread: Some(thread),
        }
    }

    /// `http://127.0.0.1:<port>`.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// The requests so far, as `METHOD path`.
    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }

    /// Plants `faults`.
    pub fn set_faults(&self, faults: Faults) {
        self.state.lock().unwrap().faults = faults;
    }

    /// Stores `bytes` under `key` as they are, without any check: a damaged or foreign analysis.
    pub fn plant(&self, key: AnalysisKey, bytes: Vec<u8>) {
        let mut state = self.state.lock().unwrap();
        state.next_order += 1;
        let order = state.next_order;
        state.analyses.insert(
            key.to_string(),
            Stored {
                bytes,
                profile: None,
                source: String::new(),
                title: String::new(),
                duration_secs: 0.0,
                shared_on: "2026-12-12",
                downloads: 0,
                order,
            },
        );
    }

    /// The bytes stored under `key`.
    pub fn stored(&self, key: AnalysisKey) -> Option<Vec<u8>> {
        self.state
            .lock()
            .unwrap()
            .analyses
            .get(&key.to_string())
            .map(|stored| stored.bytes.clone())
    }

    /// How many times `key` was downloaded.
    pub fn downloads(&self, key: AnalysisKey) -> u64 {
        self.state
            .lock()
            .unwrap()
            .analyses
            .get(&key.to_string())
            .map_or(0, |stored| stored.downloads)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A request, as far as the server reads it.
struct Request {
    method: String,
    path: String,
    query: BTreeMap<String, String>,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

/// An answer.
struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answer {
    fn new(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_owned(), value.into()));
        self
    }

    fn json(status: u16, value: &serde_json::Value) -> Self {
        Self {
            body: serde_json::to_vec(value).unwrap(),
            ..Self::new(status)
        }
        .with("Content-Type", "application/json")
    }

    fn problem(status: u16, code: &str) -> Self {
        let value = json!({ "type": "about:blank", "title": code, "status": status, "code": code });
        Self {
            body: serde_json::to_vec(&value).unwrap(),
            ..Self::new(status)
        }
        .with("Content-Type", "application/problem+json")
    }
}

fn serve(mut stream: TcpStream, state: &Mutex<State>, requests: &Mutex<Vec<String>>) {
    let Some(request) = read_request(&stream) else {
        return;
    };
    requests
        .lock()
        .unwrap()
        .push(format!("{} {}", request.method, request.path));
    let head = request.method == "HEAD";
    let answer = route(&request, state);
    let mut out = format!("HTTP/1.1 {} X\r\n", answer.status);
    out.push_str("Cache-Control: no-store\r\nX-Robots-Tag: noindex\r\nConnection: close\r\n");
    let mut has_length = false;
    for (name, value) in &answer.headers {
        has_length |= name.eq_ignore_ascii_case("content-length");
        let _ = write!(out, "{name}: {value}\r\n");
    }
    if !has_length {
        let _ = write!(out, "Content-Length: {}\r\n", answer.body.len());
    }
    out.push_str("\r\n");
    let _ = stream.write_all(out.as_bytes());
    if !head {
        let _ = stream.write_all(&answer.body);
    }
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Both);
}

fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let mut headers = BTreeMap::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':')?;
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
    }
    let length: usize = headers
        .get("content-length")
        .and_then(|length| length.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; length.min(MAX_COMPRESSED_BYTES + 1)];
    reader.read_exact(&mut body).ok()?;
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let query = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| (name.to_owned(), decode_query(value)))
        .collect();
    Some(Request {
        method,
        path: path.to_owned(),
        query,
        headers,
        body,
    })
}

/// A query value with its `%xx` and `+` decoded.
fn decode_query(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = core::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("00");
                out.push(u8::from_str_radix(hex, 16).unwrap_or(b'?'));
                index += 3;
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn etag_of(bytes: &[u8], wrong: bool) -> String {
    let digest = if wrong {
        Sha256Digest::of(b"something else")
    } else {
        Sha256Digest::of(bytes)
    };
    format!("\"sha256-{digest}\"")
}

fn route(request: &Request, state: &Mutex<State>) -> Answer {
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => {
            return Answer {
                body: "<!doctype html><p>Incolla la riga nel gioco.</p>".into(),
                ..Answer::new(200)
            }
            .with("Content-Type", "text/html; charset=utf-8");
        }
        ("GET", "/robots.txt") => {
            return Answer {
                body: b"User-agent: *\nDisallow: /\n".to_vec(),
                ..Answer::new(200)
            }
            .with("Content-Type", "text/plain");
        }
        _ => {}
    }
    let mut state = state.lock().unwrap();
    let label = request
        .header("authorization")
        .and_then(|value| value.strip_prefix("Bearer "))
        .and_then(|key| AccessKey::parse(key).ok())
        .and_then(|key| {
            state
                .keys
                .get(&key.header_value().replace('-', ""))
                .cloned()
        });
    let Some(label) = label else {
        return Answer::problem(401, "unauthorized");
    };
    if let Some(status) = state.faults.status {
        return Answer::problem(status, "planted");
    }
    if request.path == "/v1/status" {
        return if request.method == "GET" {
            Answer::json(
                200,
                &json!({ "label": label, "server": "0.1.0", "max_compressed_bytes": 16_777_216, "max_bytes": 67_108_864 }),
            )
        } else {
            Answer::problem(405, "methodNotAllowed")
        };
    }
    if request.path == "/v1/analyses" {
        return if request.method == "GET" {
            list(request, &state)
        } else {
            Answer::problem(405, "methodNotAllowed")
        };
    }
    let Some(key) = request.path.strip_prefix("/v1/analyses/") else {
        return Answer::problem(404, "notFound");
    };
    if AnalysisKey::parse(key).is_err() {
        return Answer::problem(404, "notFound");
    }
    let wrong_etag = state.faults.wrong_etag;
    match request.method.as_str() {
        "HEAD" => match state.analyses.get(key) {
            Some(stored) if !state.faults.head_misses => Answer::new(200)
                .with("ETag", etag_of(&stored.bytes, wrong_etag))
                .with("Content-Length", stored.bytes.len().to_string()),
            _ => Answer::new(404),
        },
        "GET" => match state.analyses.get_mut(key) {
            Some(stored) => {
                stored.downloads += 1;
                Answer {
                    body: stored.bytes.clone(),
                    ..Answer::new(200)
                }
                .with("Content-Type", sharing::ANALYSIS_MEDIA_TYPE)
                .with("Content-Encoding", "gzip")
                .with("ETag", etag_of(&stored.bytes, wrong_etag))
            }
            None => Answer::problem(404, "notFound"),
        },
        "PUT" => match state.faults.put_status {
            Some(status) => Answer::problem(status, "planted"),
            None => upload(request, key, &mut state),
        },
        _ => Answer::problem(405, "methodNotAllowed"),
    }
}

/// `PUT /v1/analyses/{key}`, checked in the order of the decision (section 5).
fn upload(request: &Request, key: &str, state: &mut State) -> Answer {
    if request.header("content-type") != Some(sharing::ANALYSIS_MEDIA_TYPE)
        || request.header("content-encoding") != Some("gzip")
    {
        return Answer::problem(415, "unsupportedMediaType");
    }
    let Some(length) = request
        .header("content-length")
        .and_then(|length| length.parse::<usize>().ok())
    else {
        return Answer::problem(411, "lengthRequired");
    };
    if length > MAX_COMPRESSED_BYTES {
        return Answer::problem(413, "tooLarge");
    }
    if request.header("if-none-match") != Some("*") {
        return Answer::problem(428, "preconditionRequired");
    }
    if state.analyses.contains_key(key) {
        return Answer::problem(412, "alreadyStored");
    }
    let analysis = match decode_analysis(&request.body) {
        Ok(analysis) => analysis,
        Err(error) => {
            let status = match error.code() {
                "tooLarge" => 413,
                "malformed" => 400,
                _ => 422,
            };
            return Answer::problem(status, error.code());
        }
    };
    if analysis.key().to_string() != key {
        return Answer::problem(422, "keyMismatch");
    }
    state.next_order += 1;
    let order = state.next_order;
    state.analyses.insert(
        key.to_owned(),
        Stored {
            bytes: request.body.clone(),
            profile: Some(analysis.profile().id().to_string()),
            source: analysis.source().as_str().to_owned(),
            title: analysis.video_title().as_str().to_owned(),
            duration_secs: analysis.duration().as_secs_f64(),
            shared_on: "2026-12-12",
            downloads: 0,
            order,
        },
    );
    Answer::new(201)
        .with("ETag", etag_of(&request.body, state.faults.wrong_etag))
        .with("Location", format!("/v1/analyses/{key}"))
}

/// `GET /v1/analyses?profile=&q=&page=&per_page=`: the most recently shared first.
fn list(request: &Request, state: &State) -> Answer {
    let Some(profile) = request
        .query
        .get("profile")
        .filter(|profile| AnalysisKey::parse(profile).is_ok())
    else {
        return Answer::problem(400, "invalidProfile");
    };
    let page: u64 = request
        .query
        .get("page")
        .map_or(Some(1), |page| page.parse().ok())
        .unwrap_or(0);
    let per_page: u64 = request
        .query
        .get("per_page")
        .map_or(Some(8), |per_page| per_page.parse().ok())
        .unwrap_or(0);
    if page == 0 || !(1..=48).contains(&per_page) {
        return Answer::problem(400, "invalidPage");
    }
    let search = request.query.get("q").and_then(|q| CommunitySearch::new(q));
    let mut entries: Vec<(&String, &Stored)> = state
        .analyses
        .iter()
        .filter(|(_, stored)| stored.profile.as_ref() == Some(profile))
        .filter(|(_, stored)| {
            search.as_ref().is_none_or(|search| {
                VideoTitle::new(&stored.title).is_ok_and(|title| search.matches(&title))
            })
        })
        .collect();
    entries.sort_by(|a, b| b.1.order.cmp(&a.1.order).then(a.0.cmp(b.0)));
    let total = entries.len();
    let shown: Vec<serde_json::Value> = entries
        .into_iter()
        .skip(usize::try_from((page - 1) * per_page).unwrap())
        .take(usize::try_from(per_page).unwrap())
        .map(|(key, stored)| {
            json!({
                "key": key,
                "video_source": stored.source,
                "title": stored.title,
                "duration_secs": stored.duration_secs,
                "shared_on": stored.shared_on,
                "downloads": stored.downloads,
            })
        })
        .collect();
    Answer::json(
        200,
        &json!({ "page": page, "per_page": per_page, "total": total, "entries": shown }),
    )
}
