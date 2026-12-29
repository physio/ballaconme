//! The community library, as the library grid's *Dai colleghi* tab shows it (ADR 0033): one page
//! of the dances colleagues already studied, and the picture youtube.com published for each.
//! Never who shared a dance.

use choreography::{CommunityLibrary, CommunityQuery, VideoSourceId};
use serde::{Deserialize, Serialize};

use super::{ErrorCode, IpcError};

/// The longest search the UI may send, in characters: the search itself is cut to 100.
pub const MAX_SEARCH_CHARS: usize = 1000;

/// `list_community_dances`: one page of the community library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListCommunityDancesRequest {
    /// The page, from 1; the first one when left out.
    #[serde(default = "first_page", skip_serializing_if = "is_first_page")]
    pub page: u32,
    /// What to search the titles for, without case or accents; fewer than two characters (or
    /// none) list everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    /// The teacher asked again ("Riprova"): the server is asked even if it failed a moment ago.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub retry: bool,
}

const fn first_page() -> u32 {
    1
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes the field by reference"
)]
const fn is_first_page(page: &u32) -> bool {
    *page == 1
}

impl ListCommunityDancesRequest {
    /// The query of the request: its page of 8 entries (the 4 × 2 grid), searching for its
    /// search.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` for page 0 or a search longer than [`MAX_SEARCH_CHARS`].
    pub fn query(&self) -> Result<CommunityQuery, IpcError> {
        let query = CommunityQuery::new(self.page, CommunityQuery::DEFAULT_PER_PAGE)
            .map_err(|error| IpcError::new(ErrorCode::InvalidRequest, error.to_string()))?;
        let search = self.search.as_deref().unwrap_or("");
        if search.chars().count() > MAX_SEARCH_CHARS {
            return Err(IpcError::new(
                ErrorCode::InvalidRequest,
                format!("a search holds at most {MAX_SEARCH_CHARS} characters"),
            ));
        }
        Ok(query.with_search(search))
    }
}

/// `load_community_thumbnail`: the picture youtube.com published for a dance of the community
/// library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LoadCommunityThumbnailRequest {
    /// The `videoSourceId` of an entry of the community library: a `youtube:` id.
    pub video_source_id: String,
}

impl LoadCommunityThumbnailRequest {
    /// The video source id of the request, a youtube.com video's.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` when it is not a video source id, or not a youtube.com video's:
    /// only those are in the community library.
    pub fn video_source_id(&self) -> Result<VideoSourceId, IpcError> {
        let source = VideoSourceId::parse(&self.video_source_id)
            .map_err(|error| IpcError::new(ErrorCode::InvalidRequest, error.to_string()))?;
        if source.is_youtube() {
            Ok(source)
        } else {
            Err(IpcError::new(
                ErrorCode::InvalidRequest,
                "only youtube.com videos are in the community library",
            ))
        }
    }
}

/// One dance of the community library: what a tile and the facts band show. Never who shared
/// it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommunityDanceDto {
    /// The analysis key, 64 hexadecimal digits.
    pub key: String,
    /// The video source id, a `youtube:` one.
    pub video_source_id: String,
    /// An address to prepare the video from.
    pub video_url: String,
    /// The video title.
    pub title: String,
    /// How long the video lasts, in seconds.
    pub duration_secs: f64,
    /// The day the analysis was first shared, `YYYY-MM-DD` (UTC).
    pub shared_on: String,
    /// How many times it was downloaded.
    pub downloads: u64,
    /// Whether the video is already in this computer's choreography library ("Già tuo").
    pub in_library: bool,
}

/// `list_community_dances`: a page of the community library, or why there is none.
///
/// On the wire: `{ "type": "page", "page", "perPage", "total", "pageCount", "entries" }`, or
/// `{ "type": "notConnected" }`, `{ "type": "unreachable" }`, `{ "type": "keyRefused" }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum CommunityDancesDto {
    /// One page of the community library.
    Page {
        /// The page, from 1.
        page: u32,
        /// How many entries a page holds at most.
        per_page: u32,
        /// How many entries there are in all, on every page.
        total: u64,
        /// How many pages the entries fill, at least 1.
        page_count: u64,
        /// The entries, the most recently shared first.
        entries: Vec<CommunityDanceDto>,
    },
    /// This computer has no colleagues' server: the library shows no tabs.
    NotConnected,
    /// The server cannot be reached now (or failed a moment ago, or answered nonsense).
    Unreachable,
    /// The server refuses this computer's access key.
    KeyRefused,
}

impl From<&CommunityLibrary> for CommunityDancesDto {
    fn from(library: &CommunityLibrary) -> Self {
        let page = library.page();
        Self::Page {
            page: page.page(),
            per_page: page.per_page(),
            total: page.total(),
            page_count: page.page_count(),
            entries: library
                .entries()
                .map(|(entry, in_library)| CommunityDanceDto {
                    key: entry.key().to_string(),
                    video_source_id: entry.source().as_str().to_owned(),
                    video_url: entry.video_url().as_str().to_owned(),
                    title: entry.title().as_str().to_owned(),
                    duration_secs: entry.duration().as_secs_f64(),
                    shared_on: entry.shared_on().to_string(),
                    downloads: entry.downloads(),
                    in_library,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn request(value: serde_json::Value) -> Result<ListCommunityDancesRequest, serde_json::Error> {
        serde_json::from_value(value)
    }

    #[test]
    fn asks_for_the_first_page_of_eight_searching_nothing_by_default() {
        let query = request(json!({})).unwrap().query().unwrap();
        assert_eq!(query, CommunityQuery::first_page());
        assert_eq!(query.per_page(), 8);
    }

    #[test]
    fn asks_for_the_page_and_search_given() {
        let asked = request(json!({ "page": 3, "search": "  Kìds ", "retry": true })).unwrap();
        assert!(asked.retry);
        let query = asked.query().unwrap();
        assert_eq!(query.page(), 3);
        assert_eq!(query.search().unwrap().as_str(), "kids");
    }

    #[test]
    fn searches_nothing_for_one_character() {
        let query = request(json!({ "search": "k" })).unwrap().query().unwrap();
        assert_eq!(query.search(), None);
    }

    #[test]
    fn refuses_page_zero_and_an_overlong_search() {
        let zero = request(json!({ "page": 0 })).unwrap().query().unwrap_err();
        assert_eq!(zero.code, ErrorCode::InvalidRequest);
        let long = "a".repeat(MAX_SEARCH_CHARS + 1);
        let error = request(json!({ "search": long }))
            .unwrap()
            .query()
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidRequest);
        let longest = "a".repeat(MAX_SEARCH_CHARS);
        assert!(
            request(json!({ "search": longest }))
                .unwrap()
                .query()
                .is_ok()
        );
    }

    #[test]
    fn refuses_a_malformed_request() {
        assert!(request(json!({ "page": -1 })).is_err());
        assert!(request(json!({ "page": "2" })).is_err());
        assert!(request(json!({ "profile": "x" })).is_err());
        assert!(request(json!({ "retry": "yes" })).is_err());
    }

    #[test]
    fn reads_a_youtube_video_source_id_only() {
        let thumbnail = |id: &str| {
            LoadCommunityThumbnailRequest {
                video_source_id: id.into(),
            }
            .video_source_id()
        };
        assert_eq!(
            thumbnail("youtube:cK-nxKOJUY8").unwrap().as_str(),
            "youtube:cK-nxKOJUY8"
        );
        for refused in [
            "url:https://example.com/v.mp4",
            "C:/Windows",
            "",
            "youtube:short",
        ] {
            assert_eq!(
                thumbnail(refused).unwrap_err().code,
                ErrorCode::InvalidRequest,
                "{refused}"
            );
        }
    }

    #[test]
    fn tells_each_state_by_its_type() {
        for (state, wire) in [
            (CommunityDancesDto::NotConnected, "notConnected"),
            (CommunityDancesDto::Unreachable, "unreachable"),
            (CommunityDancesDto::KeyRefused, "keyRefused"),
        ] {
            assert_eq!(
                serde_json::to_value(state).unwrap(),
                json!({ "type": wire })
            );
        }
    }
}
