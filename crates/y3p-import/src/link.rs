//! Setup links, `otpauth://`, as described in the Key Uri Format of Google Authenticator.

use std::mem::take;
use std::str::FromStr;

use zeroize::Zeroizing;

use crate::authenticator::without_prefix;
use crate::base32;
use crate::found::{Algorithm, Item, Otp, Reason, Refusal, entry, names};

/// Reads what stands after `otpauth://`. Unknown parameters are ignored.
pub(crate) fn read(link: &str) -> Result<Item, Refusal> {
    // Two links without a line break between them. Read as one, the second would vanish
    // into a name of the first, with its secret.
    if has(link, "otpauth://") || has(link, "otpauth-migration://") {
        return Err((None, Reason::Unreadable));
    }
    let (path, query) = link.split_once('?').unwrap_or((link, ""));
    let (kind, label) = path.split_once('/').unwrap_or((path, ""));
    let known = ["secret", "issuer", "algorithm", "digits", "period"];
    let (values, twice) = parameters(query, known);
    let [secret, issuer, algorithm, digits, period] = values;

    let (Some(label), Some(issuer)) = (decode(label), decode(issuer.unwrap_or(""))) else {
        return Err((None, Reason::Unreadable));
    };
    let (before, account) = label.split_once(':').unwrap_or(("", &label));
    let issuer = if issuer.trim().is_empty() {
        before
    } else {
        &issuer
    };
    let names = names(issuer, account);

    let otp = if twice {
        Err(Reason::Unreadable)
    } else {
        settings(kind, secret, algorithm, digits, period)
    };
    entry(names, otp)
}

/// Whether the scheme stands anywhere in the text, in any case.
fn has(text: &str, scheme: &str) -> bool {
    let mut parts = text.as_bytes().windows(scheme.len());
    parts.any(|part| part.eq_ignore_ascii_case(scheme.as_bytes()))
}

/// Only what is missing gets its usual value.
fn settings(
    kind: &str,
    secret: Option<&str>,
    algorithm: Option<&str>,
    digits: Option<&str>,
    period: Option<&str>,
) -> Result<Otp, Reason> {
    let decode = |value| decode(value).ok_or(Reason::Unreadable);
    let secret = secret.map(decode).transpose()?;
    // authenticator.cc writes such secrets.
    let battle_net = without_prefix(secret.as_ref().map_or("", |secret| secret))?;
    match &*kind.to_ascii_lowercase() {
        _ if battle_net.is_some() => {}
        // authenticator.cc has written the number.
        "totp" | "1" => {}
        "hotp" => return Err(Reason::Counter),
        "steam" => return Err(Reason::Steam),
        _ => return Err(Reason::UnknownType),
    }
    let secret = battle_net.or(secret.as_ref().map(|secret| secret.as_str()));
    Ok(Otp {
        secret: secret.and_then(base32::read).ok_or(Reason::Secret)?,
        algorithm: match algorithm {
            None => Algorithm::Sha1,
            Some(name) => Algorithm::named(&decode(name)?)?,
        },
        digits: match digits {
            _ if battle_net.is_some() => 8,
            None => 6,
            Some(text) => number(&decode(text)?).ok_or(Reason::Digits)?,
        },
        period: match period {
            None => 30,
            Some(text) => number(&decode(text)?).ok_or(Reason::Period)?,
        },
    })
}

/// A number of nothing but digits. `parse` alone would take `+6`.
pub(crate) fn number<T: FromStr>(text: &str) -> Option<T> {
    let digits = text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// The values of these parameters, still encoded, and whether one was given twice.
/// The names are in lower case, and match in any case.
pub(crate) fn parameters<'a, const N: usize>(
    query: &'a str,
    names: [&str; N],
) -> ([Option<&'a str>; N], bool) {
    let mut values = [None; N];
    let mut twice = false;
    for parameter in query.split('&') {
        let (name, value) = parameter.split_once('=').unwrap_or((parameter, ""));
        let Some(name) = decode(name) else {
            continue;
        };
        // A separator can be escaped as in HTML, also more than once: `&amp;` or `&#38;`. With
        // that rest or a space in front, a setting would count as unknown.
        let name = name.rsplit(';').next().unwrap_or("").trim();
        for (known, place) in names.iter().zip(&mut values) {
            if name.eq_ignore_ascii_case(known) {
                twice |= place.replace(value).is_some();
            }
        }
    }
    (values, twice)
}

/// Replaces `%` and two hexadecimal digits by their byte. A `+` stays. `None` if a `%`
/// has no digits after it, or if the result is not UTF-8.
pub(crate) fn decode(text: &str) -> Option<Zeroizing<String>> {
    // It never gets longer than the text, so it does not grow and leave a copy.
    let mut bytes = Zeroizing::new(Vec::with_capacity(text.len()));
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(if byte == b'%' {
            hex(rest.next()?)? << 4 | hex(rest.next()?)?
        } else {
            byte
        });
    }
    match String::from_utf8(take(&mut *bytes)) {
        Ok(text) => Some(text.into()),
        Err(error) => {
            *bytes = error.into_bytes();
            None
        }
    }
}

/// The value of a hexadecimal digit, in any case.
pub(crate) fn hex(digit: u8) -> Option<u8> {
    let digit = char::from(digit).to_digit(16)?;
    u8::try_from(digit).ok()
}

#[cfg(test)]
mod tests {
    use crate::Algorithm::{Sha1, Sha256, Sha512};
    use crate::testing::item;
    use crate::{Item, Reason, read_text};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    /// `JBSWY3DPEHPK3PXP`
    const HELLO: &[u8] = b"Hello!\xde\xad\xbe\xef";

    fn hello(name: &str, account: &str) -> Item {
        item(name, account, HELLO, Sha1, 6, 30)
    }

    /// The one entry of a link.
    fn entry(link: &str) -> Item {
        let mut found = read_text(link).unwrap();
        assert!(found.refused.is_empty(), "{link}: {:?}", found.refused);
        assert_eq!((found.entries.len(), found.part), (1, None), "{link}");
        found.entries.remove(0)
    }

    /// The name and reason with which a link is refused.
    fn refusal(link: &str) -> (Option<String>, Reason) {
        let mut found = read_text(link).unwrap();
        assert!(found.entries.is_empty(), "{link}");
        assert_eq!(found.refused.len(), 1, "{link}");
        let refused = found.refused.remove(0);
        assert_eq!(refused.position, 1);
        (refused.name.map(|name| name.to_string()), refused.reason)
    }

    #[test]
    fn examples_of_the_key_uri_format() {
        assert_eq!(
            entry("otpauth://totp/Example:alice@google.com?secret=JBSWY3DPEHPK3PXP&issuer=Example"),
            hello("Example", "alice@google.com")
        );
        assert_eq!(
            entry(
                "otpauth://totp/ACME%20Co:john.doe@email.com?secret=HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ&issuer=ACME%20Co&algorithm=SHA1&digits=6&period=30"
            ),
            item(
                "ACME Co",
                "john.doe@email.com",
                b"\x3d\xc6\xca\xa4\x82\x4a\x6d\x28\x87\x67\xb2\x33\x1e\x20\xb4\x31\x66\xcb\x85\xd9",
                Sha1,
                6,
                30
            )
        );
        for (label, name, account) in [
            ("Example:alice@gmail.com", "Example", "alice@gmail.com"),
            ("Provider1:Alice%20Smith", "Provider1", "Alice Smith"),
            (
                "Big%20Corporation%3A%20alice%40bigco.com",
                "Big Corporation",
                "alice@bigco.com",
            ),
        ] {
            let link = format!("otpauth://totp/{label}?secret=JBSWY3DPEHPK3PXP");
            assert_eq!(entry(&link), hello(name, account));
        }
    }

    #[test]
    fn names_of_real_links() {
        for (link, name, account) in [
            // The issuer wins over the label.
            ("Work:alex?issuer=GitHub&", "GitHub", "alex"),
            (
                "alex@example.com?issuer=GitHub&",
                "GitHub",
                "alex@example.com",
            ),
            ("GitHub:alex?issuer=&", "GitHub", "alex"),
            // No issuer at all.
            ("alex@example.com?", "alex@example.com", ""),
            (":alex?", "alex", ""),
            ("GitHub:?", "GitHub", ""),
            ("?issuer=GitHub&", "GitHub", ""),
            ("?", "", ""),
            // Only the first colon counts, and only one that was encoded once.
            ("GitHub:a:b?", "GitHub", "a:b"),
            ("GitHub%3Aa:b?", "GitHub", "a:b"),
            ("GitHub%3aa%3Ab?", "GitHub", "a:b"),
            ("Git%253AHub?", "Git%3AHub", ""),
            // Characters that broke other apps.
            (
                "A%20(test)%3Aalex%20(work)?issuer=A%20(test)&",
                "A (test)",
                "alex (work)",
            ),
            ("A/B:alex?issuer=A%2FB&", "A/B", "alex"),
            (
                "Caf%C3%A9:alex+a@example.com?issuer=Caf%c3%a9+Bar&",
                "Café+Bar",
                "alex+a@example.com",
            ),
            ("Café:Lệ?", "Café", "Lệ"),
            ("Hub:alex?issuer=a%26b%3Dc=d&", "a&b=c=d", "alex"),
        ] {
            let link = format!("otpauth://totp/{link}secret=JBSWY3DPEHPK3PXP");
            assert_eq!(entry(&link), hello(name, account), "{link}");
        }
    }

    #[test]
    fn letter_case_and_spaces_do_not_matter() {
        for link in [
            " otpauth://totp/A:b?secret=jbswy3dpehpk3pxp",
            "\r\n\totpauth://totp/A:b?secret=JBSWY3DPEHPK3PXP \n",
            "OTPAUTH://TOTP/A:b?SECRET=JBSWY3DPEHPK3PXP&Issuer=A",
            "otpauth://Totp/A:b?Secret=jbsw%20y3dp-ehpk 3pxp%3D%3D&ALGORITHM=sha1&Digits=6&PERIOD=30",
            "otpauth://totp/A:b?%73ecret=JBSWY3DPEHPK3PXP====",
            // Written by authenticator.cc.
            "otpauth://1/A:b?secret=JBSWY3DPEHPK3PXP&issuer=A",
        ] {
            assert_eq!(entry(link), hello("A", "b"), "{link}");
        }
    }

    #[test]
    fn settings() {
        for (query, algorithm, digits, period) in [
            ("", Sha1, 6, 30),
            ("&algorithm=SHA256&digits=8&period=60", Sha256, 8, 60),
            ("&algorithm=sha512&digits=7&period=1", Sha512, 7, 1),
            ("&period=300", Sha1, 6, 300),
        ] {
            let link = format!("otpauth://totp/A:b?secret=JBSWY3DPEHPK3PXP{query}");
            let expected = item("A", "b", HELLO, algorithm, digits, period);
            assert_eq!(entry(&link), expected, "{link}");
        }
    }

    #[test]
    fn unknown_parameters_are_ignored() {
        for query in [
            "image=a%20b&image=%zz",
            "counter=5",
            "&&",
            "%ff=1",
            "=",
            "digit=9",
        ] {
            let link = format!("otpauth://totp/A:b?{query}&secret=JBSWY3DPEHPK3PXP&{query}");
            assert_eq!(entry(&link), hello("A", "b"), "{link}");
        }
    }

    #[test]
    fn escaped_separators_and_spaces_do_not_hide_a_parameter() {
        let secret = "secret=JBSWY3DPEHPK3PXP";
        for separator in [
            "&amp;",
            "&AMP;",
            "&#38;",
            "&#038;",
            "&#x26;",
            "&amp;amp;",
            "&amp%3B",
            "& ",
            "&%20",
            "&amp; ",
        ] {
            let link = ["totp/A:b?image=a", secret, "digits=8", "period=60"].join(separator);
            let link = format!("otpauth://{link}{separator}algorithm=SHA256");
            assert_eq!(entry(&link), item("A", "b", HELLO, Sha256, 8, 60), "{link}");
        }
        for (query, reason) in [
            ("&amp;digits=5", Reason::Digits),
            ("&amp;digits", Reason::Digits),
            ("&digits=6&amp;digits=8", Reason::Unreadable),
            ("&#38;period=30& period=30", Reason::Unreadable),
            ("&amp;secret=GEZDGNBV", Reason::Unreadable),
            // Only the name is repaired, never a value.
            (";digits=8", Reason::Secret),
            ("&digits=8;period=60", Reason::Digits),
        ] {
            let link = format!("otpauth://totp/A:b?{secret}{query}");
            assert_eq!(refusal(&link), (Some("A".to_owned()), reason), "{link}");
        }
        for (issuer, name) in [
            ("C&amp;D", "C"),
            ("C;D", "C;D"),
            ("C;digits=8", "C;digits=8"),
            ("C%26amp;D", "C&amp;D"),
        ] {
            let link = format!("otpauth://totp/A:b?{secret}&issuer={issuer}");
            assert_eq!(entry(&link), hello(name, "b"), "{link}");
        }
    }

    #[test]
    fn what_is_not_supported_is_refused_with_its_reason() {
        for (link, reason) in [
            (
                "hotp/A:b?secret=JBSWY3DPEHPK3PXP&counter=0",
                Reason::Counter,
            ),
            ("HOTP/A:b?secret=JBSWY3DPEHPK3PXP", Reason::Counter),
            ("steam/A:b?secret=JBSWY3DPEHPK3PXP", Reason::Steam),
            ("motp/A:b?secret=JBSWY3DPEHPK3PXP", Reason::UnknownType),
            ("2/A:b?secret=JBSWY3DPEHPK3PXP", Reason::UnknownType),
            ("/A:b?secret=JBSWY3DPEHPK3PXP", Reason::UnknownType),
            ("totp/A:b", Reason::Secret),
            ("totp/A:b?issuer=A", Reason::Secret),
            ("totp/A:b?secret", Reason::Secret),
            ("totp/A:b?secret=", Reason::Secret),
            ("totp/A:b?secret=%3D", Reason::Secret),
            ("totp/A:b?secret=JBSWY3DPEHPK3PX1", Reason::Secret),
            ("totp/A:b?secret=JBSW+Y3DP", Reason::Secret),
            // Cut off in the middle.
            ("totp/A:b?secret=JBSWY3DPE", Reason::Secret),
            ("totp/A:b?secret=%ff", Reason::Unreadable),
            // Hexadecimal, as authenticator.cc writes it.
            ("totp/A:b?secret=48656c6c6f21deadbeef", Reason::Secret),
        ] {
            let link = format!("otpauth://{link}");
            assert_eq!(refusal(&link), (Some("A".to_owned()), reason), "{link}");
        }
        let long = "A".repeat(207);
        for (query, reason) in [
            ("algorithm=MD5", Reason::Algorithm),
            ("algorithm=SHA224", Reason::Algorithm),
            ("algorithm=SHA384", Reason::Algorithm),
            ("algorithm=GOST3411_2012_256", Reason::Algorithm),
            ("algorithm=", Reason::Algorithm),
            ("algorithm", Reason::Algorithm),
            ("algorithm=%ff", Reason::Unreadable),
            ("digits=5", Reason::Digits),
            ("digits=9", Reason::Digits),
            ("digits=0", Reason::Digits),
            ("digits=262", Reason::Digits), // 256 + 6
            ("digits=-6", Reason::Digits),
            ("digits=+6", Reason::Digits),
            ("digits=six", Reason::Digits),
            ("digits=6.0", Reason::Digits),
            ("digits=", Reason::Digits),
            ("period=0", Reason::Period),
            ("period=301", Reason::Period),
            ("period=65566", Reason::Period), // 65,536 + 30
            ("period=30s", Reason::Period),
            ("period=", Reason::Period),
        ] {
            let link = format!("otpauth://totp/A:b?secret=JBSWY3DPEHPK3PXP&{query}");
            assert_eq!(refusal(&link), (Some("A".to_owned()), reason), "{link}");
        }
        let link = format!("otpauth://totp/A:b?secret={long}");
        assert_eq!(refusal(&link), (Some("A".to_owned()), Reason::TooLong));
    }

    #[test]
    fn a_known_parameter_given_twice_is_unreadable() {
        for query in [
            "secret=JBSWY3DPEHPK3PXP",
            "SECRET=GEZDGNBV",
            "issuer=A&Issuer=A",
            "algorithm=SHA1&algorithm=SHA1",
            "digits=6&digits=8",
            "digits=6&digits=8&period=30",
            "period=30&period=",
        ] {
            let link = format!("otpauth://totp/A:b?secret=JBSWY3DPEHPK3PXP&{query}");
            assert_eq!(
                refusal(&link),
                (Some("A".to_owned()), Reason::Unreadable),
                "{link}"
            );
        }
    }

    #[test]
    fn two_links_on_one_line_are_unreadable() {
        let second = "totp/Mail:alex?secret=MZXW6YTB";
        for first in [
            "GitHub:alex?secret=GEZDGNBV&issuer=GitHub",
            "GitHub:alex?secret=GEZDGNBV&image=a",
            "GitHub:alex?secret=GEZDGNBV",
            "GitHub:alex",
        ] {
            for between in ["", " ", ",", "\u{2028}"] {
                for scheme in ["otpauth://", "OTPAuth://", "otpauth-migration://"] {
                    let link = format!("otpauth://totp/{first}{between}{scheme}{second}");
                    assert_eq!(refusal(&link), (None, Reason::Unreadable), "{link}");
                }
            }
        }
        // An encoded one is part of the name.
        assert_eq!(
            entry("otpauth://totp/A:b?secret=JBSWY3DPEHPK3PXP&issuer=otpauth%3A%2F%2F"),
            hello("otpauth://", "b")
        );
    }

    #[test]
    fn names_with_wrong_percent_signs_are_unreadable() {
        for label in ["100%", "%4", "%zz", "%+1", "%ff", "%c3", "%c3%28"] {
            let link = format!("otpauth://totp/{label}?secret=JBSWY3DPEHPK3PXP");
            assert_eq!(refusal(&link), (None, Reason::Unreadable), "{link}");
            let link = format!("otpauth://totp/A:b?secret=JBSWY3DPEHPK3PXP&issuer={label}");
            assert_eq!(refusal(&link), (None, Reason::Unreadable), "{link}");
        }
    }

    #[test]
    fn long_names_are_refused() {
        let link = |name: &str, account: &str| {
            format!("otpauth://totp/{name}:{account}?secret=JBSWY3DPEHPK3PXP")
        };
        let (most, more) = ("é".repeat(512), "é".repeat(512) + "a");
        assert_eq!(entry(&link(&most, &most)), hello(&most, &most));
        assert_eq!(refusal(&link(&more, "b")), (None, Reason::TooLong));
        assert_eq!(
            refusal(&link("A", &more)),
            (Some("A".to_owned()), Reason::TooLong)
        );
    }
}
