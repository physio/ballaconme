//! The access key: the secret that lets one teacher's computer use the colleagues' server.
//!
//! An access key is the prefix `BCM`, 26 random symbols of Crockford's base 32 (130 bits) and
//! a check symbol, written in groups for reading aloud:
//!
//! ```text
//! BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q
//! ```
//!
//! The first group is the prefix and the first random symbol, five groups of five random
//! symbols follow, and the last group is the check symbol: Crockford's check symbol of the 130-bit
//! number the random symbols write, most significant first (the number modulo 37, written
//! with the 37 symbols `0123456789ABCDEFGHJKMNPQRSTVWXYZ*~$=U`).
//!
//! Case, spaces and dashes (of any kind) do not count; `O` reads as `0`, `I` and `L` as `1`. The
//! **canonical text** of a key is its 30 symbols in upper case without dashes; the server keeps
//! only the SHA-256 of that text.

use core::fmt;

use choreography::Sha256Digest;

/// The symbols of Crockford's base 32, by value.
const SYMBOLS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The check symbols of Crockford's base 32, by value modulo 37.
const CHECK_SYMBOLS: &[u8; 37] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ*~$=U";

/// The prefix of every access key.
const PREFIX: &str = "BCM";

/// The number of random symbols: 26 symbols of 5 bits, 130 bits.
pub const RANDOM_SYMBOLS: usize = 26;

/// Why a text is not an access key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessKeyError {
    /// The text does not have the 30 symbols of a key, or does not start with the prefix.
    Incomplete,
    /// The text holds a character that is not a symbol of Crockford's base 32.
    NotASymbol,
    /// The check symbol does not match the random symbols: a typo.
    CheckFailed,
}

impl fmt::Display for AccessKeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete => write!(f, "the access key is not complete"),
            Self::NotASymbol => write!(f, "the access key holds a character it cannot hold"),
            Self::CheckFailed => write!(f, "the access key's check symbol does not match"),
        }
    }
}

impl std::error::Error for AccessKeyError {}

/// An **access key**. Its `Debug` never shows the secret.
#[derive(Clone, PartialEq, Eq)]
pub struct AccessKey {
    /// The value of each random symbol, from 0 to 31.
    symbols: [u8; RANDOM_SYMBOLS],
}

impl AccessKey {
    /// The key made of `random`: each byte gives one symbol, its 5 low bits. Uniform random
    /// bytes give a uniform random key, since 256 is a multiple of 32.
    #[must_use]
    pub fn from_random(random: [u8; RANDOM_SYMBOLS]) -> Self {
        Self {
            symbols: random.map(|byte| byte & 0x1F),
        }
    }

    /// The key written in `text`, as typed or pasted.
    ///
    /// # Errors
    ///
    /// Returns [`AccessKeyError::Incomplete`] for a text with another number of symbols or
    /// without the prefix, [`AccessKeyError::NotASymbol`] for a character outside Crockford's
    /// base 32 (`U` is only a check symbol), and [`AccessKeyError::CheckFailed`] when the check
    /// symbol does not match.
    pub fn parse(text: &str) -> Result<Self, AccessKeyError> {
        let normalized: Vec<u8> = text
            .chars()
            .filter(|c| !is_dash(*c) && !c.is_whitespace())
            .map(|c| match c.to_ascii_uppercase() {
                'O' => b'0',
                'I' | 'L' => b'1',
                upper if upper.is_ascii() => upper as u8,
                _ => 0,
            })
            .collect();
        if normalized.len() != PREFIX.len() + RANDOM_SYMBOLS + 1
            || !normalized.starts_with(PREFIX.as_bytes())
        {
            return Err(AccessKeyError::Incomplete);
        }
        let (random, check) = normalized[PREFIX.len()..].split_at(RANDOM_SYMBOLS);
        let mut symbols = [0; RANDOM_SYMBOLS];
        for (value, symbol) in symbols.iter_mut().zip(random) {
            *value = value_of(*symbol).ok_or(AccessKeyError::NotASymbol)?;
        }
        let key = Self { symbols };
        if !CHECK_SYMBOLS.contains(&check[0]) {
            return Err(AccessKeyError::NotASymbol);
        }
        if key.check_symbol() != check[0] {
            return Err(AccessKeyError::CheckFailed);
        }
        Ok(key)
    }

    /// The check symbol: the random symbols' number modulo 37.
    fn check_symbol(&self) -> u8 {
        let remainder = self.symbols.iter().fold(0_u32, |remainder, value| {
            (remainder * 32 + u32::from(*value)) % 37
        });
        CHECK_SYMBOLS[remainder as usize]
    }

    /// The canonical text: the 30 symbols in upper case, without dashes.
    #[must_use]
    pub fn canonical_text(&self) -> String {
        let mut text = String::with_capacity(PREFIX.len() + RANDOM_SYMBOLS + 1);
        text.push_str(PREFIX);
        text.extend(
            self.symbols
                .iter()
                .map(|value| char::from(SYMBOLS[usize::from(*value)])),
        );
        text.push(char::from(self.check_symbol()));
        text
    }

    /// The SHA-256 of the canonical text: all the server keeps of the key.
    #[must_use]
    pub fn hash(&self) -> Sha256Digest {
        Sha256Digest::of(self.canonical_text().as_bytes())
    }

    /// The key as the invitation writes it, in groups: `BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q`.
    #[must_use]
    pub fn written(&self) -> String {
        let canonical = self.canonical_text();
        let (head, rest) = canonical.split_at(PREFIX.len() + 1);
        let (random, check) = rest.split_at(RANDOM_SYMBOLS - 1);
        let mut groups = vec![head.to_owned()];
        groups.extend(
            random
                .as_bytes()
                .chunks(5)
                .map(|group| String::from_utf8_lossy(group).into_owned()),
        );
        groups.push(check.to_owned());
        groups.join("-")
    }
}

impl fmt::Debug for AccessKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccessKey(…)")
    }
}

/// Whether `symbol` is a dash of any kind, as a word processor or a chat may turn `-` into.
fn is_dash(symbol: char) -> bool {
    matches!(symbol, '-' | '‐' | '‑' | '‒' | '–' | '—' | '−')
}

/// The value of the upper-case symbol `symbol`, if it is one of Crockford's base 32.
fn value_of(symbol: u8) -> Option<u8> {
    SYMBOLS
        .iter()
        .position(|candidate| *candidate == symbol)
        .and_then(|value| u8::try_from(value).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> AccessKey {
        let mut random = [0; RANDOM_SYMBOLS];
        for (index, byte) in random.iter_mut().enumerate() {
            *byte = u8::try_from(index * 7 + 3).unwrap();
        }
        AccessKey::from_random(random)
    }

    #[test]
    fn writes_the_key_in_groups_for_reading_aloud() {
        let written = key().written();
        let groups: Vec<&str> = written.split('-').collect();
        assert_eq!(
            groups.iter().map(|group| group.len()).collect::<Vec<_>>(),
            [4, 5, 5, 5, 5, 5, 1]
        );
        assert!(written.starts_with("BCM"));
        assert_eq!(written.replace('-', ""), key().canonical_text());
    }

    #[test]
    fn reads_the_example_of_adr_0033_and_refuses_it_with_the_wrong_check_symbol() {
        let example = AccessKey::parse("BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q").unwrap();
        assert_eq!(example.written(), "BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q");
        assert_eq!(
            AccessKey::parse("BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-J"),
            Err(AccessKeyError::CheckFailed)
        );
    }

    #[test]
    fn reads_back_the_key_it_writes() {
        assert_eq!(AccessKey::parse(&key().written()), Ok(key()));
        assert_eq!(AccessKey::parse(&key().canonical_text()), Ok(key()));
    }

    #[test]
    fn reads_a_key_without_case_spaces_or_dashes() {
        let sloppy = key().written().to_lowercase().replace('-', " ");
        assert_eq!(AccessKey::parse(&format!("  {sloppy}\n")), Ok(key()));
    }

    #[test]
    fn reads_a_key_whose_dashes_a_word_processor_changed() {
        let typographic = key().written().replace('-', "–");
        assert_eq!(AccessKey::parse(&typographic), Ok(key()));
    }

    #[test]
    fn reads_o_as_zero_and_i_and_l_as_one() {
        let zeros_and_ones = AccessKey::from_random([
            0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1,
        ]);
        let canonical = zeros_and_ones.canonical_text();
        let (prefix, rest) = canonical.split_at(3);
        let misread = format!(
            "{prefix}{}",
            rest.replacen('0', "O", 3)
                .replacen('1', "I", 2)
                .replacen('1', "l", 2)
        );
        assert_eq!(AccessKey::parse(&misread), Ok(zeros_and_ones));
    }

    #[test]
    fn computes_the_check_symbol_modulo_37() {
        // 25 zeros then a 1: the number 1, check symbol `1`.
        let mut random = [0; RANDOM_SYMBOLS];
        random[RANDOM_SYMBOLS - 1] = 1;
        assert!(
            AccessKey::from_random(random)
                .canonical_text()
                .ends_with("011")
        );
        // The number 37 is 1·32 + 5: check symbol `0`.
        random[RANDOM_SYMBOLS - 2] = 1;
        random[RANDOM_SYMBOLS - 1] = 5;
        assert!(
            AccessKey::from_random(random)
                .canonical_text()
                .ends_with("150")
        );
        // The number 36 is 1·32 + 4: check symbol `U`, the last one.
        random[RANDOM_SYMBOLS - 1] = 4;
        assert!(
            AccessKey::from_random(random)
                .canonical_text()
                .ends_with("14U")
        );
    }

    #[test]
    fn keeps_only_the_low_five_bits_of_each_random_byte() {
        assert_eq!(
            AccessKey::from_random([0xFF; RANDOM_SYMBOLS]),
            AccessKey::from_random([0x1F; RANDOM_SYMBOLS])
        );
    }

    #[test]
    fn refuses_a_typo_through_the_check_symbol() {
        let canonical = key().canonical_text();
        let mut typo: Vec<char> = canonical.chars().collect();
        typo[10] = if typo[10] == '7' { '8' } else { '7' };
        let typo: String = typo.into_iter().collect();
        assert_eq!(AccessKey::parse(&typo), Err(AccessKeyError::CheckFailed));
    }

    #[test]
    fn refuses_a_key_of_another_length_or_prefix() {
        let canonical = key().canonical_text();
        assert_eq!(AccessKey::parse(""), Err(AccessKeyError::Incomplete));
        assert_eq!(
            AccessKey::parse(&canonical[..canonical.len() - 1]),
            Err(AccessKeyError::Incomplete)
        );
        assert_eq!(
            AccessKey::parse(&format!("{canonical}0")),
            Err(AccessKeyError::Incomplete)
        );
        assert_eq!(
            AccessKey::parse(&canonical.replacen("BCM", "XYZ", 1)),
            Err(AccessKeyError::Incomplete)
        );
    }

    #[test]
    fn refuses_characters_outside_the_alphabet() {
        let canonical = key().canonical_text();
        let with_u = format!("{}U{}", &canonical[..5], &canonical[6..]);
        assert_eq!(AccessKey::parse(&with_u), Err(AccessKeyError::NotASymbol));
        let with_accent = format!("{}É{}", &canonical[..5], &canonical[6..]);
        assert_eq!(
            AccessKey::parse(&with_accent),
            Err(AccessKeyError::NotASymbol)
        );
        let bad_check = format!("{}#", &canonical[..canonical.len() - 1]);
        assert_eq!(
            AccessKey::parse(&bad_check),
            Err(AccessKeyError::NotASymbol)
        );
    }

    #[test]
    fn hashes_the_canonical_text() {
        assert_eq!(
            key().hash(),
            Sha256Digest::of(key().canonical_text().as_bytes())
        );
        assert_ne!(
            key().hash(),
            AccessKey::from_random([0; RANDOM_SYMBOLS]).hash()
        );
    }

    #[test]
    fn never_shows_the_secret_when_debugged() {
        let debugged = format!("{:?}", key());
        assert!(!debugged.contains(&key().canonical_text()[3..10]));
    }
}
