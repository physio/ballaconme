//! The access key: the secret that lets one teacher's computer use the colleagues' server.

use core::fmt;

/// The symbols of Crockford's base 32, by value.
const SYMBOLS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The five extra symbols Crockford's check symbol may also be, for the values 32 to 36.
const CHECK_EXTRA: &[u8; 5] = b"*~$=U";

/// What every access key starts with: the game's initials.
const PREFIX: &str = "BCM";

/// How many random symbols an access key holds: 130 bits.
pub const RANDOM_SYMBOLS: usize = 26;

/// Why a text is not an access key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessKeyError {
    /// The text is not as long as a key, or does not start as one: part of it is missing.
    Incomplete,
    /// A symbol is not one of Crockford's base 32, or the check symbol does not match the
    /// others: the key was mistyped.
    Mistyped,
}

impl fmt::Display for AccessKeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete => write!(f, "the access key is not complete"),
            Self::Mistyped => write!(
                f,
                "the access key was mistyped: its check symbol does not match"
            ),
        }
    }
}

impl std::error::Error for AccessKeyError {}

/// The **access key** of a teacher's computer: `BCM`, 26 random symbols of Crockford's base 32
/// (130 bits) and Crockford's check symbol, written in groups for reading aloud:
/// `BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q`.
///
/// Case, spaces and dashes do not count; `O` reads as `0`, `I` and `L` as `1`. The check symbol
/// is the value of the 26 random symbols, read as one base-32 number, modulo 37, written with
/// Crockford's check symbols (`0`–`9`, the 22 letters of base 32, then `*`, `~`, `$`, `=` and
/// `U`): it catches a mistyped symbol before anything goes over the network.
///
/// The key is a secret: it shows in no debug output, and only [`header_value`](Self::header_value)
/// gives its text, for the `Authorization` header and the access file.
#[derive(Clone, PartialEq, Eq)]
pub struct AccessKey {
    /// The random symbols and the check symbol, normalized, without the prefix.
    symbols: String,
}

impl AccessKey {
    /// The access key written in `text`, in any case, with or without spaces and dashes.
    ///
    /// # Errors
    ///
    /// Returns [`AccessKeyError::Incomplete`] when the text has not the length of a key or does
    /// not start with `BCM`, and [`AccessKeyError::Mistyped`] when a symbol is not one of base 32
    /// or the check symbol does not match.
    pub fn parse(text: &str) -> Result<Self, AccessKeyError> {
        let normalized: String = text
            .chars()
            .filter(|symbol| !symbol.is_whitespace() && !is_dash(*symbol))
            .map(|symbol| match symbol.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                other => other,
            })
            .collect();
        let symbols = normalized
            .strip_prefix(PREFIX)
            .ok_or(AccessKeyError::Incomplete)?;
        if symbols.chars().count() != RANDOM_SYMBOLS + 1 {
            return Err(AccessKeyError::Incomplete);
        }
        let (random, check) = symbols.split_at(RANDOM_SYMBOLS);
        let values = random
            .bytes()
            .map(value_of)
            .collect::<Option<Vec<_>>>()
            .ok_or(AccessKeyError::Mistyped)?;
        let check = check.bytes().next().ok_or(AccessKeyError::Incomplete)?;
        if check_symbol(&values) != check {
            return Err(AccessKeyError::Mistyped);
        }
        Ok(Self {
            symbols: symbols.to_owned(),
        })
    }

    /// The access key of the 26 random symbols of values `values`, most significant first, with
    /// its check symbol: how a key is made from random numbers.
    ///
    /// # Errors
    ///
    /// Returns [`AccessKeyError::Mistyped`] when a value is not below 32.
    pub fn from_values(values: [u8; RANDOM_SYMBOLS]) -> Result<Self, AccessKeyError> {
        let mut symbols = values
            .iter()
            .map(|&value| {
                SYMBOLS
                    .get(usize::from(value))
                    .map(|&symbol| char::from(symbol))
            })
            .collect::<Option<String>>()
            .ok_or(AccessKeyError::Mistyped)?;
        symbols.push(char::from(check_symbol(&values)));
        Ok(Self { symbols })
    }

    /// The key as the server reads it in the `Authorization` header, and as the access file
    /// keeps it: in groups, `BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q`. Never log it.
    #[must_use]
    pub fn header_value(&self) -> String {
        let text = format!("{PREFIX}{}", self.symbols);
        let (first, rest) = text.split_at(PREFIX.len() + 1);
        let (random, check) = rest.split_at(rest.len() - 1);
        let mut grouped = first.to_owned();
        for group in random.as_bytes().chunks(5) {
            grouped.push('-');
            grouped.push_str(core::str::from_utf8(group).unwrap_or_default());
        }
        grouped.push('-');
        grouped.push_str(check);
        grouped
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

/// The value of a symbol of Crockford's base 32, already normalized.
fn value_of(symbol: u8) -> Option<u8> {
    SYMBOLS
        .iter()
        .position(|&known| known == symbol)
        .and_then(|value| u8::try_from(value).ok())
}

/// Crockford's check symbol of the number written by `values`, most significant first.
fn check_symbol(values: &[u8]) -> u8 {
    let remainder = values.iter().fold(0_u32, |remainder, &value| {
        (remainder * 32 + u32::from(value)) % 37
    });
    let index = usize::try_from(remainder).unwrap_or_default();
    SYMBOLS
        .get(index)
        .or_else(|| CHECK_EXTRA.get(index - SYMBOLS.len()))
        .copied()
        .unwrap_or(b'?')
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid key, in groups, whose random symbols count up from the value of `seed`.
    fn key_text(seed: u8) -> String {
        let start = value_of(seed).unwrap();
        let values = core::array::from_fn(|index| (start + u8::try_from(index).unwrap()) % 32);
        AccessKey::from_values(values).unwrap().header_value()
    }

    #[test]
    fn makes_a_key_only_of_values_below_thirty_two() {
        assert!(AccessKey::from_values([31; RANDOM_SYMBOLS]).is_ok());
        assert!(AccessKey::from_values([0; RANDOM_SYMBOLS]).is_ok());
        let mut values = [0; RANDOM_SYMBOLS];
        values[RANDOM_SYMBOLS - 1] = 32;
        assert_eq!(
            AccessKey::from_values(values),
            Err(AccessKeyError::Mistyped)
        );
        assert_eq!(
            AccessKey::from_values([u8::MAX; RANDOM_SYMBOLS]),
            Err(AccessKeyError::Mistyped)
        );
    }

    #[test]
    fn reads_a_key_in_groups_and_writes_it_back_the_same() {
        let text = key_text(b'7');
        let key = AccessKey::parse(&text).unwrap();
        assert_eq!(key.header_value(), text);
        assert_eq!(text.len(), 3 + RANDOM_SYMBOLS + 1 + 6);
        let groups: Vec<usize> = text.split('-').map(str::len).collect();
        assert_eq!(groups, [4, 5, 5, 5, 5, 5, 1]);
    }

    #[test]
    fn ignores_case_spaces_and_dashes_of_any_kind() {
        let text = key_text(b'A');
        let loose = format!("  {} ", text.to_lowercase().replace('-', " – "));
        assert_eq!(
            AccessKey::parse(&loose).unwrap(),
            AccessKey::parse(&text).unwrap()
        );
    }

    #[test]
    fn reads_o_as_zero_and_i_or_l_as_one() {
        let text = key_text(b'0');
        assert!(text.contains('0') && text.contains('1'));
        let misread = text.replacen('0', "O", 1).replacen('1', "l", 1);
        assert_eq!(
            AccessKey::parse(&misread).unwrap(),
            AccessKey::parse(&text).unwrap()
        );
        let misread = text.replacen('1', "I", 1);
        assert_eq!(
            AccessKey::parse(&misread).unwrap(),
            AccessKey::parse(&text).unwrap()
        );
    }

    #[test]
    fn refuses_a_key_with_a_symbol_swapped_or_changed() {
        let text = key_text(b'K');
        let mut symbols: Vec<char> = text.chars().collect();
        // Two neighbouring random symbols swapped.
        symbols.swap(5, 6);
        let swapped: String = symbols.iter().collect();
        assert_eq!(AccessKey::parse(&swapped), Err(AccessKeyError::Mistyped));
        let changed = format!(
            "{}{}",
            &text[..text.len() - 1],
            if text.ends_with('0') { '1' } else { '0' }
        );
        assert_eq!(AccessKey::parse(&changed), Err(AccessKeyError::Mistyped));
    }

    #[test]
    fn refuses_a_symbol_outside_base_32() {
        let text = key_text(b'3');
        let with_u = format!("{}U{}", &text[..6], &text[7..]);
        assert_eq!(AccessKey::parse(&with_u), Err(AccessKeyError::Mistyped));
        let with_star = format!("{}*{}", &text[..6], &text[7..]);
        assert_eq!(AccessKey::parse(&with_star), Err(AccessKeyError::Mistyped));
    }

    #[test]
    fn tells_an_incomplete_key() {
        let text = key_text(b'9');
        assert_eq!(AccessKey::parse(""), Err(AccessKeyError::Incomplete));
        assert_eq!(AccessKey::parse("BCM"), Err(AccessKeyError::Incomplete));
        assert_eq!(
            AccessKey::parse(&text[..text.len() - 3]),
            Err(AccessKeyError::Incomplete)
        );
        assert_eq!(
            AccessKey::parse(&format!("{text}7")),
            Err(AccessKeyError::Incomplete)
        );
        assert_eq!(
            AccessKey::parse(&text.replacen("BCM", "XYZ", 1)),
            Err(AccessKeyError::Incomplete)
        );
    }

    #[test]
    fn writes_every_check_value_including_the_extra_symbols() {
        let symbols: Vec<u8> = (0..37_u8)
            .map(|remainder| check_symbol(&[remainder / 32, remainder % 32]))
            .collect();
        // 0 × 32 + n for n < 32, then 32 to 36 from 1 × 32 + 0 to 4.
        assert_eq!(&symbols[..32], SYMBOLS);
        assert_eq!(&symbols[32..], CHECK_EXTRA);
    }

    #[test]
    fn accepts_a_key_whose_check_symbol_is_an_extra_one() {
        // Searches the first key whose check is beyond base 32: its check symbol is not mistyped.
        let found = (0..32_u8)
            .map(|seed| key_text(SYMBOLS[usize::from(seed)]))
            .chain((0..200_u32).map(|n| {
                let mut values = vec![0_u8; RANDOM_SYMBOLS];
                values[RANDOM_SYMBOLS - 2] = u8::try_from(n / 32).unwrap();
                values[RANDOM_SYMBOLS - 1] = u8::try_from(n % 32).unwrap();
                let random: String = values
                    .iter()
                    .map(|&v| char::from(SYMBOLS[usize::from(v)]))
                    .collect();
                format!("BCM{random}{}", char::from(check_symbol(&values)))
            }))
            .find(|text| text.ends_with(['*', '~', '$', '=', 'U']))
            .unwrap();
        assert!(AccessKey::parse(&found).is_ok(), "{found}");
    }

    #[test]
    fn never_shows_the_key_in_debug_output() {
        let text = key_text(b'Q');
        let key = AccessKey::parse(&text).unwrap();
        let debug = format!("{key:?}");
        assert_eq!(debug, "AccessKey(…)");
        assert!(!debug.contains(&text[4..9]));
    }
}
