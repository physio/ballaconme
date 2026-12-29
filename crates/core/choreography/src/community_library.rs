//! The community library: the shared analyses of this app's analysis profile, page by page, as
//! the library grid shows them on its *Dai colleghi* tab.

use core::fmt;
use core::time::Duration;
use std::collections::BTreeSet;

use crate::{
    AnalysisKey, AnalysisProfile, NotShareable, SharedAnalyses, SharedAnalysesError,
    SharedAnalysis, VideoSourceId, VideoTitle, VideoUrl,
};

/// Why a date is not a valid [`ShareDate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareDateError {
    /// The text or the numbers are no day of the calendar between 1970 and 9999. Holds the
    /// date as given, cut to 40 characters.
    Invalid(String),
}

impl fmt::Display for ShareDateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(text) => write!(
                f,
                "{text:?} is not a day between 1970-01-01 and 9999-12-31, written YYYY-MM-DD"
            ),
        }
    }
}

impl std::error::Error for ShareDateError {}

/// The day a shared analysis was first stored on the colleagues' server, by the server's
/// calendar (UTC). A day only: no time, which would say more than the library needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShareDate {
    year: u16,
    month: u8,
    day: u8,
}

impl ShareDate {
    /// The day `day` of the month `month` (1 to 12) of `year` (1970 to 9999).
    ///
    /// # Errors
    ///
    /// Returns [`ShareDateError::Invalid`] when there is no such day, such as 2026-02-29.
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, ShareDateError> {
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let days_in_month = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        if !(1970..=9999).contains(&year) || day == 0 || day > days_in_month {
            return Err(ShareDateError::Invalid(format!(
                "{year:04}-{month:02}-{day:02}"
            )));
        }
        Ok(Self { year, month, day })
    }

    /// The day written `YYYY-MM-DD`, as [`Display`](fmt::Display) writes it.
    ///
    /// # Errors
    ///
    /// Returns [`ShareDateError::Invalid`] for any other text, or no such day.
    pub fn parse(text: &str) -> Result<Self, ShareDateError> {
        let invalid = || ShareDateError::Invalid(text.chars().take(40).collect());
        let bytes = text.as_bytes();
        if bytes.len() != 10
            || bytes[4] != b'-'
            || bytes[7] != b'-'
            || !bytes
                .iter()
                .enumerate()
                .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
        {
            return Err(invalid());
        }
        let year = text[0..4].parse().map_err(|_| invalid())?;
        let month = text[5..7].parse().map_err(|_| invalid())?;
        let day = text[8..10].parse().map_err(|_| invalid())?;
        Self::new(year, month, day).map_err(|_| invalid())
    }

    /// The year.
    #[must_use]
    pub const fn year(self) -> u16 {
        self.year
    }

    /// The month, from 1 for January.
    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    #[must_use]
    pub const fn day(self) -> u8 {
        self.day
    }
}

impl fmt::Display for ShareDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// `text` as the community library compares it when searching: in lower case, without the
/// accents of Latin letters, its whitespace runs made single spaces and the ends trimmed. The
/// colleagues' server keeps each title folded so, to search without case or accents.
#[must_use]
pub fn fold_for_search(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            word.chars()
                .flat_map(char::to_lowercase)
                .map(without_accent)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The Latin letter `c` without its accent, or `c` itself.
const fn without_accent(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

/// What the teacher searches the community library for: a part of a title, compared without
/// case or accents.
///
/// Invariants, established on construction: it is folded for search
/// ([`fold_for_search`]), at least [`MIN_CHARS`](Self::MIN_CHARS) and at most
/// [`MAX_CHARS`](Self::MAX_CHARS) characters long.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommunitySearch(String);

impl CommunitySearch {
    /// The fewest characters searched for: a shorter search lists everything.
    pub const MIN_CHARS: usize = 2;
    /// The most characters searched for: a longer search is cut.
    pub const MAX_CHARS: usize = 100;

    /// The search for `text`, folded, cut to [`MAX_CHARS`](Self::MAX_CHARS) characters, or
    /// `None` when fewer than [`MIN_CHARS`](Self::MIN_CHARS) are left: nothing to search for.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let folded: String = fold_for_search(text)
            .chars()
            .take(Self::MAX_CHARS)
            .collect();
        let folded = folded.trim_end().to_owned();
        (folded.chars().count() >= Self::MIN_CHARS).then_some(Self(folded))
    }

    /// The folded text searched for.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether `title` holds the text searched for, without case or accents.
    #[must_use]
    pub fn matches(&self, title: &VideoTitle) -> bool {
        fold_for_search(title.as_str()).contains(&self.0)
    }
}

/// Why a page of the community library cannot be asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommunityQueryError {
    /// Pages are counted from 1.
    ZeroPage,
    /// A page holds 1 to [`CommunityQuery::MAX_PER_PAGE`] entries. Holds the size asked for.
    PageSize(u32),
}

impl fmt::Display for CommunityQueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroPage => write!(f, "pages are counted from 1"),
            Self::PageSize(size) => write!(
                f,
                "a page holds 1 to {} entries, not {size}",
                CommunityQuery::MAX_PER_PAGE
            ),
        }
    }
}

impl std::error::Error for CommunityQueryError {}

/// One page of the community library to ask for: which page, how many entries a page holds, and
/// what to search for, if anything.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommunityQuery {
    page: u32,
    per_page: u32,
    search: Option<CommunitySearch>,
}

impl CommunityQuery {
    /// The entries a page holds by default: the 4 × 2 library grid.
    pub const DEFAULT_PER_PAGE: u32 = 8;
    /// The most entries a page may hold.
    pub const MAX_PER_PAGE: u32 = 48;

    /// Page `page`, counted from 1, of pages of `per_page` entries, searching for nothing.
    ///
    /// # Errors
    ///
    /// Returns [`CommunityQueryError::ZeroPage`] for page 0, and
    /// [`CommunityQueryError::PageSize`] for pages of 0 or more than
    /// [`MAX_PER_PAGE`](Self::MAX_PER_PAGE) entries.
    pub const fn new(page: u32, per_page: u32) -> Result<Self, CommunityQueryError> {
        if page == 0 {
            return Err(CommunityQueryError::ZeroPage);
        }
        if per_page == 0 || per_page > Self::MAX_PER_PAGE {
            return Err(CommunityQueryError::PageSize(per_page));
        }
        Ok(Self {
            page,
            per_page,
            search: None,
        })
    }

    /// The first page of [`DEFAULT_PER_PAGE`](Self::DEFAULT_PER_PAGE) entries, searching for
    /// nothing.
    #[must_use]
    pub const fn first_page() -> Self {
        Self {
            page: 1,
            per_page: Self::DEFAULT_PER_PAGE,
            search: None,
        }
    }

    /// The same page, searching for `text`, or for nothing when it is too short (see
    /// [`CommunitySearch::new`]).
    #[must_use]
    pub fn with_search(self, text: &str) -> Self {
        Self {
            search: CommunitySearch::new(text),
            ..self
        }
    }

    /// The next page of the same search, or this one when it is the last page there can be.
    #[must_use]
    pub fn next_page(&self) -> Self {
        Self {
            page: self.page.saturating_add(1),
            ..self.clone()
        }
    }

    /// The page, from 1.
    #[must_use]
    pub const fn page(&self) -> u32 {
        self.page
    }

    /// How many entries a page holds.
    #[must_use]
    pub const fn per_page(&self) -> u32 {
        self.per_page
    }

    /// What to search for, if anything.
    #[must_use]
    pub const fn search(&self) -> Option<&CommunitySearch> {
        self.search.as_ref()
    }

    /// How many entries come before the page.
    #[must_use]
    pub const fn offset(&self) -> u64 {
        (self.page as u64 - 1) * self.per_page as u64
    }
}

impl Default for CommunityQuery {
    fn default() -> Self {
        Self::first_page()
    }
}

/// Why a community entry is not valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommunityEntryError {
    /// The video is not a youtube.com video: no such analysis is shared.
    NotShareable(NotShareable),
    /// The video lasts longer than a shared analysis may. Holds its duration.
    TooLong(Duration),
}

impl fmt::Display for CommunityEntryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotShareable(not_shareable) => not_shareable.fmt(f),
            Self::TooLong(duration) => write!(
                f,
                "a shared video lasts at most {} s, not {} s",
                SharedAnalysis::MAX_DURATION.as_secs(),
                duration.as_secs()
            ),
        }
    }
}

impl std::error::Error for CommunityEntryError {}

/// A **community entry**: what the teacher sees of one shared analysis in the community library.
/// It never says who shared it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommunityEntry {
    key: AnalysisKey,
    source: VideoSourceId,
    title: VideoTitle,
    duration: Duration,
    shared_on: ShareDate,
    downloads: u64,
}

impl CommunityEntry {
    /// The entry of the shared analysis `key`, of the video identified by `source`, titled
    /// `title`, lasting `duration`, first stored on `shared_on` and downloaded `downloads`
    /// times.
    ///
    /// # Errors
    ///
    /// Returns [`CommunityEntryError::NotShareable`] when `source` is not a youtube.com video, and
    /// [`CommunityEntryError::TooLong`] beyond [`SharedAnalysis::MAX_DURATION`].
    pub fn new(
        key: AnalysisKey,
        source: VideoSourceId,
        title: VideoTitle,
        duration: Duration,
        shared_on: ShareDate,
        downloads: u64,
    ) -> Result<Self, CommunityEntryError> {
        if !source.is_youtube() {
            return Err(CommunityEntryError::NotShareable(NotShareable::of(source)));
        }
        if duration > SharedAnalysis::MAX_DURATION {
            return Err(CommunityEntryError::TooLong(duration));
        }
        Ok(Self {
            key,
            source,
            title,
            duration,
            shared_on,
            downloads,
        })
    }

    /// The analysis key.
    #[must_use]
    pub const fn key(&self) -> AnalysisKey {
        self.key
    }

    /// The video source id of the video.
    #[must_use]
    pub const fn source(&self) -> &VideoSourceId {
        &self.source
    }

    /// An address to prepare the video from.
    #[must_use]
    pub fn video_url(&self) -> VideoUrl {
        self.source.video_url()
    }

    /// The video title.
    #[must_use]
    pub const fn title(&self) -> &VideoTitle {
        &self.title
    }

    /// How long the video lasts.
    #[must_use]
    pub const fn duration(&self) -> Duration {
        self.duration
    }

    /// The day the analysis was first stored on the server.
    #[must_use]
    pub const fn shared_on(&self) -> ShareDate {
        self.shared_on
    }

    /// How many times the analysis was downloaded: one number, not who downloaded it.
    #[must_use]
    pub const fn downloads(&self) -> u64 {
        self.downloads
    }
}

/// Why a page of the community library is not valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommunityPageError {
    /// The page number or size is not valid.
    Paging(CommunityQueryError),
    /// The page holds more entries than its size. Holds how many.
    TooManyEntries(usize),
    /// The page and those before it hold more entries than the total.
    BeyondTotal,
    /// Two entries have the same analysis key. Holds it.
    DuplicateKey(AnalysisKey),
}

impl fmt::Display for CommunityPageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Paging(error) => error.fmt(f),
            Self::TooManyEntries(count) => {
                write!(f, "the page holds {count} entries, more than its size")
            }
            Self::BeyondTotal => write!(f, "the page goes beyond the total of entries"),
            Self::DuplicateKey(key) => write!(f, "the analysis {key} is listed twice"),
        }
    }
}

impl std::error::Error for CommunityPageError {}

/// One page of the community library: the entries of one profile, the most recently shared
/// first, and how many there are in all.
///
/// Invariants, established on construction: the page is counted from 1 and holds at most its
/// size, which is 1 to [`CommunityQuery::MAX_PER_PAGE`]; the entries before it and on it are no
/// more than the total; no analysis key is listed twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommunityPage {
    page: u32,
    per_page: u32,
    total: u64,
    entries: Vec<CommunityEntry>,
}

impl CommunityPage {
    /// Page `page` of pages of `per_page` entries, of `total` entries in all, holding
    /// `entries`.
    ///
    /// # Errors
    ///
    /// Returns a [`CommunityPageError`] when an invariant does not hold.
    pub fn new(
        page: u32,
        per_page: u32,
        total: u64,
        entries: Vec<CommunityEntry>,
    ) -> Result<Self, CommunityPageError> {
        let query = CommunityQuery::new(page, per_page).map_err(CommunityPageError::Paging)?;
        if entries.len() > per_page as usize {
            return Err(CommunityPageError::TooManyEntries(entries.len()));
        }
        if !entries.is_empty() && query.offset() + entries.len() as u64 > total {
            return Err(CommunityPageError::BeyondTotal);
        }
        let mut keys = BTreeSet::new();
        if let Some(entry) = entries.iter().find(|entry| !keys.insert(entry.key())) {
            return Err(CommunityPageError::DuplicateKey(entry.key()));
        }
        Ok(Self {
            page,
            per_page,
            total,
            entries,
        })
    }

    /// An empty page for `query`, of `total` entries in all: a page past the last one, or of
    /// a profile nothing was shared for yet.
    #[must_use]
    pub const fn empty(query: &CommunityQuery, total: u64) -> Self {
        Self {
            page: query.page(),
            per_page: query.per_page(),
            total,
            entries: Vec::new(),
        }
    }

    /// The page, from 1.
    #[must_use]
    pub const fn page(&self) -> u32 {
        self.page
    }

    /// How many entries a page holds at most.
    #[must_use]
    pub const fn per_page(&self) -> u32 {
        self.per_page
    }

    /// How many entries there are in all, on every page.
    #[must_use]
    pub const fn total(&self) -> u64 {
        self.total
    }

    /// The entries of the page, the most recently shared first.
    #[must_use]
    pub fn entries(&self) -> &[CommunityEntry] {
        &self.entries
    }

    /// How many pages the entries fill: at least 1, empty when there is no entry.
    #[must_use]
    pub const fn page_count(&self) -> u64 {
        if self.total == 0 {
            1
        } else {
            self.total.div_ceil(self.per_page as u64)
        }
    }

    /// Whether a page comes after this one.
    #[must_use]
    pub const fn has_next(&self) -> bool {
        (self.page as u64) < self.page_count()
    }
}

/// One page of the community library, with which of its entries are already in this computer's
/// choreography library (*Già tuo*).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommunityLibrary {
    page: CommunityPage,
    in_library: BTreeSet<AnalysisKey>,
}

impl CommunityLibrary {
    /// The page from the server.
    #[must_use]
    pub const fn page(&self) -> &CommunityPage {
        &self.page
    }

    /// Whether the video of `entry` is already in the choreography library: preparing it then
    /// uses the stored cast, with the teacher's choices.
    #[must_use]
    pub fn is_in_library(&self, entry: &CommunityEntry) -> bool {
        self.in_library.contains(&entry.key())
    }

    /// The entries of the page, each with whether it is already in the choreography library.
    pub fn entries(&self) -> impl Iterator<Item = (&CommunityEntry, bool)> {
        self.page
            .entries()
            .iter()
            .map(|entry| (entry, self.is_in_library(entry)))
    }
}

/// Use case: one page of the **community library** of this app's `profile`, as `query` asks
/// for it, from `analyses`, the entries already in the choreography library marked:
/// `in_library` tells whether the video of a video source id is in it. It is asked for the
/// entries of the page only, so that a page never reads every stored cast.
///
/// # Errors
///
/// Returns the failure of the server: the library grid then tells the teacher, in one
/// sentence, and their own library works as always.
pub fn community_library<A>(
    analyses: &A,
    profile: &AnalysisProfile,
    query: &CommunityQuery,
    in_library: impl Fn(&VideoSourceId) -> bool,
) -> Result<CommunityLibrary, SharedAnalysesError>
where
    A: SharedAnalyses + ?Sized,
{
    let page = analyses.browse(profile, query)?;
    let in_library = page
        .entries()
        .iter()
        .filter(|entry| in_library(entry.source()))
        .map(CommunityEntry::key)
        .collect();
    Ok(CommunityLibrary { page, in_library })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis_profile::test_support::profile;
    use crate::test_support::{FakeSharedAnalyses, title};

    fn source(text: &str) -> VideoSourceId {
        VideoSourceId::from_url(&VideoUrl::parse(text).unwrap())
    }

    fn day(text: &str) -> ShareDate {
        ShareDate::parse(text).unwrap()
    }

    fn entry(video_id: &str, name: &str) -> CommunityEntry {
        let source = source(&format!("https://youtu.be/{video_id}"));
        CommunityEntry::new(
            profile().key_of(&source).unwrap(),
            source,
            title(name),
            Duration::from_secs(180),
            day("2026-12-12"),
            5,
        )
        .unwrap()
    }

    #[test]
    fn reads_and_writes_a_share_date() {
        let date = day("2026-12-12");
        assert_eq!((date.year(), date.month(), date.day()), (2026, 12, 12));
        assert_eq!(date.to_string(), "2026-12-12");
        assert_eq!(ShareDate::new(2026, 12, 12), Ok(date));
    }

    #[test]
    fn accepts_the_first_and_last_days_and_leap_days() {
        for text in [
            "1970-01-01",
            "9999-12-31",
            "2024-02-29",
            "2000-02-29",
            "2026-04-30",
        ] {
            assert_eq!(day(text).to_string(), text);
        }
    }

    #[test]
    fn refuses_days_that_do_not_exist_or_are_out_of_range() {
        for text in [
            "2026-02-29",
            "1900-02-29",
            "2026-04-31",
            "2026-13-01",
            "2026-00-10",
            "2026-01-00",
            "1969-12-31",
            "2026-1-1",
            "2026/01/01",
            "+026-01-01",
            "2026-01-01T00:00",
            "",
        ] {
            assert_eq!(
                ShareDate::parse(text),
                Err(ShareDateError::Invalid(text.to_owned())),
                "{text:?}"
            );
        }
        assert!(ShareDate::new(10_000, 1, 1).is_err());
    }

    #[test]
    fn orders_share_dates_by_day() {
        assert!(day("2026-01-31") < day("2026-02-01"));
        assert!(day("2025-12-31") < day("2026-01-01"));
    }

    #[test]
    fn folds_case_accents_and_whitespace_for_search() {
        assert_eq!(fold_for_search("  Ballo  di   GRUPPO "), "ballo di gruppo");
        assert_eq!(
            fold_for_search("Perché è così ÀÉÎÕÜ Ñ ç Łódź"),
            "perche e cosi aeiou n c lodz"
        );
        assert_eq!(fold_for_search(""), "");
        assert_eq!(
            fold_for_search("日本 ダンス"),
            "日本 ダンス",
            "other scripts stay"
        );
    }

    #[test]
    fn searches_titles_without_case_or_accents() {
        let search = CommunitySearch::new("CAFÉ").unwrap();
        assert_eq!(search.as_str(), "cafe");
        assert!(search.matches(&title("Dance at the Café Royal")));
        assert!(search.matches(&title("cafe")));
        assert!(!search.matches(&title("Coffee dance")));
    }

    #[test]
    fn searches_nothing_for_fewer_than_two_characters() {
        assert_eq!(CommunitySearch::new(""), None);
        assert_eq!(CommunitySearch::new("   "), None);
        assert_eq!(CommunitySearch::new(" é "), None);
        assert_eq!(
            CommunitySearch::new("ab").map(|search| search.0),
            Some("ab".into())
        );
    }

    #[test]
    fn cuts_a_long_search_to_one_hundred_characters() {
        let search = CommunitySearch::new(&"a".repeat(500)).unwrap();
        assert_eq!(search.as_str().chars().count(), CommunitySearch::MAX_CHARS);
        let spaced = format!("{} b", "a".repeat(99));
        assert_eq!(
            CommunitySearch::new(&spaced).unwrap().as_str(),
            "a".repeat(99),
            "no space left at the end"
        );
    }

    #[test]
    fn asks_for_the_first_page_of_eight_by_default() {
        let query = CommunityQuery::default();
        assert_eq!((query.page(), query.per_page()), (1, 8));
        assert_eq!(query.search(), None);
        assert_eq!(query.offset(), 0);
        assert_eq!(query, CommunityQuery::first_page());
    }

    #[test]
    fn asks_for_the_next_page_of_the_same_search() {
        let query = CommunityQuery::new(3, 48).unwrap().with_search("kids");
        let next = query.next_page();
        assert_eq!(next.page(), 4);
        assert_eq!(next.per_page(), 48);
        assert_eq!(next.search().map(CommunitySearch::as_str), Some("kids"));
        assert_eq!(query.offset(), 96);
        let last = CommunityQuery::new(u32::MAX, 48).unwrap();
        assert_eq!(last.next_page().page(), u32::MAX);
        assert_eq!(last.offset(), (u64::from(u32::MAX) - 1) * 48);
    }

    #[test]
    fn refuses_page_zero_and_pages_of_zero_or_more_than_48_entries() {
        assert_eq!(
            CommunityQuery::new(0, 8),
            Err(CommunityQueryError::ZeroPage)
        );
        assert_eq!(
            CommunityQuery::new(1, 0),
            Err(CommunityQueryError::PageSize(0))
        );
        assert_eq!(
            CommunityQuery::new(1, 49),
            Err(CommunityQueryError::PageSize(49))
        );
        assert!(CommunityQuery::new(1, 1).is_ok());
        assert!(CommunityQuery::new(1, 48).is_ok());
    }

    #[test]
    fn a_short_search_lists_everything() {
        assert_eq!(CommunityQuery::first_page().with_search("k").search(), None);
    }

    #[test]
    fn describes_a_community_entry() {
        let entry = entry("cK-nxKOJUY8", "Kids group dance");
        assert_eq!(entry.source(), &source("https://youtu.be/cK-nxKOJUY8"));
        assert_eq!(
            entry.video_url().as_str(),
            "https://www.youtube.com/watch?v=cK-nxKOJUY8"
        );
        assert_eq!(entry.title(), &title("Kids group dance"));
        assert_eq!(entry.duration(), Duration::from_secs(180));
        assert_eq!(entry.shared_on(), day("2026-12-12"));
        assert_eq!(entry.downloads(), 5);
        assert_eq!(entry.key(), profile().key_of(entry.source()).unwrap());
    }

    #[test]
    fn refuses_an_entry_of_another_address_or_longer_than_two_hours() {
        let other = source("https://example.com/v.mp4");
        let key = AnalysisKey::parse(&"0".repeat(64)).unwrap();
        assert!(matches!(
            CommunityEntry::new(
                key,
                other,
                title("t"),
                Duration::from_secs(1),
                day("2026-01-01"),
                0
            ),
            Err(CommunityEntryError::NotShareable(_))
        ));
        let kids = source("https://youtu.be/cK-nxKOJUY8");
        let long = SharedAnalysis::MAX_DURATION + Duration::from_secs(1);
        assert_eq!(
            CommunityEntry::new(key, kids.clone(), title("t"), long, day("2026-01-01"), 0),
            Err(CommunityEntryError::TooLong(long))
        );
        assert!(
            CommunityEntry::new(
                key,
                kids,
                title("t"),
                SharedAnalysis::MAX_DURATION,
                day("2026-01-01"),
                u64::MAX
            )
            .is_ok(),
            "exactly two hours, downloaded the most times"
        );
    }

    #[test]
    fn makes_a_page_and_counts_the_pages() {
        let page = CommunityPage::new(
            2,
            8,
            10,
            vec![entry("cK-nxKOJUY8", "Kids"), entry("aEOgKkd-4mM", "Final")],
        )
        .unwrap();
        assert_eq!((page.page(), page.per_page(), page.total()), (2, 8, 10));
        assert_eq!(page.entries().len(), 2);
        assert_eq!(page.page_count(), 2);
        assert!(!page.has_next());
        let first = CommunityPage::new(1, 8, 10, vec![entry("cK-nxKOJUY8", "Kids")]).unwrap();
        assert!(first.has_next());
    }

    #[test]
    fn an_empty_library_has_one_empty_page() {
        let page = CommunityPage::new(1, 8, 0, Vec::new()).unwrap();
        assert_eq!(page.page_count(), 1);
        assert!(!page.has_next());
        assert_eq!(page, CommunityPage::empty(&CommunityQuery::first_page(), 0));
        let past = CommunityPage::new(9, 8, 10, Vec::new()).unwrap();
        assert!(past.entries().is_empty(), "a page past the last is empty");
    }

    #[test]
    fn refuses_an_invalid_page() {
        let two = vec![entry("cK-nxKOJUY8", "Kids"), entry("aEOgKkd-4mM", "Final")];
        assert_eq!(
            CommunityPage::new(0, 8, 2, two.clone()),
            Err(CommunityPageError::Paging(CommunityQueryError::ZeroPage))
        );
        assert_eq!(
            CommunityPage::new(1, 1, 2, two.clone()),
            Err(CommunityPageError::TooManyEntries(2))
        );
        assert_eq!(
            CommunityPage::new(1, 8, 1, two.clone()),
            Err(CommunityPageError::BeyondTotal)
        );
        assert_eq!(
            CommunityPage::new(2, 8, 9, two),
            Err(CommunityPageError::BeyondTotal)
        );
        let twice = vec![entry("cK-nxKOJUY8", "Kids"), entry("cK-nxKOJUY8", "Kids")];
        assert_eq!(
            CommunityPage::new(1, 8, 2, twice),
            Err(CommunityPageError::DuplicateKey(
                entry("cK-nxKOJUY8", "Kids").key()
            ))
        );
    }

    #[test]
    fn marks_the_entries_already_in_the_choreography_library() {
        let server = FakeSharedAnalyses {
            community: vec![entry("cK-nxKOJUY8", "Kids"), entry("aEOgKkd-4mM", "Final")],
            ..FakeSharedAnalyses::default()
        };
        let mine = [
            source("https://www.youtube.com/watch?v=aEOgKkd-4mM"),
            source("https://example.com/v.mp4"),
        ];
        let library = community_library(
            &server,
            &profile(),
            &CommunityQuery::first_page(),
            |source| mine.contains(source),
        )
        .unwrap();
        let marks: Vec<(&str, bool)> = library
            .entries()
            .map(|(entry, mine)| (entry.title().as_str(), mine))
            .collect();
        assert_eq!(marks, [("Kids", false), ("Final", true)]);
        assert_eq!(library.page().total(), 2);
        assert!(library.is_in_library(&entry("aEOgKkd-4mM", "Final")));
    }

    #[test]
    fn asks_the_library_about_the_entries_of_the_page_only() {
        let server = FakeSharedAnalyses {
            community: vec![
                entry("cK-nxKOJUY8", "Kids"),
                entry("aEOgKkd-4mM", "Final"),
                entry("tF8CtVyh--w", "Gameplay"),
            ],
            ..FakeSharedAnalyses::default()
        };
        let asked = core::cell::RefCell::new(Vec::new());
        let query = CommunityQuery::new(1, 2).unwrap();
        let library = community_library(&server, &profile(), &query, |source| {
            asked.borrow_mut().push(source.clone());
            true
        })
        .unwrap();
        assert_eq!(
            asked.into_inner(),
            [
                source("https://youtu.be/cK-nxKOJUY8"),
                source("https://youtu.be/aEOgKkd-4mM")
            ]
        );
        assert_eq!(library.entries().filter(|(_, mine)| *mine).count(), 2);
    }

    #[test]
    fn passes_the_search_and_paging_to_the_server() {
        let server = FakeSharedAnalyses {
            community: vec![
                entry("cK-nxKOJUY8", "Kids group"),
                entry("aEOgKkd-4mM", "Final"),
            ],
            ..FakeSharedAnalyses::default()
        };
        let query = CommunityQuery::new(1, 1).unwrap().with_search("KIDS");
        let library = community_library(&server, &profile(), &query, |_| false).unwrap();
        assert_eq!(library.page().total(), 1);
        assert_eq!(library.page().entries()[0].title().as_str(), "Kids group");
        assert_eq!(library.entries().filter(|(_, mine)| *mine).count(), 0);
    }

    #[test]
    fn reports_a_server_that_cannot_list() {
        for failure in [
            SharedAnalysesError::Unreachable("no network".into()),
            SharedAnalysesError::KeyRefused,
        ] {
            let server = FakeSharedAnalyses::failing(failure.clone());
            assert_eq!(
                community_library(&server, &profile(), &CommunityQuery::first_page(), |_| {
                    unreachable!("nothing is asked of the library when the server fails")
                }),
                Err(failure)
            );
        }
    }

    #[test]
    fn explains_each_failure() {
        assert!(
            ShareDateError::Invalid("x".into())
                .to_string()
                .contains("YYYY-MM-DD")
        );
        assert_eq!(
            CommunityQueryError::ZeroPage.to_string(),
            "pages are counted from 1"
        );
        assert_eq!(
            CommunityQueryError::PageSize(49).to_string(),
            "a page holds 1 to 48 entries, not 49"
        );
        assert_eq!(
            CommunityEntryError::TooLong(Duration::from_secs(7201)).to_string(),
            "a shared video lasts at most 7200 s, not 7201 s"
        );
        assert_eq!(
            CommunityPageError::TooManyEntries(9).to_string(),
            "the page holds 9 entries, more than its size"
        );
        assert_eq!(
            CommunityPageError::BeyondTotal.to_string(),
            "the page goes beyond the total of entries"
        );
        assert!(
            CommunityPageError::DuplicateKey(AnalysisKey::parse(&"0".repeat(64)).unwrap())
                .to_string()
                .contains("listed twice")
        );
        assert_eq!(
            CommunityPageError::Paging(CommunityQueryError::ZeroPage).to_string(),
            "pages are counted from 1"
        );
    }
}
