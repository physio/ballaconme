//! Router tests: every status of the table of ADR 0033, section 6, the validation order of
//! section 5, the rate limits, the quota, the first upload winning, hidden entries, a restart
//! and the privacy of the request log.

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use choreography::{AnalysisKey, ProfileId, Sha256Digest};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use super::{ANALYSIS_MEDIA_TYPE, Api, ApiTimings};
use crate::ports::{AnalysisIndex, KeyId};
use crate::service::DEFAULT_QUOTA_BYTES;
use crate::test_support::{
    Fixture, analysis_gzip, changed_analysis, gzip, other_analysis_gzip, record, zeros_gzip,
};

/// An answer: its status, headers and body.
struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }

    /// The problem code, after checking the problem's shape.
    fn code(&self) -> String {
        assert_eq!(
            self.headers[header::CONTENT_TYPE],
            "application/problem+json"
        );
        let problem = self.json();
        assert_eq!(problem["type"], "about:blank");
        assert_eq!(problem["status"], self.status.as_u16());
        assert!(problem["title"].is_string() && problem["detail"].is_string());
        problem["code"].as_str().unwrap().to_owned()
    }
}

/// The API over a fresh data folder, with one access key.
struct Harness {
    fixture: Fixture,
    api: Api,
    key: String,
    key_id: KeyId,
}

impl Harness {
    fn new() -> Self {
        Self::with(DEFAULT_QUOTA_BYTES, ApiTimings::default())
    }

    fn with(quota_bytes: u64, timings: ApiTimings) -> Self {
        Self::over(Fixture::with_quota(quota_bytes), timings)
    }

    fn over(fixture: Fixture, timings: ApiTimings) -> Self {
        let (key_id, key) = fixture.key("MG – Liceo X");
        let api = Api::new(fixture.service.clone(), timings);
        Self {
            fixture,
            api,
            key,
            key_id,
        }
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.api.router().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        Answer {
            status,
            headers,
            body,
        }
    }

    fn request(&self, method: &str, path: &str) -> axum::http::request::Builder {
        Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, format!("Bearer {}", self.key))
    }

    async fn get(&self, path: &str) -> Answer {
        self.send(self.request("GET", path).body(Body::empty()).unwrap())
            .await
    }

    async fn get_owned(&self, path: String) -> Answer {
        self.get(&path).await
    }

    async fn head(&self, path: &str) -> Answer {
        self.send(self.request("HEAD", path).body(Body::empty()).unwrap())
            .await
    }

    fn put_request(&self, key: &str, length: usize) -> axum::http::request::Builder {
        self.request("PUT", &format!("/v1/analyses/{key}"))
            .header(header::CONTENT_TYPE, ANALYSIS_MEDIA_TYPE)
            .header(header::CONTENT_ENCODING, "gzip")
            .header(header::CONTENT_LENGTH, length)
            .header(header::IF_NONE_MATCH, "*")
    }

    async fn put(&self, key: AnalysisKey, gzip: Vec<u8>) -> Answer {
        let request = self.put_request(&key.to_string(), gzip.len());
        self.send(request.body(Body::from(gzip)).unwrap()).await
    }

    /// Uploads the analysis of [`analysis_gzip`]: its key and bytes.
    async fn upload(&self) -> (AnalysisKey, Vec<u8>) {
        let (key, gzip) = analysis_gzip();
        assert_eq!(
            self.put(key, gzip.clone()).await.status,
            StatusCode::CREATED
        );
        (key, gzip)
    }

    fn profile() -> ProfileId {
        crate::test_support::profile().id()
    }
}

fn without_key(method: &str, path: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .body(Body::empty())
        .unwrap()
}

// --- Public routes and common headers ---

#[tokio::test]
async fn serves_the_italian_home_page_without_a_key() {
    let harness = Harness::new();
    let answer = harness.send(without_key("GET", "/")).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(
        answer.headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    let page = String::from_utf8(answer.body).unwrap();
    assert!(page.contains("lang=\"it\"") && page.contains("Server dei colleghi"));
}

#[tokio::test]
async fn serves_a_robots_file_that_disallows_everything() {
    let harness = Harness::new();
    let answer = harness.send(without_key("GET", "/robots.txt")).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body, b"User-agent: *\nDisallow: /\n");
}

#[tokio::test]
async fn every_answer_is_neither_stored_nor_indexed() {
    let harness = Harness::new();
    let answers = [
        harness.send(without_key("GET", "/")).await,
        harness.send(without_key("GET", "/v1/status")).await,
        harness.get("/v1/status").await,
        harness.get("/nowhere").await,
    ];
    for answer in answers {
        assert_eq!(answer.headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(answer.headers["x-robots-tag"], "noindex");
    }
}

#[tokio::test]
async fn answers_an_unknown_address_with_a_problem_404() {
    let harness = Harness::new();
    let answer = harness.send(without_key("GET", "/v2/status")).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(answer.code(), "notFound");
}

#[tokio::test]
async fn has_no_delete_and_no_admin_endpoint() {
    let harness = Harness::new();
    let (key, _) = harness.upload().await;
    let answer = harness
        .send(
            harness
                .request("DELETE", &format!("/v1/analyses/{key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(answer.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(answer.code(), "methodNotAllowed");
    assert!(harness.fixture.index.contains(key).unwrap());
    assert_eq!(harness.get("/v1/admin").await.status, StatusCode::NOT_FOUND);
    assert_eq!(harness.get("/v1/keys").await.status, StatusCode::NOT_FOUND);
}

// --- Authentication ---

#[tokio::test]
async fn tells_the_status_with_the_keys_label_and_the_limits() {
    let harness = Harness::new();
    let answer = harness.get("/v1/status").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(
        answer.json(),
        json!({
            "label": "MG – Liceo X",
            "server": env!("CARGO_PKG_VERSION"),
            "max_compressed_bytes": 16_777_216,
            "max_bytes": 67_108_864,
        })
    );
}

#[tokio::test]
async fn refuses_a_request_without_a_key() {
    let harness = Harness::new();
    let answer = harness.send(without_key("GET", "/v1/status")).await;
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    assert_eq!(answer.headers[header::WWW_AUTHENTICATE], "Bearer");
    assert_eq!(answer.code(), "unauthorized");
}

#[tokio::test]
async fn refuses_an_unknown_a_mistyped_or_a_non_bearer_key() {
    let harness = Harness::new();
    let unknown = crate::access_key::AccessKey::from_random([3; 26]).written();
    let mistyped = harness.key.replacen('-', "", 1).replace('A', "B");
    for authorization in [
        format!("Bearer {unknown}"),
        format!("Bearer {mistyped}x"),
        format!("Basic {}", harness.key),
        "Bearer".to_owned(),
    ] {
        let request = Request::builder()
            .uri("/v1/status")
            .header(header::AUTHORIZATION, authorization)
            .body(Body::empty())
            .unwrap();
        assert_eq!(harness.send(request).await.status, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn accepts_a_key_without_dashes_in_lower_case() {
    let harness = Harness::new();
    let request = Request::builder()
        .uri("/v1/status")
        .header(
            header::AUTHORIZATION,
            format!("bearer {}", harness.key.replace('-', "").to_lowercase()),
        )
        .body(Body::empty())
        .unwrap();
    assert_eq!(harness.send(request).await.status, StatusCode::OK);
}

#[tokio::test]
async fn refuses_a_revoked_key() {
    let harness = Harness::new();
    let (key, _) = harness.upload().await;
    harness
        .fixture
        .index
        .revoke_key(harness.key_id, crate::test_support::today())
        .unwrap();
    assert_eq!(
        harness.get("/v1/status").await.status,
        StatusCode::UNAUTHORIZED
    );
    let answer = harness.head(&format!("/v1/analyses/{key}")).await;
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
}

fn from_address(harness: &Harness, forwarded: &str, key: &str) -> Request<Body> {
    let _ = harness;
    Request::builder()
        .uri("/v1/status")
        .header("x-forwarded-for", forwarded)
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn blocks_an_address_for_a_minute_after_ten_failed_authentications() {
    let harness = Harness::new();
    let wrong = crate::access_key::AccessKey::from_random([5; 26]).written();
    for _ in 0..10 {
        let answer = harness
            .send(from_address(&harness, "198.51.100.7", &wrong))
            .await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }
    let blocked = harness
        .send(from_address(&harness, "198.51.100.7", &harness.key))
        .await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(blocked.code(), "rateLimited");
    assert_eq!(blocked.headers[header::RETRY_AFTER], "60");
    let other = harness
        .send(from_address(&harness, "198.51.100.8", &harness.key))
        .await;
    assert_eq!(other.status, StatusCode::OK);
    harness.fixture.clock.advance(60);
    let later = harness
        .send(from_address(&harness, "198.51.100.7", &harness.key))
        .await;
    assert_eq!(later.status, StatusCode::OK);
}

#[tokio::test]
async fn counts_failures_against_the_address_the_proxy_saw() {
    let harness = Harness::new();
    for client in 0..10 {
        let forwarded = format!("10.0.0.{client}, 198.51.100.9");
        harness
            .send(from_address(&harness, &forwarded, "nope"))
            .await;
    }
    let answer = harness
        .send(from_address(&harness, "198.51.100.9", &harness.key))
        .await;
    assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn forgets_the_addresses_of_failed_authentications() {
    let harness = Harness::new();
    harness
        .send(from_address(&harness, "198.51.100.7", "nope"))
        .await;
    assert_eq!(harness.api.held_addresses(), 1);
    harness.fixture.clock.advance(60);
    harness.api.forget_old_addresses();
    assert_eq!(harness.api.held_addresses(), 0);
}

// --- Uploads ---

#[tokio::test]
async fn stores_an_upload_with_201_its_etag_and_location() {
    let harness = Harness::new();
    let (key, gzip) = analysis_gzip();
    let answer = harness.put(key, gzip.clone()).await;
    assert_eq!(answer.status, StatusCode::CREATED);
    assert_eq!(
        answer.headers[header::ETAG],
        format!("\"sha256-{}\"", Sha256Digest::of(&gzip)).as_str()
    );
    assert_eq!(
        answer.headers[header::LOCATION],
        format!("/v1/analyses/{key}").as_str()
    );
    let record = harness.fixture.index.analysis(key).unwrap().unwrap();
    assert_eq!(record.uploaded_by, harness.key_id);
}

#[tokio::test]
async fn the_first_upload_wins_and_a_repeat_gets_412() {
    let harness = Harness::new();
    let (key, gzip) = harness.upload().await;
    let answer = harness.put(key, gzip).await;
    assert_eq!(answer.status, StatusCode::PRECONDITION_FAILED);
    assert_eq!(answer.code(), "alreadyStored");
}

#[tokio::test]
async fn answers_412_before_reading_the_body() {
    let harness = Harness::new();
    let (key, _) = harness.upload().await;
    let garbage = b"not even gzip".to_vec();
    let answer = harness.put(key, garbage).await;
    assert_eq!(answer.status, StatusCode::PRECONDITION_FAILED);
}

#[tokio::test]
async fn a_hidden_analysis_cannot_be_uploaded_again() {
    let harness = Harness::new();
    let (key, gzip) = harness.upload().await;
    harness.fixture.index.set_hidden(key, true).unwrap();
    assert_eq!(
        harness.put(key, gzip).await.status,
        StatusCode::PRECONDITION_FAILED
    );
}

#[tokio::test]
async fn refuses_an_address_that_is_no_analysis_key_with_404() {
    let harness = Harness::new();
    let (key, gzip) = analysis_gzip();
    for address in [
        key.to_string().to_uppercase(),
        key.to_string()[..63].to_owned(),
        "status".to_owned(),
    ] {
        let request = harness.put_request(&address, gzip.len());
        let answer = harness
            .send(request.body(Body::from(gzip.clone())).unwrap())
            .await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{address}");
        assert_eq!(answer.code(), "notFound");
    }
}

#[tokio::test]
async fn refuses_another_media_type_or_encoding_with_415() {
    let harness = Harness::new();
    let (key, gzip) = analysis_gzip();
    let path = format!("/v1/analyses/{key}");
    let cases = [
        (Some("application/json"), Some("gzip")),
        (None, Some("gzip")),
        (Some(ANALYSIS_MEDIA_TYPE), Some("identity")),
        (Some(ANALYSIS_MEDIA_TYPE), None),
    ];
    for (content_type, encoding) in cases {
        let mut request = harness
            .request("PUT", &path)
            .header(header::CONTENT_LENGTH, gzip.len());
        if let Some(content_type) = content_type {
            request = request.header(header::CONTENT_TYPE, content_type);
        }
        if let Some(encoding) = encoding {
            request = request.header(header::CONTENT_ENCODING, encoding);
        }
        let answer = harness
            .send(request.body(Body::from(gzip.clone())).unwrap())
            .await;
        assert_eq!(answer.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(answer.code(), "unsupportedMediaType");
    }
}

#[tokio::test]
async fn accepts_the_media_type_with_a_parameter_and_any_case() {
    let harness = Harness::new();
    let (key, gzip) = analysis_gzip();
    let request = harness
        .request("PUT", &format!("/v1/analyses/{key}"))
        .header(
            header::CONTENT_TYPE,
            "Application/Vnd.Ballaconme.Analysis+JSON; charset=utf-8",
        )
        .header(header::CONTENT_ENCODING, "GZIP")
        .header(header::CONTENT_LENGTH, gzip.len());
    let answer = harness.send(request.body(Body::from(gzip)).unwrap()).await;
    assert_eq!(answer.status, StatusCode::CREATED);
}

#[tokio::test]
async fn requires_a_content_length_with_411() {
    let harness = Harness::new();
    let (key, gzip) = analysis_gzip();
    let request = harness
        .request("PUT", &format!("/v1/analyses/{key}"))
        .header(header::CONTENT_TYPE, ANALYSIS_MEDIA_TYPE)
        .header(header::CONTENT_ENCODING, "gzip");
    let answer = harness.send(request.body(Body::from(gzip)).unwrap()).await;
    assert_eq!(answer.status, StatusCode::LENGTH_REQUIRED);
    assert_eq!(answer.code(), "lengthRequired");
}

#[tokio::test]
async fn refuses_a_declared_length_over_16_mib_with_413() {
    let harness = Harness::new();
    let (key, _) = analysis_gzip();
    let request = harness
        .request("PUT", &format!("/v1/analyses/{key}"))
        .header(header::CONTENT_TYPE, ANALYSIS_MEDIA_TYPE)
        .header(header::CONTENT_ENCODING, "gzip")
        .header(header::CONTENT_LENGTH, 16 * 1024 * 1024 + 1);
    let answer = harness.send(request.body(Body::empty()).unwrap()).await;
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(answer.code(), "tooLarge");
}

#[tokio::test]
async fn accepts_a_declared_length_of_exactly_16_mib_and_reads_it() {
    let harness = Harness::new();
    let (key, _) = analysis_gzip();
    let body = vec![0; 16 * 1024 * 1024];
    let answer = harness.put(key, body).await;
    // Read whole, then refused as no gzip: the cap let it in.
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert_eq!(answer.code(), "malformed");
}

#[tokio::test]
async fn cuts_a_body_longer_than_16_mib_while_streaming_it() {
    let harness = Harness::new();
    let (key, _) = analysis_gzip();
    let request = harness.put_request(&key.to_string(), 100);
    let body = Body::from(vec![0; 16 * 1024 * 1024 + 1]);
    let answer = harness.send(request.body(body).unwrap()).await;
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn refuses_a_body_shorter_than_its_length_with_400() {
    let harness = Harness::new();
    let (key, gzip) = analysis_gzip();
    let request = harness.put_request(&key.to_string(), gzip.len() + 10);
    let answer = harness.send(request.body(Body::from(gzip)).unwrap()).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert_eq!(answer.code(), "malformed");
}

#[tokio::test]
async fn cuts_a_decompression_bomb_short_with_413() {
    let harness = Harness::new();
    let (key, _) = analysis_gzip();
    let bomb = zeros_gzip(64 * 1024 * 1024 + 1);
    assert!(bomb.len() < 1024 * 1024);
    let answer = harness.put(key, bomb).await;
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(answer.code(), "tooLarge");
    assert!(!harness.fixture.index.contains(key).unwrap());
}

#[tokio::test]
async fn refuses_bytes_that_are_no_gzip_or_no_document_with_400() {
    let harness = Harness::new();
    let (key, _) = analysis_gzip();
    for body in [
        b"plain text".to_vec(),
        gzip(b"[1, 2, 3]"),
        gzip(b"{\"analysis_format\": 1}"),
    ] {
        let answer = harness.put(key, body).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert_eq!(answer.code(), "malformed");
    }
}

/// Uploads the document of [`analysis_gzip`] changed by `change` at the key of
/// [`analysis_gzip`]: its status and problem code.
async fn upload_changed(change: impl FnOnce(&mut Value)) -> (StatusCode, String) {
    let harness = Harness::new();
    let (key, _) = analysis_gzip();
    let answer = harness.put(key, changed_analysis(change)).await;
    let code = answer.code();
    assert!(!harness.fixture.index.contains(key).unwrap());
    (answer.status, code)
}

#[tokio::test]
async fn refuses_an_unknown_analysis_format_with_422() {
    let refused = upload_changed(|document| document["analysis_format"] = json!(2)).await;
    assert_eq!(
        refused,
        (StatusCode::UNPROCESSABLE_ENTITY, "unsupportedFormat".into())
    );
}

#[tokio::test]
async fn refuses_an_unknown_cast_format_with_422() {
    let refused = upload_changed(|document| {
        document["profile"]["cast_format"] = json!(3);
        document["cast"]["format_version"] = json!(3);
    })
    .await;
    assert_eq!(
        refused,
        (StatusCode::UNPROCESSABLE_ENTITY, "unsupportedFormat".into())
    );
}

#[tokio::test]
async fn refuses_a_document_whose_key_is_not_its_profiles_and_videos() {
    let refused = upload_changed(|document| document["key"] = json!("0".repeat(64))).await;
    assert_eq!(
        refused,
        (StatusCode::UNPROCESSABLE_ENTITY, "keyMismatch".into())
    );
}

#[tokio::test]
async fn refuses_a_valid_document_uploaded_at_another_key_with_422() {
    let harness = Harness::new();
    let (key, _) = analysis_gzip();
    let (_, other) = other_analysis_gzip();
    let answer = harness.put(key, other).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer.code(), "keyMismatch");
}

#[tokio::test]
async fn refuses_a_video_that_is_not_on_youtube_with_422() {
    let refused = upload_changed(|document| {
        document["video_source"] = json!("url:https://example.org/dance.mp4");
        document["cast"]["video_source"] = json!("url:https://example.org/dance.mp4");
    })
    .await;
    assert_eq!(
        refused,
        (StatusCode::UNPROCESSABLE_ENTITY, "notShareable".into())
    );
}

#[tokio::test]
async fn refuses_a_choice_of_the_teacher_with_422() {
    let refused =
        upload_changed(|document| document["cast"]["reference_mirroring"] = json!("mirrored"))
            .await;
    assert_eq!(
        refused,
        (StatusCode::UNPROCESSABLE_ENTITY, "teacherChoices".into())
    );
}

#[tokio::test]
async fn refuses_a_title_that_is_not_one_trimmed_line_with_422() {
    for title in ["", " Kids group dance", "Kids\ngroup dance"] {
        let refused = upload_changed(|document| document["video_title"] = json!(title)).await;
        assert_eq!(
            refused,
            (StatusCode::UNPROCESSABLE_ENTITY, "invalidTitle".into()),
            "{title:?}"
        );
    }
}

#[tokio::test]
async fn refuses_a_cast_that_breaks_its_invariants_with_422() {
    let refused =
        upload_changed(|document| document["cast"]["timeline_ns"] = json!([300, 100, 200])).await;
    assert_eq!(
        refused,
        (StatusCode::UNPROCESSABLE_ENTITY, "invalidCast".into())
    );
}

#[tokio::test]
async fn refuses_a_video_longer_than_two_hours_with_422() {
    let three_hours: u64 = 3 * 3600 * 1_000_000_000;
    let refused = upload_changed(|document| {
        document["cast"]["video"]["duration_ns"] = json!(three_hours);
    })
    .await;
    assert_eq!(
        refused,
        (StatusCode::UNPROCESSABLE_ENTITY, "invalidCast".into())
    );
}

#[tokio::test]
async fn refuses_an_upload_beyond_the_quota_with_507() {
    let (key, gzip) = analysis_gzip();
    let harness = Harness::with(gzip.len() as u64 - 1, ApiTimings::default());
    let answer = harness.put(key, gzip).await;
    assert_eq!(answer.status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(answer.code(), "quotaExceeded");
}

#[tokio::test]
async fn refuses_the_21st_upload_of_an_hour_with_429_before_anything_else() {
    let harness = Harness::new();
    let (_, gzip) = analysis_gzip();
    for _ in 0..20 {
        let request = harness.put_request("nope", gzip.len());
        let answer = harness.send(request.body(Body::empty()).unwrap()).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
    }
    let request = harness.put_request("nope", gzip.len());
    let answer = harness.send(request.body(Body::empty()).unwrap()).await;
    assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(answer.code(), "rateLimited");
    assert!(answer.headers.contains_key(header::RETRY_AFTER));
    harness.fixture.clock.advance(3600);
    harness.upload().await;
}

fn digest_of(bytes: &[u8]) -> String {
    format!(
        "sha-256=:{}:",
        BASE64.encode(Sha256Digest::of(bytes).bytes())
    )
}

#[tokio::test]
async fn checks_the_content_digest_when_sent() {
    let harness = Harness::new();
    let (key, gzip) = analysis_gzip();
    let send = |digest: String| {
        let request = harness
            .put_request(&key.to_string(), gzip.len())
            .header("content-digest", digest);
        let body = Body::from(gzip.clone());
        harness.send(request.body(body).unwrap())
    };
    let wrong = send(digest_of(b"other bytes")).await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
    assert_eq!(wrong.code(), "digestMismatch");
    let unreadable = send("sha-256=:not base64!:".to_owned()).await;
    assert_eq!(unreadable.status, StatusCode::BAD_REQUEST);
    assert_eq!(unreadable.code(), "malformed");
    let right = send(format!("sha-512=:AAAA:, {}", digest_of(&gzip))).await;
    assert_eq!(right.status, StatusCode::CREATED);
}

#[tokio::test]
async fn ignores_a_content_digest_of_another_algorithm() {
    let harness = Harness::new();
    let (key, gzip) = analysis_gzip();
    let request = harness
        .put_request(&key.to_string(), gzip.len())
        .header("content-digest", "sha-512=:AAAA:");
    let answer = harness.send(request.body(Body::from(gzip)).unwrap()).await;
    assert_eq!(answer.status, StatusCode::CREATED);
}

#[tokio::test]
async fn lets_one_upload_in_at_a_time_and_answers_503_after_the_wait() {
    let timings = ApiTimings {
        upload_wait: core::time::Duration::from_millis(50),
        ..ApiTimings::default()
    };
    let harness = Harness::with(DEFAULT_QUOTA_BYTES, timings);
    let checking = harness
        .api
        .upload_gate
        .clone()
        .acquire_owned()
        .await
        .unwrap();
    let (key, gzip) = analysis_gzip();
    let answer = harness.put(key, gzip.clone()).await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(answer.code(), "busy");
    assert_eq!(answer.headers[header::RETRY_AFTER], "30");
    drop(checking);
    assert_eq!(harness.put(key, gzip).await.status, StatusCode::CREATED);
}

#[tokio::test]
async fn answers_408_to_a_body_that_stalls() {
    let timings = ApiTimings {
        body_timeout: core::time::Duration::from_millis(50),
        ..ApiTimings::default()
    };
    let harness = Harness::with(DEFAULT_QUOTA_BYTES, timings);
    let (key, gzip) = analysis_gzip();
    let stalled = futures_util::stream::pending::<Result<axum::body::Bytes, std::io::Error>>();
    let request = harness.put_request(&key.to_string(), gzip.len());
    let answer = harness
        .send(request.body(Body::from_stream(stalled)).unwrap())
        .await;
    assert_eq!(answer.status, StatusCode::REQUEST_TIMEOUT);
    assert_eq!(answer.code(), "timeout");
    // The gate is free again.
    harness.upload().await;
}

// --- Downloads ---

#[tokio::test]
async fn heads_a_stored_analysis_with_its_etag_and_length() {
    let harness = Harness::new();
    let (key, gzip) = harness.upload().await;
    let answer = harness.head(&format!("/v1/analyses/{key}")).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(
        answer.headers[header::ETAG],
        format!("\"sha256-{}\"", Sha256Digest::of(&gzip)).as_str()
    );
    assert_eq!(
        answer.headers[header::CONTENT_LENGTH],
        gzip.len().to_string().as_str()
    );
    assert_eq!(answer.body.len(), 0);
    let record = harness.fixture.index.analysis(key).unwrap().unwrap();
    assert_eq!(record.downloads, 0);
}

#[tokio::test]
async fn downloads_the_stored_bytes_and_counts_the_download() {
    let harness = Harness::new();
    let (key, gzip) = harness.upload().await;
    let answer = harness.get(&format!("/v1/analyses/{key}")).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body, gzip);
    assert_eq!(answer.headers[header::CONTENT_ENCODING], "gzip");
    assert_eq!(answer.headers[header::CONTENT_TYPE], ANALYSIS_MEDIA_TYPE);
    assert_eq!(
        answer.headers[header::ETAG],
        format!("\"sha256-{}\"", Sha256Digest::of(&answer.body)).as_str()
    );
    let record = harness.fixture.index.analysis(key).unwrap().unwrap();
    assert_eq!(record.downloads, 1);
}

#[tokio::test]
async fn downloads_a_file_larger_than_one_chunk_whole() {
    let harness = Harness::new();
    let (key, gzip) = harness.upload().await;
    // Replace the file behind the index's back with 200 KiB, to stream several chunks.
    let large: Vec<u8> = (0..200 * 1024_u32)
        .map(|index| u8::try_from(index % 251).unwrap())
        .collect();
    crate::ports::AnalysisStore::write(harness.fixture.files.as_ref(), key, &large).unwrap();
    let answer = harness.get(&format!("/v1/analyses/{key}")).await;
    assert_eq!(answer.body, large);
    assert_ne!(answer.body, gzip);
}

#[tokio::test]
async fn answers_404_for_a_missing_hidden_or_malformed_analysis() {
    let harness = Harness::new();
    let (key, _) = harness.upload().await;
    let (missing, _) = other_analysis_gzip();
    harness.fixture.index.set_hidden(key, true).unwrap();
    for address in [
        format!("/v1/analyses/{missing}"),
        format!("/v1/analyses/{key}"),
        format!("/v1/analyses/{}", key.to_string().to_uppercase()),
        "/v1/analyses/abc".to_owned(),
    ] {
        let got = harness.get(&address).await;
        assert_eq!(got.status, StatusCode::NOT_FOUND, "{address}");
        assert_eq!(got.code(), "notFound");
        assert_eq!(harness.head(&address).await.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(
        harness
            .fixture
            .index
            .analysis(key)
            .unwrap()
            .unwrap()
            .downloads,
        0
    );
}

#[tokio::test]
async fn refuses_the_301st_download_of_an_hour_with_429() {
    let harness = Harness::new();
    let (missing, _) = analysis_gzip();
    for _ in 0..300 {
        let answer = harness.get(&format!("/v1/analyses/{missing}")).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
    }
    let answer = harness.get(&format!("/v1/analyses/{missing}")).await;
    assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS);
    // HEAD is not counted.
    assert_eq!(
        harness
            .head(&format!("/v1/analyses/{missing}"))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

// --- The community library ---

#[tokio::test]
async fn lists_a_page_of_the_community_library_of_a_profile() {
    let harness = Harness::new();
    let (key, _) = harness.upload().await;
    harness.get(&format!("/v1/analyses/{key}")).await;
    let answer = harness
        .get(&format!("/v1/analyses?profile={}", Harness::profile()))
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(
        answer.json(),
        json!({
            "page": 1, "per_page": 8, "total": 1,
            "entries": [{
                "key": key.to_string(),
                "video_source": "youtube:cK-nxKOJUY8",
                "title": "Kids group dance",
                "duration_secs": 2.0,
                "shared_on": "2026-12-29",
                "downloads": 1,
            }]
        })
    );
}

/// Adds `count` analyses of the test profile to the index, numbered from 1, titled
/// "Dance <n>", each shared a day after the one before.
fn add_records(harness: &Harness, count: u8) {
    let profile = Harness::profile();
    for number in 1..=count {
        let mut record = record(number, harness.key_id, &format!("Dance {number}"));
        record.profile = profile;
        record.shared_on = choreography::ShareDate::new(2026, 11, number).unwrap();
        harness.fixture.index.insert(&record).unwrap();
    }
}

fn titles(answer: &Answer) -> Vec<String> {
    answer.json()["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["title"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn pages_through_the_library_the_most_recently_shared_first() {
    let harness = Harness::new();
    add_records(&harness, 10);
    let page = |number: u32| {
        harness.get_owned(format!(
            "/v1/analyses?profile={}&page={number}&per_page=4",
            Harness::profile()
        ))
    };
    let first = page(1).await;
    assert_eq!(first.json()["total"], 10);
    assert_eq!(first.json()["per_page"], 4);
    assert_eq!(
        titles(&first),
        ["Dance 10", "Dance 9", "Dance 8", "Dance 7"]
    );
    assert_eq!(titles(&page(3).await), ["Dance 2", "Dance 1"]);
    let past = page(4).await;
    assert_eq!(past.status, StatusCode::OK);
    assert_eq!(titles(&past).len(), 0);
    assert_eq!(past.json()["total"], 10);
}

#[tokio::test]
async fn searches_titles_without_case_or_accents() {
    let harness = Harness::new();
    add_records(&harness, 3);
    harness.upload().await;
    let search =
        |q: &str| harness.get_owned(format!("/v1/analyses?profile={}&q={q}", Harness::profile()));
    assert_eq!(titles(&search("KIDS").await), ["Kids group dance"]);
    assert_eq!(titles(&search("d%C3%A0nce%202").await), ["Dance 2"]);
    assert_eq!(titles(&search("tango").await).len(), 0);
    // One character searches for nothing: everything is listed.
    assert_eq!(search("k").await.json()["total"], 4);
}

#[tokio::test]
async fn never_lists_hidden_entries_or_those_of_other_profiles() {
    let harness = Harness::new();
    add_records(&harness, 2);
    let mut other = record(9, harness.key_id, "Other profile");
    other.profile = ProfileId::parse(&"e".repeat(64)).unwrap();
    harness.fixture.index.insert(&other).unwrap();
    let hidden = record(1, harness.key_id, "x").key;
    harness.fixture.index.set_hidden(hidden, true).unwrap();
    let answer = harness
        .get(&format!("/v1/analyses?profile={}", Harness::profile()))
        .await;
    assert_eq!(titles(&answer), ["Dance 2"]);
    assert_eq!(answer.json()["total"], 1);
}

#[tokio::test]
async fn refuses_a_list_without_a_valid_profile_or_page_with_400() {
    let harness = Harness::new();
    let profile = Harness::profile();
    for query in [
        String::new(),
        "?profile=abc".to_owned(),
        format!("?profile={}", profile.to_string().to_uppercase()),
        format!("?profile={profile}&page=0"),
        format!("?profile={profile}&page=x"),
        format!("?profile={profile}&per_page=0"),
        format!("?profile={profile}&per_page=49"),
        format!("?profile={profile}&per_page=-1"),
    ] {
        let answer = harness.get(&format!("/v1/analyses{query}")).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(answer.code(), "invalidQuery");
    }
    let widest = harness
        .get(&format!("/v1/analyses?profile={profile}&per_page=48"))
        .await;
    assert_eq!(widest.status, StatusCode::OK);
}

#[tokio::test]
async fn refuses_the_601st_list_page_of_an_hour_with_429() {
    let harness = Harness::new();
    let path = format!("/v1/analyses?profile={}", Harness::profile());
    for _ in 0..600 {
        assert_eq!(harness.get(&path).await.status, StatusCode::OK);
    }
    assert_eq!(
        harness.get(&path).await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
}

// --- A restart ---

#[tokio::test]
async fn keeps_keys_analyses_and_downloads_after_a_restart() {
    let harness = Harness::new();
    let (key, gzip) = harness.upload().await;
    harness.get(&format!("/v1/analyses/{key}")).await;
    let access_key = harness.key.clone();
    let Harness { fixture, api, .. } = harness;
    drop(api);
    let Fixture { folder, .. } = fixture;
    let restarted = Fixture::in_folder(folder, DEFAULT_QUOTA_BYTES);
    restarted.service.recover().unwrap();
    let api = Api::new(restarted.service.clone(), ApiTimings::default());
    let request = Request::builder()
        .uri(format!("/v1/analyses/{key}"))
        .header(header::AUTHORIZATION, format!("Bearer {access_key}"))
        .body(Body::empty())
        .unwrap();
    let response = api.router().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body.as_ref(), gzip.as_slice());
    assert_eq!(restarted.index.analysis(key).unwrap().unwrap().downloads, 2);
}

// --- The request log ---

/// A writer into a shared buffer, to capture the log.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// The log of every test of this process. A global subscriber, since a scoped one misses the
/// events of callsites that tests running in parallel registered first.
fn captured_log() -> &'static Captured {
    static LOG: std::sync::OnceLock<Captured> = std::sync::OnceLock::new();
    LOG.get_or_init(|| {
        let captured = Captured::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(captured.clone())
            .with_max_level(tracing::Level::TRACE)
            .finish();
        tracing::subscriber::set_global_default(subscriber).unwrap();
        captured
    })
}

#[tokio::test]
async fn logs_no_address_key_label_title_or_video() {
    let captured = captured_log();

    let harness = Harness::new();
    let (key, gzip) = analysis_gzip();
    let wrong = crate::access_key::AccessKey::from_random([9; 26]).written();
    harness.get("/v1/status").await;
    harness
        .send(from_address(&harness, "203.0.113.77", &wrong))
        .await;
    harness
        .send(from_address(&harness, "203.0.113.77", &harness.key))
        .await;
    harness
        .put(
            key,
            changed_analysis(|document| document["video_title"] = json!(" Kids group dance")),
        )
        .await;
    harness.put(key, gzip.clone()).await;
    harness.put(key, gzip).await;
    harness.head(&format!("/v1/analyses/{key}")).await;
    harness.get(&format!("/v1/analyses/{key}")).await;
    harness
        .get(&format!(
            "/v1/analyses?profile={}&q=Kids",
            Harness::profile()
        ))
        .await;
    harness.get("/v1/analyses/not-a-key").await;
    harness.send(without_key("GET", "/")).await;

    let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("route=/v1/analyses/{key}"), "{log}");
    assert!(
        log.contains("status=201") && log.contains("status=412"),
        "{log}"
    );
    assert!(
        log.contains("code=invalidTitle") && log.contains("code=unauthorized"),
        "{log}"
    );
    let canonical = harness.key.replace('-', "");
    for secret in [
        harness.key.as_str(),
        canonical.as_str(),
        &canonical[3..15],
        wrong.as_str(),
        "203.0.113.77",
        "MG",
        "Liceo",
        "Kids",
        "cK-nxKOJUY8",
        &key.to_string(),
        &key.to_string()[..16],
        "not-a-key",
        &Harness::profile().to_string()[..16],
    ] {
        assert!(!log.contains(secret), "the log holds {secret:?}:\n{log}");
    }
}
