//! The analysis profile, and the analysis key that names one shared analysis.

use core::fmt;

use crate::{FrameRate, VideoSourceId};

/// The **analysis revision** of this version of the app.
///
/// Raise it whenever a change to choreography extraction gives another cast for the same frames:
/// cut detection, person tracking, track stitching, re-linking, candidate ranking, the reference
/// pose estimator's preset or the confidence threshold. An app with a new revision starts a fresh
/// set of shared analyses on the colleagues' server, since it could not use the older ones.
pub const ANALYSIS_REVISION: u32 = 1;

/// The first line of the canonical text of an analysis key: what the text is, and its version.
const CANONICAL_HEADER: &str = "ballaconme-analysis-key/1";

/// Why a text is not a SHA-256 digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DigestError {
    /// The text is not 64 lowercase hexadecimal digits. Holds the text, cut to 80 characters.
    NotHex(String),
}

impl fmt::Display for DigestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotHex(text) => write!(
                f,
                "{text:?} is not a SHA-256 digest of 64 lowercase hexadecimal digits"
            ),
        }
    }
}

impl std::error::Error for DigestError {}

/// A SHA-256 digest: 32 bytes, written as 64 lowercase hexadecimal digits.
///
/// Hashing is a pure function: the digest of data is computed in memory, and the digest of a
/// file (such as a pose model's archive) is computed outside the domain and passed in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Sha256Digest([u8; 32]);

impl Sha256Digest {
    /// The digest made of `bytes`, as computed elsewhere.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The SHA-256 digest of `data`.
    #[must_use]
    pub fn of(data: &[u8]) -> Self {
        Self(hmac_sha256::Hash::hash(data))
    }

    /// The digest written as 64 lowercase hexadecimal digits, as [`Display`](fmt::Display)
    /// writes it.
    ///
    /// # Errors
    ///
    /// Returns [`DigestError::NotHex`] for any other text: another length, another character, or
    /// upper case, so that one digest has one spelling.
    pub fn parse(text: &str) -> Result<Self, DigestError> {
        let not_hex = || DigestError::NotHex(text.chars().take(80).collect());
        let digits = text.as_bytes();
        if digits.len() != 64 {
            return Err(not_hex());
        }
        let value = |digit: u8| match digit {
            b'0'..=b'9' => Some(digit - b'0'),
            b'a'..=b'f' => Some(digit - b'a' + 10),
            _ => None,
        };
        let mut bytes = [0; 32];
        let (pairs, _) = digits.as_chunks::<2>();
        for (byte, &[high, low]) in bytes.iter_mut().zip(pairs) {
            let (Some(high), Some(low)) = (value(high), value(low)) else {
                return Err(not_hex());
            };
            *byte = high << 4 | low;
        }
        Ok(Self(bytes))
    }

    /// The 32 bytes.
    #[must_use]
    pub const fn bytes(&self) -> [u8; 32] {
        self.0
    }
}

impl fmt::Display for Sha256Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for Sha256Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Sha256Digest({self})")
    }
}

/// Why a name and a digest are not a [`ModelIdentity`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelIdentityError {
    /// The name is empty, longer than [`ModelIdentity::MAX_NAME_CHARS`], or holds something
    /// else than lowercase ASCII letters, digits, `-`, `_` and `.`. Holds the name, cut to 80
    /// characters.
    InvalidName(String),
}

impl fmt::Display for ModelIdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName(name) => write!(
                f,
                "{name:?} is not a model name: 1 to {} lowercase letters, digits, '-', '_' or '.'",
                ModelIdentity::MAX_NAME_CHARS
            ),
        }
    }
}

impl std::error::Error for ModelIdentityError {}

/// The **model identity** of a pose model or person detector: its name, and the SHA-256 digest
/// of its published archive, which says exactly which weights it is.
///
/// The app computes the digest when it checks the archive it downloads, and passes it in: the
/// domain never reads a file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModelIdentity {
    name: String,
    sha256: Sha256Digest,
}

impl ModelIdentity {
    /// The longest model name, in characters.
    pub const MAX_NAME_CHARS: usize = 64;

    /// The model called `name`, whose published archive has the digest `sha256`.
    ///
    /// # Errors
    ///
    /// Returns [`ModelIdentityError::InvalidName`] when the name is empty, longer than
    /// [`MAX_NAME_CHARS`](Self::MAX_NAME_CHARS), or holds anything but lowercase ASCII letters,
    /// digits, `-`, `_` and `.`, so that it cannot break the canonical text of an analysis key.
    pub fn new(name: &str, sha256: Sha256Digest) -> Result<Self, ModelIdentityError> {
        let valid = !name.is_empty()
            && name.len() <= Self::MAX_NAME_CHARS
            && name.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
            });
        if !valid {
            return Err(ModelIdentityError::InvalidName(
                name.chars().take(80).collect(),
            ));
        }
        Ok(Self {
            name: name.to_owned(),
            sha256,
        })
    }

    /// The name of the model, such as `rtmpose-s`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The SHA-256 digest of the model's published archive.
    #[must_use]
    pub const fn sha256(&self) -> Sha256Digest {
        self.sha256
    }
}

impl fmt::Display for ModelIdentity {
    /// The name and the digest, as the canonical text writes them: `rtmpose-s:7673…d802`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.name, self.sha256)
    }
}

/// Why an analysis profile cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisProfileError {
    /// The cast format version is zero: versions start at 1.
    ZeroCastFormat,
    /// The analysis revision is zero: revisions start at 1.
    ZeroRevision,
}

impl fmt::Display for AnalysisProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroCastFormat => write!(f, "the cast format version starts at 1, not 0"),
            Self::ZeroRevision => write!(f, "the analysis revision starts at 1, not 0"),
        }
    }
}

impl std::error::Error for AnalysisProfileError {}

/// Why a video's analysis cannot be shared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotShareable(VideoSourceId);

impl NotShareable {
    /// The refusal to share the analysis of `source`.
    pub(crate) const fn of(source: VideoSourceId) -> Self {
        Self(source)
    }

    /// The video source id that cannot be shared.
    #[must_use]
    pub const fn source(&self) -> &VideoSourceId {
        &self.0
    }
}

impl fmt::Display for NotShareable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the analysis of {} cannot be shared: only YouTube videos are",
            self.0
        )
    }
}

impl std::error::Error for NotShareable {}

/// The **analysis profile**: what makes two analyses comparable. Two analyses of one video with
/// the same profile are the same cast, wherever they were extracted.
///
/// It holds the cast format version (of the choreography store's files, passed in by the app),
/// the **analysis revision**, the sampling rate and the model identities of the pose model and
/// the person detector. Its canonical text is one `name=value` a line, each line ending with a
/// line feed:
///
/// ```text
/// ballaconme-analysis-key/1
/// cast_format=2
/// revision=1
/// sampling_fps=10
/// pose_model=rtmpose-s:7673922e531014906ca4f0f239b7e233b740146a10b632deaa2a28d45470d802
/// person_detector=yolox-tiny:36e09ca555916253fa1b5d51bec01e48e98e1f0af966c51ce3e844d8c8fc4cfc
/// ```
///
/// `sampling_fps` is the shortest decimal that reads back as the same number, without an
/// exponent (`10`, `12.5`, `29.97002997002997`). The **profile id** is the SHA-256 digest of
/// this text; the **analysis key** of a video is the digest of the same text followed by the
/// line `source=<video source id>`.
#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisProfile {
    cast_format: u64,
    revision: u32,
    sampling_rate: FrameRate,
    pose_model: ModelIdentity,
    person_detector: ModelIdentity,
}

impl AnalysisProfile {
    /// The profile of this version of the app: casts in format `cast_format`, of the analysis
    /// revision [`ANALYSIS_REVISION`], sampled at `sampling_rate`, with the poses estimated by
    /// `pose_model` on the people found by `person_detector`.
    ///
    /// # Errors
    ///
    /// Returns [`AnalysisProfileError::ZeroCastFormat`] when `cast_format` is zero.
    pub fn current(
        cast_format: u64,
        sampling_rate: FrameRate,
        pose_model: ModelIdentity,
        person_detector: ModelIdentity,
    ) -> Result<Self, AnalysisProfileError> {
        Self::new(
            cast_format,
            ANALYSIS_REVISION,
            sampling_rate,
            pose_model,
            person_detector,
        )
    }

    /// A profile of any analysis revision, as a shared analysis made by another version of the
    /// app states it.
    ///
    /// # Errors
    ///
    /// Returns [`AnalysisProfileError::ZeroCastFormat`] or
    /// [`AnalysisProfileError::ZeroRevision`] when either is zero.
    pub fn new(
        cast_format: u64,
        revision: u32,
        sampling_rate: FrameRate,
        pose_model: ModelIdentity,
        person_detector: ModelIdentity,
    ) -> Result<Self, AnalysisProfileError> {
        if cast_format == 0 {
            return Err(AnalysisProfileError::ZeroCastFormat);
        }
        if revision == 0 {
            return Err(AnalysisProfileError::ZeroRevision);
        }
        Ok(Self {
            cast_format,
            revision,
            sampling_rate,
            pose_model,
            person_detector,
        })
    }

    /// The format version of the cast files.
    #[must_use]
    pub const fn cast_format(&self) -> u64 {
        self.cast_format
    }

    /// The analysis revision.
    #[must_use]
    pub const fn revision(&self) -> u32 {
        self.revision
    }

    /// The sampling rate of choreography extraction.
    #[must_use]
    pub const fn sampling_rate(&self) -> FrameRate {
        self.sampling_rate
    }

    /// The model identity of the pose model.
    #[must_use]
    pub const fn pose_model(&self) -> &ModelIdentity {
        &self.pose_model
    }

    /// The model identity of the person detector.
    #[must_use]
    pub const fn person_detector(&self) -> &ModelIdentity {
        &self.person_detector
    }

    /// The canonical text of the profile, every line ending with a line feed.
    #[must_use]
    pub fn canonical_text(&self) -> String {
        format!(
            "{CANONICAL_HEADER}\ncast_format={}\nrevision={}\nsampling_fps={}\npose_model={}\n\
             person_detector={}\n",
            self.cast_format,
            self.revision,
            self.sampling_rate.frames_per_second(),
            self.pose_model,
            self.person_detector,
        )
    }

    /// The canonical text of the analysis key of `source`: the profile's, followed by the line
    /// `source=<video source id>`.
    #[must_use]
    pub fn key_text(&self, source: &VideoSourceId) -> String {
        format!("{}source={source}\n", self.canonical_text())
    }

    /// The **profile id**: the SHA-256 digest of the canonical text.
    #[must_use]
    pub fn id(&self) -> ProfileId {
        ProfileId(Sha256Digest::of(self.canonical_text().as_bytes()))
    }

    /// The **analysis key** of the video identified by `source`, analysed with this profile.
    ///
    /// # Errors
    ///
    /// Returns [`NotShareable`] when `source` is not a youtube.com video: any other address may
    /// hold a token or a private place, and its content may change behind it.
    pub fn key_of(&self, source: &VideoSourceId) -> Result<AnalysisKey, NotShareable> {
        if !source.is_youtube() {
            return Err(NotShareable(source.clone()));
        }
        Ok(AnalysisKey(Sha256Digest::of(
            self.key_text(source).as_bytes(),
        )))
    }
}

/// The **analysis key**: the name of one shared analysis, the SHA-256 digest of the canonical
/// text of its analysis profile and its video source id. It keeps the video out of every
/// address that names the analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AnalysisKey(Sha256Digest);

impl AnalysisKey {
    /// The key written as 64 lowercase hexadecimal digits, as [`Display`](fmt::Display) writes
    /// it, for example in a server address. Only [`AnalysisProfile::key_of`] says which video
    /// and profile it names.
    ///
    /// # Errors
    ///
    /// Returns [`DigestError::NotHex`] for any other text.
    pub fn parse(text: &str) -> Result<Self, DigestError> {
        Sha256Digest::parse(text).map(Self)
    }

    /// The digest.
    #[must_use]
    pub const fn digest(&self) -> Sha256Digest {
        self.0
    }
}

impl fmt::Display for AnalysisKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The **profile id**: the SHA-256 digest of the canonical text of an analysis profile. The
/// community library lists the shared analyses of one profile id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProfileId(Sha256Digest);

impl ProfileId {
    /// The profile id written as 64 lowercase hexadecimal digits.
    ///
    /// # Errors
    ///
    /// Returns [`DigestError::NotHex`] for any other text.
    pub fn parse(text: &str) -> Result<Self, DigestError> {
        Sha256Digest::parse(text).map(Self)
    }

    /// The digest.
    #[must_use]
    pub const fn digest(&self) -> Sha256Digest {
        self.0
    }
}

impl fmt::Display for ProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// The identity of RTMPose-s, the pose model.
    pub fn rtmpose_s() -> ModelIdentity {
        ModelIdentity::new(
            "rtmpose-s",
            Sha256Digest::parse("7673922e531014906ca4f0f239b7e233b740146a10b632deaa2a28d45470d802")
                .unwrap(),
        )
        .unwrap()
    }

    /// The identity of YOLOX-tiny, the person detector.
    pub fn yolox_tiny() -> ModelIdentity {
        ModelIdentity::new(
            "yolox-tiny",
            Sha256Digest::parse("36e09ca555916253fa1b5d51bec01e48e98e1f0af966c51ce3e844d8c8fc4cfc")
                .unwrap(),
        )
        .unwrap()
    }

    /// The profile of the example in ADR 0033: cast format 2, revision 1, 10 fps, RTMPose-s and
    /// YOLOX-tiny.
    pub fn profile() -> AnalysisProfile {
        AnalysisProfile::new(
            2,
            1,
            FrameRate::new(10.0).unwrap(),
            rtmpose_s(),
            yolox_tiny(),
        )
        .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{profile, rtmpose_s, yolox_tiny};
    use super::*;
    use crate::VideoUrl;

    fn source(text: &str) -> VideoSourceId {
        VideoSourceId::from_url(&VideoUrl::parse(text).unwrap())
    }

    fn rate(frames_per_second: f64) -> FrameRate {
        FrameRate::new(frames_per_second).unwrap()
    }

    fn with_rate(frames_per_second: f64) -> AnalysisProfile {
        AnalysisProfile::new(2, 1, rate(frames_per_second), rtmpose_s(), yolox_tiny()).unwrap()
    }

    const KIDS: &str = "https://www.youtube.com/watch?v=cK-nxKOJUY8";

    #[test]
    fn hashes_known_vectors() {
        assert_eq!(
            Sha256Digest::of(b"").to_string(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            Sha256Digest::of(b"abc").to_string(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn reads_a_digest_back_from_its_text() {
        let digest = Sha256Digest::of(b"abc");
        assert_eq!(Sha256Digest::parse(&digest.to_string()), Ok(digest));
        assert_eq!(Sha256Digest::from_bytes(digest.bytes()), digest);
    }

    #[test]
    fn refuses_a_digest_of_another_length_or_with_other_characters() {
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        for text in [
            "",
            &good[..63],
            &format!("{good}0"),
            &good.to_uppercase(),
            &good.replacen('b', "g", 1),
            &good.replacen("ba", " a", 1),
            &good.replacen("ba", "é", 1),
        ] {
            assert!(
                matches!(Sha256Digest::parse(text), Err(DigestError::NotHex(_))),
                "{text:?}"
            );
        }
    }

    #[test]
    fn cuts_a_long_text_in_the_digest_error() {
        let long = "x".repeat(1000);
        let DigestError::NotHex(kept) = Sha256Digest::parse(&long).unwrap_err();
        assert_eq!(kept.chars().count(), 80);
    }

    #[test]
    fn writes_a_digest_in_lowercase_hexadecimal_and_debug_shows_it() {
        let digest = Sha256Digest::from_bytes([0xAB; 32]);
        assert_eq!(digest.to_string(), "ab".repeat(32));
        assert_eq!(
            format!("{digest:?}"),
            format!("Sha256Digest({})", "ab".repeat(32))
        );
    }

    #[test]
    fn names_a_model_by_its_name_and_digest() {
        let model = rtmpose_s();
        assert_eq!(model.name(), "rtmpose-s");
        assert_eq!(
            model.to_string(),
            "rtmpose-s:7673922e531014906ca4f0f239b7e233b740146a10b632deaa2a28d45470d802"
        );
    }

    #[test]
    fn accepts_model_names_of_one_to_64_allowed_characters() {
        let digest = Sha256Digest::of(b"model");
        for name in ["a", "yolox_tiny-2.1", &"m".repeat(64)] {
            assert!(ModelIdentity::new(name, digest).is_ok(), "{name}");
        }
    }

    #[test]
    fn refuses_a_model_name_that_could_break_the_canonical_text() {
        let digest = Sha256Digest::of(b"model");
        for name in [
            "",
            "RTMPose",
            "rtm pose",
            "rtm:pose",
            "rtm=pose",
            "rtm\npose",
            "pose-é",
            &"m".repeat(65),
        ] {
            assert_eq!(
                ModelIdentity::new(name, digest),
                Err(ModelIdentityError::InvalidName(
                    name.chars().take(80).collect()
                )),
                "{name:?}"
            );
        }
    }

    #[test]
    fn writes_the_canonical_text_of_the_adr_example() {
        assert_eq!(
            profile().key_text(&source(KIDS)),
            "ballaconme-analysis-key/1\n\
             cast_format=2\n\
             revision=1\n\
             sampling_fps=10\n\
             pose_model=rtmpose-s:7673922e531014906ca4f0f239b7e233b740146a10b632deaa2a28d45470d802\n\
             person_detector=yolox-tiny:36e09ca555916253fa1b5d51bec01e48e98e1f0af966c51ce3e844d8c8fc4cfc\n\
             source=youtube:cK-nxKOJUY8\n"
        );
    }

    #[test]
    fn the_profile_text_is_the_key_text_without_the_source_line() {
        let profile = profile();
        let key_text = profile.key_text(&source(KIDS));
        assert_eq!(
            key_text.strip_suffix("source=youtube:cK-nxKOJUY8\n"),
            Some(profile.canonical_text().as_str())
        );
    }

    #[test]
    fn keys_are_the_sha256_of_the_canonical_text() {
        let key = profile().key_of(&source(KIDS)).unwrap();
        assert_eq!(
            key.to_string(),
            "6f647b24a94a3906599bfa6325935510acfb1bb5a8f81f0031473828b118ee4f"
        );
        assert_eq!(
            profile().id().to_string(),
            "1daca7a9fb8086e2ad2ddf1a894496c381db78dc32136ca927939f70fad012d3"
        );
    }

    #[test]
    fn keys_are_the_same_for_every_address_of_one_video() {
        let profile = profile();
        assert_eq!(
            profile.key_of(&source(KIDS)),
            profile.key_of(&source("https://youtu.be/cK-nxKOJUY8?t=42"))
        );
    }

    #[test]
    fn keys_differ_between_videos() {
        let profile = profile();
        assert_ne!(
            profile.key_of(&source(KIDS)),
            profile.key_of(&source("https://youtu.be/aEOgKkd-4mM"))
        );
    }

    #[test]
    fn keys_differ_when_the_pose_model_changes() {
        let other_weights =
            ModelIdentity::new("rtmpose-s", Sha256Digest::of(b"retrained")).unwrap();
        let changed = AnalysisProfile::new(2, 1, rate(10.0), other_weights, yolox_tiny()).unwrap();
        assert_ne!(
            changed.key_of(&source(KIDS)),
            profile().key_of(&source(KIDS))
        );
        assert_ne!(changed.id(), profile().id());
    }

    #[test]
    fn keys_differ_when_the_person_detector_the_revision_the_format_or_the_rate_changes() {
        let base = profile().key_of(&source(KIDS)).unwrap();
        let nano = ModelIdentity::new("yolox-nano", Sha256Digest::of(b"nano")).unwrap();
        for changed in [
            AnalysisProfile::new(2, 1, rate(10.0), rtmpose_s(), nano).unwrap(),
            AnalysisProfile::new(2, 2, rate(10.0), rtmpose_s(), yolox_tiny()).unwrap(),
            AnalysisProfile::new(3, 1, rate(10.0), rtmpose_s(), yolox_tiny()).unwrap(),
            with_rate(12.5),
        ] {
            assert_ne!(changed.key_of(&source(KIDS)).unwrap(), base, "{changed:?}");
        }
    }

    #[test]
    fn writes_the_sampling_rate_as_its_shortest_decimal() {
        let line = |profile: &AnalysisProfile| {
            profile
                .canonical_text()
                .lines()
                .find_map(|line| line.strip_prefix("sampling_fps="))
                .unwrap()
                .to_owned()
        };
        assert_eq!(line(&with_rate(10.0)), "10");
        assert_eq!(line(&with_rate(12.5)), "12.5");
        assert_eq!(line(&with_rate(0.000_000_1)), "0.0000001");
        let ntsc = AnalysisProfile::new(
            2,
            1,
            FrameRate::from_ratio(30_000, 1001).unwrap(),
            rtmpose_s(),
            yolox_tiny(),
        )
        .unwrap();
        assert_eq!(line(&ntsc), "29.97002997002997");
    }

    #[test]
    fn refuses_to_key_an_address_that_is_not_a_youtube_video() {
        let other = source("https://example.com/videos/dance.mp4?token=secret");
        assert_eq!(profile().key_of(&other), Err(NotShareable(other.clone())));
        let error = profile().key_of(&other).unwrap_err();
        assert_eq!(error.source(), &other);
        assert!(error.to_string().contains("only YouTube videos"));
    }

    #[test]
    fn the_current_profile_has_this_apps_revision() {
        let current = AnalysisProfile::current(2, rate(10.0), rtmpose_s(), yolox_tiny()).unwrap();
        assert_eq!(current.revision(), ANALYSIS_REVISION);
        assert_eq!(current.cast_format(), 2);
        assert_eq!(current.sampling_rate(), rate(10.0));
        assert_eq!(current.pose_model(), &rtmpose_s());
        assert_eq!(current.person_detector(), &yolox_tiny());
    }

    #[test]
    fn refuses_a_zero_cast_format_or_revision() {
        assert_eq!(
            AnalysisProfile::current(0, rate(10.0), rtmpose_s(), yolox_tiny()),
            Err(AnalysisProfileError::ZeroCastFormat)
        );
        assert_eq!(
            AnalysisProfile::new(2, 0, rate(10.0), rtmpose_s(), yolox_tiny()),
            Err(AnalysisProfileError::ZeroRevision)
        );
        assert_eq!(
            AnalysisProfile::new(u64::MAX, u32::MAX, rate(10.0), rtmpose_s(), yolox_tiny())
                .map(|profile| (profile.cast_format(), profile.revision())),
            Ok((u64::MAX, u32::MAX)),
            "the largest versions are fine"
        );
    }

    #[test]
    fn reads_keys_and_profile_ids_back_from_their_text() {
        let key = profile().key_of(&source(KIDS)).unwrap();
        assert_eq!(AnalysisKey::parse(&key.to_string()), Ok(key));
        assert_eq!(key.digest().to_string(), key.to_string());
        let id = profile().id();
        assert_eq!(ProfileId::parse(&id.to_string()), Ok(id));
        assert_eq!(id.digest().to_string(), id.to_string());
        assert!(AnalysisKey::parse("3f1c0b").is_err());
        assert!(ProfileId::parse(&"F".repeat(64)).is_err());
    }

    #[test]
    fn explains_each_failure() {
        assert!(
            DigestError::NotHex("zz".into())
                .to_string()
                .contains("64 lowercase hexadecimal digits")
        );
        assert!(
            ModelIdentityError::InvalidName("A".into())
                .to_string()
                .contains("1 to 64")
        );
        assert_eq!(
            AnalysisProfileError::ZeroCastFormat.to_string(),
            "the cast format version starts at 1, not 0"
        );
        assert_eq!(
            AnalysisProfileError::ZeroRevision.to_string(),
            "the analysis revision starts at 1, not 0"
        );
    }
}
