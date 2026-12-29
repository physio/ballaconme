//! Problem details (RFC 9457): every error of the API, with a stable `code`.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use storage::AnalysisDocumentError;

use crate::limits::RetryAfter;

/// The media type of problem details.
pub const PROBLEM_MEDIA_TYPE: &str = "application/problem+json";

/// The stable code of a problem, kept on the response so that the request log can tell it
/// without its detail, which may name the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProblemCode(pub &'static str);

/// One error of the API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    status: StatusCode,
    code: &'static str,
    title: &'static str,
    detail: String,
    retry_after: Option<u64>,
}

#[derive(Serialize)]
struct ProblemBody<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    title: &'a str,
    status: u16,
    code: &'a str,
    detail: &'a str,
}

impl Problem {
    fn new(status: StatusCode, code: &'static str, title: &'static str, detail: &str) -> Self {
        Self {
            status,
            code,
            title,
            detail: detail.to_owned(),
            retry_after: None,
        }
    }

    /// The status.
    #[must_use]
    pub const fn status(&self) -> StatusCode {
        self.status
    }

    /// The stable code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }

    /// `400 malformed`: the request or its body cannot be read.
    #[must_use]
    pub fn malformed(detail: &str) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "malformed",
            "The request is malformed",
            detail,
        )
    }

    /// `400 invalidQuery`: a parameter of the list is missing or out of range.
    #[must_use]
    pub fn invalid_query(detail: &str) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "invalidQuery",
            "The query is not valid",
            detail,
        )
    }

    /// `400 digestMismatch`: the body is not the one `Content-Digest` describes.
    #[must_use]
    pub fn digest_mismatch() -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "digestMismatch",
            "The body does not match its digest",
            "the SHA-256 of the body is not the one of Content-Digest",
        )
    }

    /// `401 unauthorized`: no access key, or one the server does not accept.
    #[must_use]
    pub fn unauthorized() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "The access key is not valid",
            "send a valid access key as a bearer token",
        )
    }

    /// `404 notFound`.
    #[must_use]
    pub fn not_found() -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            "notFound",
            "Not found",
            "there is nothing at this address",
        )
    }

    /// `405 methodNotAllowed`.
    #[must_use]
    pub fn method_not_allowed() -> Self {
        Self::new(
            StatusCode::METHOD_NOT_ALLOWED,
            "methodNotAllowed",
            "Method not allowed",
            "this address does not answer this method",
        )
    }

    /// `408 timeout`: the body took too long to arrive.
    #[must_use]
    pub fn timeout() -> Self {
        Self::new(
            StatusCode::REQUEST_TIMEOUT,
            "timeout",
            "The body took too long",
            "the body did not arrive in time",
        )
    }

    /// `411 lengthRequired`.
    #[must_use]
    pub fn length_required() -> Self {
        Self::new(
            StatusCode::LENGTH_REQUIRED,
            "lengthRequired",
            "Content-Length is required",
            "send the size of the body in Content-Length",
        )
    }

    /// `412 alreadyStored`: the first upload wins.
    #[must_use]
    pub fn already_stored() -> Self {
        Self::new(
            StatusCode::PRECONDITION_FAILED,
            "alreadyStored",
            "The analysis is already stored",
            "an analysis of this key is already stored",
        )
    }

    /// `413 tooLarge`.
    #[must_use]
    pub fn too_large(detail: &str) -> Self {
        Self::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "tooLarge",
            "The analysis is too large",
            detail,
        )
    }

    /// `415 unsupportedMediaType`.
    #[must_use]
    pub fn unsupported_media_type() -> Self {
        Self::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupportedMediaType",
            "The body is not a shared analysis",
            "send Content-Type: application/vnd.ballaconme.analysis+json and \
             Content-Encoding: gzip",
        )
    }

    /// `422 keyMismatch`: the document is of another key than the address.
    #[must_use]
    pub fn key_mismatch() -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "keyMismatch",
            "The analysis is not valid",
            "the key does not match the profile and the source",
        )
    }

    /// The problem of a document that is not a valid shared analysis: `413 tooLarge`,
    /// `400 malformed`, or `422` with the code of the document error.
    #[must_use]
    pub fn invalid_document(error: &AnalysisDocumentError) -> Self {
        let detail = error.to_string();
        match error {
            AnalysisDocumentError::CompressedTooLarge(_)
            | AnalysisDocumentError::DocumentTooLarge => Self::too_large(&detail),
            AnalysisDocumentError::Malformed(_) => Self::malformed(&detail),
            _ => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                error.code(),
                "The analysis is not valid",
                &detail,
            ),
        }
    }

    /// `429 rateLimited`, with `Retry-After`.
    #[must_use]
    pub fn rate_limited(retry_after: RetryAfter) -> Self {
        Self {
            retry_after: Some(retry_after.0),
            ..Self::new(
                StatusCode::TOO_MANY_REQUESTS,
                "rateLimited",
                "Too many requests",
                "try again later",
            )
        }
    }

    /// `503 busy`, with `Retry-After: 30`: another upload is being checked.
    #[must_use]
    pub fn busy() -> Self {
        Self {
            retry_after: Some(30),
            ..Self::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "busy",
                "The server is busy",
                "another upload is being checked; try again later",
            )
        }
    }

    /// `507 quotaExceeded`.
    #[must_use]
    pub fn quota_exceeded() -> Self {
        Self::new(
            StatusCode::INSUFFICIENT_STORAGE,
            "quotaExceeded",
            "The server is full",
            "the server has no room left for analyses",
        )
    }

    /// `500 internal`. The cause is logged, never told.
    #[must_use]
    pub fn internal() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "The server failed",
            "the server failed; try again later",
        )
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let body = ProblemBody {
            kind: "about:blank",
            title: self.title,
            status: self.status.as_u16(),
            code: self.code,
            detail: &self.detail,
        };
        let json = serde_json::to_vec(&body).unwrap_or_default();
        let mut response = (
            self.status,
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static(PROBLEM_MEDIA_TYPE),
            )],
            json,
        )
            .into_response();
        if let Some(secs) = self.retry_after {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(secs));
        }
        if self.status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response.extensions_mut().insert(ProblemCode(self.code));
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_each_document_error_to_its_status_and_code() {
        let cases = [
            (
                AnalysisDocumentError::CompressedTooLarge(1),
                StatusCode::PAYLOAD_TOO_LARGE,
                "tooLarge",
            ),
            (
                AnalysisDocumentError::DocumentTooLarge,
                StatusCode::PAYLOAD_TOO_LARGE,
                "tooLarge",
            ),
            (
                AnalysisDocumentError::Malformed("x".into()),
                StatusCode::BAD_REQUEST,
                "malformed",
            ),
            (
                AnalysisDocumentError::UnsupportedFormat(2),
                StatusCode::UNPROCESSABLE_ENTITY,
                "unsupportedFormat",
            ),
            (
                AnalysisDocumentError::KeyMismatch,
                StatusCode::UNPROCESSABLE_ENTITY,
                "keyMismatch",
            ),
            (
                AnalysisDocumentError::InvalidTitle,
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalidTitle",
            ),
        ];
        for (error, status, code) in cases {
            let problem = Problem::invalid_document(&error);
            assert_eq!((problem.status(), problem.code()), (status, code));
        }
    }

    #[test]
    fn tells_when_to_retry_and_how_to_authenticate() {
        let limited = Problem::rate_limited(RetryAfter(42)).into_response();
        assert_eq!(limited.headers()[header::RETRY_AFTER], "42");
        let busy = Problem::busy().into_response();
        assert_eq!(busy.headers()[header::RETRY_AFTER], "30");
        let unauthorized = Problem::unauthorized().into_response();
        assert_eq!(unauthorized.headers()[header::WWW_AUTHENTICATE], "Bearer");
        assert_eq!(
            unauthorized.headers()[header::CONTENT_TYPE],
            PROBLEM_MEDIA_TYPE
        );
        assert_eq!(
            unauthorized.extensions().get::<ProblemCode>(),
            Some(&ProblemCode("unauthorized"))
        );
    }
}
