//! Reads setup links, Google Authenticator exports, backups from 2FAS and
//! authenticator.cc, exports of Bitwarden, passwords in CSV files and our own JSON export.
//! Also finds QR codes in pictures.
//!
//! This crate knows nothing of vaults and does no I/O. Its input may be hostile.
//! Even the names in it are secret.

#![cfg_attr(test, allow(clippy::arithmetic_side_effects))]

#[cfg(feature = "answer")]
mod answer;
mod authenticator;
mod base32;
mod bitwarden;
mod csv;
mod export;
mod found;
mod json;
mod link;
mod migration;
mod openssl;
mod passkey;
mod picture;
mod protobuf;
#[cfg(test)]
mod testing;
mod twofas;

#[cfg(feature = "answer")]
pub use answer::{Answer, rows};
pub use found::{
    Algorithm, Earlier, EntryKind, Error, Extra, Found, Item, Lack, Look, Otp, Part, Reason,
    RecoveryCode, Refused, Secret,
};
pub use passkey::Passkey;
pub use picture::{Kind, pixels, read_picture};

/// How long a text can be for [`read_text`].
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
/// How large a file can be for [`read_file`].
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Reads one setup link, one export link of Google Authenticator, or several lines of
/// setup links.
///
/// A line that is something else is refused by its position. Empty lines do not count.
pub fn read_text(text: &str) -> Result<Found, Error> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(Error::TooLarge);
    }
    if is_kit_code(text) {
        return Err(Error::RecoveryKit);
    }
    let text = text.trim();
    let is_line_break = |char| matches!(char, '\n' | '\r');
    // Each export has its own place among the parts, so only one is read at a time.
    let export = after_scheme(text, "otpauth-migration://");
    if let Some(export) = export.filter(|export| !export.contains(is_line_break)) {
        return migration::read(export);
    }

    let lines = text.split(is_line_break).map(str::trim);
    let lines = lines.filter(|line| !line.is_empty());
    let links = lines.map(|line| after_scheme(line, "otpauth://"));
    // Before the lines are counted: a foreign file is not too large, but foreign.
    if links.clone().all(|link| link.is_none()) {
        return Err(Error::NotRecognised);
    }
    let mut found = Found::default();
    for link in links {
        found.add(match link {
            Some(link) => link::read(link),
            None => Err((None, Reason::Unreadable)),
        })?;
    }
    Ok(found)
}

/// Reads a file that another app wrote. What kind it is shows in its contents.
///
/// A password is used exactly as it is, and only if the file needs one.
pub fn read_file(bytes: &[u8], password: Option<&str>) -> Result<Found, Error> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::TooLarge);
    }
    // Every known file is a JSON object, or a text: a list of passwords, or the setup links of
    // authenticator.cc.
    let start = bytes.iter().find(|byte| !byte.is_ascii_whitespace());
    if start != Some(&b'{') {
        let text = str::from_utf8(bytes).map_err(|_| Error::NotRecognised)?;
        return csv::read(text).unwrap_or_else(|| read_text(text));
    }
    let file = json::read(bytes)?;
    if export::is_export(&file) {
        export::read(&file)
    } else if twofas::is_backup(&file) {
        twofas::read(&file, password)
    } else if bitwarden::is_export(&file) {
        bitwarden::read(&file, password)
    } else if authenticator::is_backup(&file) {
        authenticator::read(&file, password)
    } else {
        Err(Error::NotRecognised)
    }
}

/// What stands after the scheme, which is in any case.
fn after_scheme<'a>(text: &'a str, scheme: &str) -> Option<&'a str> {
    let (start, rest) = text.split_at_checked(scheme.len())?;
    start.eq_ignore_ascii_case(scheme).then_some(rest)
}

/// Whether this looks like the code of a recovery kit as people may type it: 30 letters
/// and digits without U, in groups or not. A typing mistake in it does not matter here.
fn is_kit_code(text: &str) -> bool {
    let is_space = |char: &char| matches!(char, '\t' | '\n' | '\r' | ' ' | '-');
    let is_symbol = |char: char| char.is_ascii_alphanumeric() && !matches!(char, 'U' | 'u');
    let mut symbols = text.chars().filter(|char| !is_space(char));
    symbols.clone().count() == 30 && symbols.all(is_symbol)
}

#[cfg(test)]
mod tests {
    use super::{Algorithm, Error, Reason, read_file, read_text};
    use crate::testing::item;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const A: &str = "otpauth://totp/A:b?secret=GEZDGNBV";
    const B: &str = "otpauth://totp/B:c?secret=GEZDGNBV&digits=8";
    const EXPORT: &str = "otpauth-migration://offline?data=CgAYASgF";

    #[test]
    fn several_lines() {
        let text = format!(
            "\r\n  {A}\r\n\r\notpauth://hotp/C:d?secret=GEZDGNBV\n# mine\n\t{B}\n{EXPORT}\n"
        );
        let found = read_text(&text).unwrap();
        assert_eq!(
            found.entries,
            [
                item("A", "b", b"12345", Algorithm::Sha1, 6, 30),
                item("B", "c", b"12345", Algorithm::Sha1, 8, 30),
            ]
        );
        // Empty lines do not count.
        let refused = found.refused.iter();
        let refused: Vec<_> = refused.map(|line| (line.position, line.reason)).collect();
        assert_eq!(
            refused,
            [
                (2, Reason::Counter),
                (3, Reason::Unreadable),
                (5, Reason::Unreadable)
            ]
        );
        assert_eq!(found.part, None);
    }

    #[test]
    fn every_line_break_separates_links() {
        for line_break in ["\n", "\r", "\r\n"] {
            let text = format!("otpauth://totp/A:b?secret=GEZDGNBV&issuer=A{line_break}{B}");
            let found = read_text(&text).unwrap();
            assert_eq!(
                found.entries,
                [
                    item("A", "b", b"12345", Algorithm::Sha1, 6, 30),
                    item("B", "c", b"12345", Algorithm::Sha1, 8, 30),
                ],
                "{text:?}"
            );
            assert_eq!(found.refused, []);
        }
    }

    #[test]
    fn a_text_without_a_link_is_not_recognised() {
        let exports = format!("{EXPORT}\n{EXPORT}");
        let exports_of_mac = format!("{EXPORT}\r{EXPORT}");
        let many_lines = "hello\n".repeat(2001);
        for text in [
            "",
            " \n ",
            "JBSWY3DPEHPK3PXP",
            "https://example.com",
            "otpauth:totp/A:b?secret=GEZDGNBV",
            "xotpauth://totp/A:b?secret=GEZDGNBV",
            "otpauth",
            "é",
            "otpauth:/é",
            &exports,
            &exports_of_mac,
            &many_lines,
        ] {
            assert_eq!(read_text(text), Err(Error::NotRecognised), "{text}");
        }
    }

    /// The codes are the examples in section 3 of `spec/codes.md`.
    #[test]
    fn recovery_kits_are_recognised() {
        for text in [
            "2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW",
            "340GA-28D24-AHJ79-14MMJ-TC9N7-4YQEP",
            "2goo8 2oc2o alg7l o4gm2 rclm7 ozrrw",
            "2G00820C20A1G7104GM2RC1M70ZRRW",
            "\t--2G008 - 20C20\r\nA1G71-04GM2\n RC1M7-0ZRRW- \n",
            // With a typing mistake, and from a newer version.
            "2G008-20C20-A1G71-04GM2-RC1M7-0ZRRX",
            "Z0008-20C20-A1G71-04GM2-RC1M7-0YRZ3",
        ] {
            assert_eq!(read_text(text), Err(Error::RecoveryKit), "{text}");
        }
        for text in [
            "2G008-20C20-A1G71-04GM2-RC1M7-0ZRR",
            "2G008-20C20-A1G71-04GM2-RC1M7-0ZRRWA",
            "2G008-20C20-A1G71-04GM2-RC1M7-0ZRRU",
            "2G008-20C20-A1G71-04GM2-RC1M7-0ZRR_",
        ] {
            assert_eq!(read_text(text), Err(Error::NotRecognised), "{text}");
        }
    }

    #[test]
    fn at_most_1_mib_of_text() {
        let text = format!("{A}{}", " ".repeat(1024 * 1024 - A.len()));
        assert_eq!(read_text(&text).unwrap().entries.len(), 1);
        assert_eq!(read_text(&(text + " ")), Err(Error::TooLarge));
    }

    #[test]
    fn at_most_2000_lines() {
        let lines = |count| format!("{A}\n").repeat(count);
        assert_eq!(read_text(&lines(2000)).unwrap().entries.len(), 2000);
        assert_eq!(read_text(&lines(2001)), Err(Error::TooLarge));
    }

    #[test]
    fn a_file_of_another_kind_is_not_recognised() {
        for file in [
            "",
            " \n",
            "hello",
            "\u{feff}",
            "[]",
            "{}",
            r#"{"key":{"enc":"","hash":""}}"#,
            r#"{"a":{"dataType":"Key"},"secret":"GEZDGNBV"}"#,
            r#"{"services":[]}"#,
            r#"{"schemaVersion":4}"#,
            // Another app of the same company.
            r#"{"schemaVersion":1,"origin":{},"vault":{}}"#,
            r#"{"encrypted":false}"#,
            r#"{"items":[]}"#,
        ] {
            for password in [None, Some("x")] {
                let result = read_file(file.as_bytes(), password);
                assert_eq!(result, Err(Error::NotRecognised), "{file}");
            }
        }
        assert_eq!(read_file(b"{\"services\":[", None), Err(Error::Damaged));
        assert_eq!(
            read_file(b"otpauth://\xff", None),
            Err(Error::NotRecognised)
        );
    }

    /// A member that looks like an authenticator.cc account cannot hide a locked 2FAS backup.
    #[test]
    fn locked_backup_with_an_extra_member_still_needs_a_password() {
        let file = br#"{"schemaVersion":4,"servicesEncrypted":"x","extra":{"secret":"GEZDGNBV"}}"#;
        assert_eq!(read_file(file, None), Err(Error::NeedsPassword));
    }

    /// A text file is read like the same text pasted, also with an export or a kit code in it.
    #[test]
    fn a_text_file_is_read_as_text() {
        let kit = "2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW";
        for text in [A, &format!("{A}\r\n{B}\r\n"), EXPORT, kit] {
            assert_eq!(read_file(text.as_bytes(), None), read_text(text), "{text}");
        }
        assert!(read_file(EXPORT.as_bytes(), None).unwrap().part.is_some());
    }

    #[test]
    fn a_file_of_at_most_16_mib() {
        let mut file = br#"{"schemaVersion":4,"services":[]}"#.to_vec();
        file.resize(16 * 1024 * 1024, b' ');
        assert!(read_file(&file, None).is_ok());
        file.push(b' ');
        assert_eq!(read_file(&file, None), Err(Error::TooLarge));
    }
}
