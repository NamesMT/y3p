//! One-time codes: the time-based ones of RFC 6238 (section 6 of the codes).

use std::fmt;
use std::mem::take;
use std::time::Duration;

use hmac::{EagerHash, Hmac, KeyInit, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use zeroize::Zeroizing;

use crate::Error;
use crate::cbor::Value;
use crate::codes::{is_space, value};
use crate::crypto::clear_stack_after;
use crate::limits::MAX_OTP_SECRET_BYTES;

/// The position of a symbol is its value.
const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// The hash of a one-time code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Sha1 = 1,
    Sha256 = 2,
    Sha512 = 3,
}

/// What a one-time code is calculated from. The numbers are not checked here:
/// [`totp`] and the edits do that.
#[derive(Clone, PartialEq, Eq)]
pub struct OtpSettings {
    /// 1 to 128 bytes.
    pub secret: Zeroizing<Vec<u8>>,
    pub algorithm: Algorithm,
    /// 6 to 8.
    pub digits: u8,
    /// In seconds, 1 to 300.
    pub period: u16,
}

/// Shows none of the settings.
impl fmt::Debug for OtpSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OtpSettings").finish_non_exhaustive()
    }
}

impl OtpSettings {
    /// Reads `[secret, algorithm, digits, period]`.
    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        let Value::Array(parts) = value else {
            return None;
        };
        let [
            Value::Bytes(secret),
            Value::Uint(algorithm),
            Value::Uint(digits),
            Value::Uint(period),
        ] = &parts[..]
        else {
            return None;
        };
        Some(Self {
            secret: secret.clone().into(),
            algorithm: match algorithm {
                1 => Algorithm::Sha1,
                2 => Algorithm::Sha256,
                3 => Algorithm::Sha512,
                _ => return None,
            },
            digits: u8::try_from(*digits).ok()?,
            period: u16::try_from(*period).ok()?,
        })
    }

    pub(crate) fn into_value(mut self) -> Value {
        let algorithm = match self.algorithm {
            Algorithm::Sha1 => 1,
            Algorithm::Sha256 => 2,
            Algorithm::Sha512 => 3,
        };
        Value::Array(vec![
            Value::Bytes(take(&mut self.secret)),
            Value::Uint(algorithm),
            Value::Uint(self.digits.into()),
            Value::Uint(self.period.into()),
        ])
    }
}

/// The code at a time in milliseconds since 1970, and how many seconds it is
/// still valid: 1 to the period.
///
/// A secret, digits or a period out of range give `InvalidValue`.
pub fn totp(settings: &OtpSettings, unix_ms: u64) -> Result<(Zeroizing<String>, u16), Error> {
    let secret = &settings.secret[..];
    if !(1..=MAX_OTP_SECRET_BYTES).contains(&secret.len())
        || !(6..=8).contains(&settings.digits)
        || !(1..=300).contains(&settings.period)
    {
        return Err(Error::InvalidValue);
    }

    let seconds = Duration::from_millis(unix_ms).as_secs();
    let period = settings.period.into();
    let (counter, passed) = seconds
        .checked_div(period)
        .zip(seconds.checked_rem(period))
        .ok_or(Error::InvalidValue)?;
    let left = period.saturating_sub(passed);
    let left = u16::try_from(left).map_err(|_| Error::InvalidValue)?;
    let code = clear_stack_after(|| {
        let number = match settings.algorithm {
            Algorithm::Sha1 => number::<Sha1>(secret, counter),
            Algorithm::Sha256 => number::<Sha256>(secret, counter),
            Algorithm::Sha512 => number::<Sha512>(secret, counter),
        };
        number.map(|number| last_digits(number, settings.digits))
    });
    // HMAC takes a secret of any length, so there always is a number.
    code.map(|code| (code, left)).ok_or(Error::InvalidValue)
}

/// The 31 bits that RFC 4226 takes from the HMAC of the counter.
fn number<D: EagerHash>(secret: &[u8], counter: u64) -> Option<u32> {
    let mac = Hmac::<D>::new_from_slice(secret)
        .ok()?
        .chain_update(counter.to_be_bytes())
        .finalize()
        .into_bytes();
    let offset = usize::from(mac.last()? & 15);
    let bytes = mac.get(offset..)?.first_chunk()?;
    Some(u32::from_be_bytes(*bytes) & 0x7fff_ffff)
}

/// The number in decimal, cut or with zeros in front to have this many digits.
fn last_digits(mut number: u32, digits: u8) -> Zeroizing<String> {
    let mut values = [0; 8];
    values
        .iter_mut()
        .rev()
        .take(digits.into())
        .for_each(|value| {
            *value = number % 10;
            number = number.div_euclid(10);
        });
    let mut text = Zeroizing::new(String::with_capacity(8));
    let skipped = 8_usize.saturating_sub(digits.into());
    let chars = values.iter().skip(skipped);
    text.extend(chars.filter_map(|value| char::from_digit(*value, 10)));
    text
}

/// Base32 of RFC 4648, in upper case and without `=`: the form in which
/// websites show the secret of a one-time code.
#[expect(clippy::indexing_slicing, reason = "5 bits are below 32")]
pub(crate) fn base32(bytes: &[u8]) -> Zeroizing<String> {
    clear_stack_after(|| {
        // The whole length first: a buffer that grows would leave copies behind.
        let length = bytes.len().div_ceil(5).saturating_mul(8);
        let mut text = Zeroizing::new(String::with_capacity(length));
        for chunk in bytes.chunks(5) {
            // The highest bits first, and zeros after the last byte.
            let mut group = [0; 8];
            group
                .iter_mut()
                .zip(chunk)
                .for_each(|(to, from)| *to = *from);
            let mut bits = u64::from_be_bytes(group);
            let symbols = match chunk.len() {
                1 => 2,
                2 => 4,
                3 => 5,
                4 => 7,
                _ => 8,
            };
            for _ in 0..symbols {
                bits = bits.rotate_left(5);
                let [.., lowest] = bits.to_be_bytes();
                text.push(char::from(BASE32[usize::from(lowest & 31)]));
            }
        }
        text
    })
}

/// Reads the secret of a one-time code in base32, as websites show it and people type
/// it: in any case, with or without `=`, white space and hyphens.
///
/// Another character or an impossible length gives `TypingMistake`. After that, no
/// bytes or more than 128 give `InvalidValue`. Left-over bits are ignored, as other
/// apps do.
pub fn read_setup_key(text: &str) -> Result<Zeroizing<Vec<u8>>, Error> {
    clear_stack_after(|| {
        // One byte too many shows that it is too long. The others are left out, so it
        // does not grow and leave a copy.
        let limit = MAX_OTP_SECRET_BYTES.saturating_add(1);
        let mut secret = Zeroizing::new(Vec::with_capacity(limit));
        // The lowest `count` bits of `bits` are not in `secret` yet.
        let (mut bits, mut count) = (0_u16, 0_u32);
        let is_left_out = |char: &char| is_space(*char) || matches!(char, '-' | '=');
        for char in text.chars().filter(|char| !is_left_out(char)) {
            let symbol = value(BASE32, char.to_ascii_uppercase()).ok_or(Error::TypingMistake)?;
            bits = bits << 5 | u16::from(symbol);
            count = count.saturating_add(5);
            if let Some(rest) = count.checked_sub(8) {
                let [_, byte] = bits.checked_shr(rest).unwrap_or(0).to_be_bytes();
                if secret.len() < limit {
                    secret.push(byte);
                }
                count = rest;
            }
        }
        // Then the last symbol adds nothing, so one is missing or too many.
        if count >= 5 {
            return Err(Error::TypingMistake);
        }
        if !(1..=MAX_OTP_SECRET_BYTES).contains(&secret.len()) {
            return Err(Error::InvalidValue);
        }
        Ok(secret)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::Value as Json;

    use super::{Algorithm, OtpSettings, base32, read_setup_key, totp};
    use crate::Error;
    use crate::cbor::{Value, encode};
    use crate::testing::hex;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    /// The secret of the example in section 6 of the codes.
    fn settings(digits: u8, period: u16) -> OtpSettings {
        OtpSettings {
            secret: b"12345678901234567890".to_vec().into(),
            algorithm: Algorithm::Sha1,
            digits,
            period,
        }
    }

    fn code(settings: &OtpSettings, unix_ms: u64) -> Result<(String, u16), Error> {
        totp(settings, unix_ms).map(|(code, left)| (code.to_string(), left))
    }

    #[test]
    fn example_of_the_spec() {
        let shown = |code: &str| Ok((code.into(), 1));
        assert_eq!(code(&settings(6, 30), 59_000), shown("287082"));
        assert_eq!(code(&settings(8, 30), 59_000), shown("94287082"));
        // The number is 1094287082.
        assert_eq!(code(&settings(7, 30), 59_000), shown("4287082"));
    }

    /// At 1111111109 seconds, RFC 6238 has `07081804`.
    #[test]
    fn zeros_in_front_stay() {
        let shown = |digits| code(&settings(digits, 30), 1_111_111_109_000).unwrap().0;
        assert_eq!(shown(8), "07081804");
        assert_eq!(shown(7), "7081804");
        assert_eq!(shown(6), "081804");
    }

    #[test]
    fn seconds_left_count_down_to_1() {
        let left = |period, unix_ms| code(&settings(6, period), unix_ms).unwrap().1;
        for (unix_ms, seconds) in [
            (0, 30),
            (999, 30),
            (1000, 29),
            (28_999, 2),
            (29_000, 1),
            (29_999, 1),
            (30_000, 30),
        ] {
            assert_eq!(left(30, unix_ms), seconds, "{unix_ms} ms");
        }
        assert_eq!(left(300, 299_999), 1);
        assert_eq!(left(300, 300_000), 300);
        assert_eq!(left(1, 12_345), 1);
    }

    /// The time only counts through the counter: the time divided by the period.
    #[test]
    fn code_changes_with_the_period() {
        let shown = |period, unix_ms| code(&settings(8, period), unix_ms).unwrap().0;
        for (period, from, to) in [
            (30, 30_000, 59_999),
            (1, 1000, 1999),
            (300, 300_000, 599_999),
        ] {
            assert_eq!(shown(period, from), "94287082", "counter 1");
            assert_eq!(shown(period, to), "94287082", "counter 1");
            assert_ne!(shown(period, from - 1), "94287082", "counter 0");
            assert_ne!(shown(period, to + 1), "94287082", "counter 2");
        }
    }

    /// Values made with the `hmac` module of Python 3.14. HMAC hashes a secret first
    /// if it is longer than a block of the hash: 64 bytes, or 128 for SHA-512.
    #[test]
    fn secrets_of_every_length() {
        for (algorithm, length, expected) in [
            (Algorithm::Sha1, 1, "56470308"),
            (Algorithm::Sha1, 65, "87117819"),
            (Algorithm::Sha1, 128, "65744813"),
            (Algorithm::Sha256, 1, "53707317"),
            (Algorithm::Sha256, 65, "12228275"),
            (Algorithm::Sha256, 128, "27587462"),
            (Algorithm::Sha512, 1, "84987818"),
            (Algorithm::Sha512, 65, "61514741"),
            (Algorithm::Sha512, 128, "32417189"),
        ] {
            let settings = OtpSettings {
                secret: (0..length).collect::<Vec<_>>().into(),
                algorithm,
                ..settings(8, 45)
            };
            let shown = code(&settings, 1_798_761_634_567);
            assert_eq!(shown, Ok((expected.into(), 11)), "{algorithm:?}, {length}");
        }
    }

    #[test]
    fn settings_out_of_range_are_refused() {
        let secret = |length| OtpSettings {
            secret: vec![7; length].into(),
            ..settings(6, 30)
        };
        for good in [
            settings(6, 30),
            settings(8, 30),
            settings(6, 1),
            settings(6, 300),
            secret(1),
            secret(128),
        ] {
            assert!(code(&good, 59_000).is_ok());
            // The last date there is.
            assert!(code(&good, u64::MAX).is_ok());
        }
        for (why, wrong) in [
            ("5 digits", settings(5, 30)),
            ("9 digits", settings(9, 30)),
            ("0 digits", settings(0, 30)),
            ("period 0", settings(6, 0)),
            ("period 301", settings(6, 301)),
            ("empty secret", secret(0)),
            ("secret of 129 bytes", secret(129)),
        ] {
            assert_eq!(code(&wrong, 59_000), Err(Error::InvalidValue), "{why}");
        }
    }

    /// The value in the worked example in section 12 of the format.
    #[test]
    fn settings_read_and_write() {
        let bytes = hex("84 54 3132333435363738393031323334353637383930 01 06 18 1e");
        let value = settings(6, 30).into_value();
        assert_eq!(**encode(&value).unwrap(), bytes);
        assert_eq!(OtpSettings::from_value(&value), Some(settings(6, 30)));

        for (algorithm, number) in [
            (Algorithm::Sha1, 1),
            (Algorithm::Sha256, 2),
            (Algorithm::Sha512, 3),
        ] {
            let settings = OtpSettings {
                algorithm,
                ..settings(8, 300)
            };
            let value = settings.clone().into_value();
            let Value::Array(parts) = &value else {
                panic!("not an array");
            };
            assert_eq!(parts[1..], [number, 8, 300].map(Value::Uint));
            assert_eq!(OtpSettings::from_value(&value), Some(settings));
        }
        let parts = |numbers: [u64; 3]| {
            let numbers = numbers.map(Value::Uint);
            Value::Array([vec![Value::Bytes(vec![1])], numbers.to_vec()].concat())
        };
        for wrong in [
            Value::Null,
            Value::Array(vec![]),
            parts([0, 6, 30]),
            parts([4, 6, 30]),
            parts([1, 256, 30]),
            parts([1, 6, 65_536]),
        ] {
            assert_eq!(OtpSettings::from_value(&wrong), None);
        }
    }

    /// Section 10 of RFC 4648, without the `=` at the end.
    #[test]
    fn base32_rfc_4648() {
        for (bytes, text) in [
            ("", ""),
            ("f", "MY"),
            ("fo", "MZXQ"),
            ("foo", "MZXW6"),
            ("foob", "MZXW6YQ"),
            ("fooba", "MZXW6YTB"),
            ("foobar", "MZXW6YTBOI"),
        ] {
            assert_eq!(*base32(bytes.as_bytes()), text);
        }
    }

    /// All 32 symbols in order, and both ends of the range.
    #[test]
    fn base32_has_the_whole_alphabet() {
        let ascending = hex("00443214c74254b635cf84653a56d7c675be77df");
        assert_eq!(*base32(&ascending), "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567");
        assert_eq!(*base32(&[0xff; 128]), format!("{}6", "7".repeat(204)));
    }

    /// A buffer that grew would have left copies of the secret behind.
    #[test]
    fn base32_does_not_grow() {
        for length in 1..=128 {
            let text = base32(&vec![7; length]);
            assert_eq!(text.len(), (length * 8).div_ceil(5));
            assert!(text.capacity() <= length.div_ceil(5) * 8);
        }
    }

    /// The cases that every reader of setup keys passes.
    #[test]
    fn setup_keys_of_the_shared_cases() {
        const CASES: &str = include_str!("../../y3p-import/tests/files/base32.json");
        let cases: Json = serde_json::from_str(CASES).unwrap();
        let list = |name| {
            let list: &Vec<Json> = cases[name].as_array().unwrap();
            assert!(!list.is_empty());
            list.iter()
                .map(|case| (&case["case"], case["text"].as_str().unwrap(), case))
        };
        for (name, text, case) in list("read") {
            let secret = read_setup_key(text).unwrap();
            assert_eq!(*secret, hex(case["bytes"].as_str().unwrap()), "{name}");
        }
        for (list_name, error) in [
            ("mistakes", Error::TypingMistake),
            ("wrongSize", Error::InvalidValue),
        ] {
            for (name, text, _) in list(list_name) {
                assert_eq!(read_setup_key(text), Err(error), "{name}");
            }
        }
    }

    /// A mistake counts before the size, wherever it is.
    #[test]
    fn long_setup_keys_can_have_mistakes() {
        for length in [208, 1000] {
            let long = "A".repeat(length);
            assert_eq!(read_setup_key(&long), Err(Error::InvalidValue));
            for wrong in [format!("{long}1"), format!("{long}A")] {
                assert_eq!(read_setup_key(&wrong), Err(Error::TypingMistake));
            }
        }
    }

    /// What is shown can be typed again.
    #[test]
    fn base32_can_be_read() {
        for length in 1..=128 {
            let secret: Vec<u8> = (0..length).map(|at| at ^ 0xa5).collect();
            assert_eq!(*read_setup_key(&base32(&secret)).unwrap(), secret);
        }
    }

    #[test]
    fn debug_shows_no_settings() {
        assert_eq!(format!("{:?}", settings(6, 30)), "OtpSettings { .. }");
    }
}
