//! Exports of Google Authenticator, `otpauth-migration://`. Google has not documented them:
//! this is what its app writes.

use base64ct::{Base64Unpadded, Encoding};
use zeroize::Zeroizing;

use crate::found::{Algorithm, Error, Found, Item, Otp, Part, Reason, Refusal, entry, names};
use crate::link::{decode, parameters};
use crate::protobuf::{Message, Value};

/// Reads what stands after `otpauth-migration://`.
pub(crate) fn read(export: &str) -> Result<Found, Error> {
    let (place, query) = export.split_once('?').unwrap_or((export, ""));
    if !place.eq_ignore_ascii_case("offline") {
        return Err(Error::NotRecognised);
    }
    let ([Some(data)], false) = parameters(query, ["data"]) else {
        return Err(Error::Damaged);
    };
    let data = decode(data).ok_or(Error::Damaged)?;
    let data = data.trim_end_matches('=').bytes();
    // A `+` that was not encoded can arrive as a space.
    let data = data.map(|byte| if byte == b' ' { b'+' } else { byte });
    let mut data: Zeroizing<Vec<u8>> = Zeroizing::new(data.collect());
    let message = Base64Unpadded::decode_in_place(&mut data).map_err(|_| Error::Damaged)?;
    read_message(message)
}

fn read_message(message: &[u8]) -> Result<Found, Error> {
    let mut found = Found::default();
    let [mut version, mut count, mut index, mut export] = [None; 4];
    let mut fields = Message(message);
    while let Some((field, value)) = fields.next_field()? {
        let place = match field {
            1 => {
                found.add(read_account(bytes(value)?)?)?;
                continue;
            }
            // Only 1 is known. Another one is read the same way.
            2 => &mut version,
            3 => &mut count,
            4 => &mut index,
            5 => &mut export,
            _ => continue,
        };
        set(place, number(value)?)?;
    }

    // Google writes the id last, and also writes numbers that are 0. If the id is
    // missing, the end is missing, and accounts may be too.
    let export = export.ok_or(Error::Damaged)?;
    let count = u31(count.unwrap_or(0))?;
    let index = u31(index.unwrap_or(0))?;
    if index >= count {
        return Err(Error::Damaged);
    }
    // The lowest 32 bits, as everywhere in protobuf.
    let [a, b, c, d, ..] = export.to_le_bytes();
    let export = i32::from_le_bytes([a, b, c, d]);
    found.part = Some(Part {
        export,
        index,
        count,
    });
    Ok(found)
}

/// A field given twice, or with another kind of value, is `Damaged`.
fn read_account(account: &[u8]) -> Result<Result<Item, Refusal>, Error> {
    let [mut secret, mut name, mut issuer] = [None; 3];
    let [mut algorithm, mut digits, mut kind] = [None; 3];
    let mut fields = Message(account);
    while let Some((field, value)) = fields.next_field()? {
        match field {
            1 => set(&mut secret, bytes(value)?)?,
            2 => set(&mut name, bytes(value)?)?,
            3 => set(&mut issuer, bytes(value)?)?,
            4 => set(&mut algorithm, number(value)?)?,
            5 => set(&mut digits, number(value)?)?,
            6 => set(&mut kind, number(value)?)?,
            _ => {}
        }
    }

    let text = |bytes: Option<_>| str::from_utf8(bytes.unwrap_or_default());
    let (Ok(name), Ok(issuer)) = (text(name), text(issuer)) else {
        return Ok(Err((None, Reason::Unreadable)));
    };
    // `GitHub:alex`. The part before the colon can also belong to the account.
    let (issuer, account) = match name.split_once(':') {
        Some((before, after)) if issuer.trim().is_empty() || issuer.trim() == before.trim() => {
            (before, after)
        }
        _ => (issuer, name),
    };
    let otp = settings(secret.unwrap_or_default(), algorithm, digits, kind);
    Ok(entry(names(issuer, account), otp))
}

/// 0 is what protobuf gives for a field that is missing.
fn settings(
    secret: &[u8],
    algorithm: Option<u64>,
    digits: Option<u64>,
    kind: Option<u64>,
) -> Result<Otp, Reason> {
    match kind.unwrap_or(0) {
        0 | 2 => {}
        1 => return Err(Reason::Counter),
        _ => return Err(Reason::UnknownType),
    }
    Ok(Otp {
        secret: secret.to_vec().into(),
        algorithm: match algorithm.unwrap_or(0) {
            0 | 1 => Algorithm::Sha1,
            2 => Algorithm::Sha256,
            3 => Algorithm::Sha512,
            _ => return Err(Reason::Algorithm),
        },
        digits: match digits.unwrap_or(0) {
            0 | 1 => 6,
            2 => 8,
            _ => return Err(Reason::Digits),
        },
        // An export has no field for it: the app knows no other.
        period: 30,
    })
}

fn set<T>(place: &mut Option<T>, value: T) -> Result<(), Error> {
    match place.replace(value) {
        None => Ok(()),
        Some(_) => Err(Error::Damaged),
    }
}

fn number(value: Value<'_>) -> Result<u64, Error> {
    match value {
        Value::Number(number) => Ok(number),
        _ => Err(Error::Damaged),
    }
}

fn bytes(value: Value<'_>) -> Result<&[u8], Error> {
    match value {
        Value::Bytes(bytes) => Ok(bytes),
        _ => Err(Error::Damaged),
    }
}

/// A 32-bit number of protobuf that is not negative.
fn u31(number: u64) -> Result<u32, Error> {
    let number = i32::try_from(number).map_err(|_| Error::Damaged)?;
    Ok(number.unsigned_abs())
}

#[cfg(test)]
mod tests {
    use base64ct::{Base64, Base64Unpadded, Encoding};

    use crate::Algorithm::{Sha1, Sha256, Sha512};
    use crate::testing::item;
    use crate::{Error, Found, Part, Reason, read_text};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn varint(mut number: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        while number > 127 {
            bytes.push(number.to_le_bytes()[0] | 128);
            number >>= 7;
        }
        bytes.push(number.to_le_bytes()[0]);
        bytes
    }

    fn number(field: u64, number: u64) -> Vec<u8> {
        [varint(field << 3), varint(number)].concat()
    }

    fn bytes(field: u64, bytes: &[u8]) -> Vec<u8> {
        let length = u64::try_from(bytes.len()).unwrap();
        [&varint(field << 3 | 2), &varint(length), bytes].concat()
    }

    /// An account as Google Authenticator writes it, with all its fields.
    fn account(secret: &[u8], name: &str, issuer: &str, numbers: [u64; 3]) -> Vec<u8> {
        let [algorithm, digits, kind] = numbers;
        let fields = [
            bytes(1, secret),
            bytes(2, name.as_bytes()),
            bytes(3, issuer.as_bytes()),
            number(4, algorithm),
            number(5, digits),
            number(6, kind),
        ];
        bytes(1, &fields.concat())
    }

    /// `[version, size, index, id]`
    fn end([version, size, index, id]: [u64; 4]) -> Vec<u8> {
        let fields = [
            number(2, version),
            number(3, size),
            number(4, index),
            number(5, id),
        ];
        fields.concat()
    }

    fn link(message: &[u8]) -> String {
        let data = Base64::encode_string(message);
        let data = data.replace('+', "%2B").replace('/', "%2F");
        format!(
            "otpauth-migration://offline?data={}",
            data.replace('=', "%3D")
        )
    }

    fn read(message: &[u8]) -> Result<Found, Error> {
        read_text(&link(message))
    }

    fn github() -> Vec<u8> {
        account(b"one", "GitHub:alex", "GitHub", [1, 1, 2])
    }

    fn part(export: i32, index: u32, count: u32) -> Option<Part> {
        Some(Part {
            export,
            index,
            count,
        })
    }

    #[test]
    fn one_account() {
        let found = read(&[github(), end([1, 1, 0, 77])].concat()).unwrap();
        assert_eq!(
            found,
            Found {
                entries: vec![item("GitHub", "alex", b"one", Sha1, 6, 30)],
                refused: Vec::new(),
                part: part(77, 0, 1),
                unread: Vec::new(),
            }
        );
    }

    #[test]
    fn ten_accounts_in_their_order() {
        let mut message = Vec::new();
        for at in 0..10 {
            message.extend(account(&[at], &format!("user {at}"), "Site", [1, 1, 2]));
        }
        message.extend(end([1, 2, 1, 5]));
        let found = read(&message).unwrap();
        let expected = (0..10).map(|at| item("Site", &format!("user {at}"), &[at], Sha1, 6, 30));
        assert_eq!(found.entries, expected.collect::<Vec<_>>());
        assert_eq!((found.refused, found.part), (Vec::new(), part(5, 1, 2)));
    }

    #[test]
    fn what_cannot_be_imported_is_named() {
        let message = [
            account(b"1", "a", "Sha256", [2, 2, 2]),
            account(b"2", "a", "Hotp", [1, 1, 1]),
            account(b"3", "a", "Md5", [4, 1, 2]),
            account(b"4", "a", "Sha512", [3, 0, 0]),
            account(b"5", "a", "New algorithm", [5, 1, 2]),
            account(b"6", "a", "New digits", [1, 3, 2]),
            account(b"7", "a", "New type", [1, 1, 3]),
            account(b"", "a", "No secret", [1, 1, 2]),
            account(&[7; 129], "a", "Long secret", [1, 1, 2]),
            // 2^32 + 1 is not 1.
            account(b"8", "a", "Large", [(1 << 32) + 1, 1, 2]),
            account(b"9", "a", "Usual", [0, 0, 0]),
            bytes(1, &[]),
            end([1, 1, 0, 5]),
        ];
        let found = read(&message.concat()).unwrap();
        assert_eq!(
            found.entries,
            [
                item("Sha256", "a", b"1", Sha256, 8, 30),
                item("Sha512", "a", b"4", Sha512, 6, 30),
                item("Usual", "a", b"9", Sha1, 6, 30),
            ]
        );
        let refused = found.refused.iter();
        let refused = refused.map(|refused| {
            let name = refused.name.as_ref().map_or("", |name| name.as_str());
            (refused.position, name, refused.reason)
        });
        assert_eq!(
            refused.collect::<Vec<_>>(),
            [
                (2, "Hotp", Reason::Counter),
                (3, "Md5", Reason::Algorithm),
                (5, "New algorithm", Reason::Algorithm),
                (6, "New digits", Reason::Digits),
                (7, "New type", Reason::UnknownType),
                (8, "No secret", Reason::Secret),
                (9, "Long secret", Reason::TooLong),
                (10, "Large", Reason::Algorithm),
                (12, "", Reason::Secret),
            ]
        );
    }

    #[test]
    fn names() {
        for (name, issuer, expected, account_name) in [
            ("GitHub:alex", "GitHub", "GitHub", "alex"),
            ("GitHub: alex", " GitHub", "GitHub", "alex"),
            ("alex", "GitHub", "GitHub", "alex"),
            ("GitHub:alex", "", "GitHub", "alex"),
            ("alex", "", "alex", ""),
            // The part before the colon is not the issuer, so it stays.
            ("Work:alex", "GitHub", "GitHub", "Work:alex"),
            ("GitHub:a:b", "GitHub", "GitHub", "a:b"),
            ("a%3Ab", "", "a%3Ab", ""),
            ("Lệ (nhà)", "Café/Bar", "Café/Bar", "Lệ (nhà)"),
            ("", "", "", ""),
        ] {
            let entry = account(b"1", name, issuer, [1, 1, 2]);
            let found = read(&[entry, end([1, 1, 0, 5])].concat()).unwrap();
            assert_eq!(
                found.entries,
                [item(expected, account_name, b"1", Sha1, 6, 30)],
                "{name}, {issuer}"
            );
        }
    }

    #[test]
    fn a_name_that_is_not_utf_8_is_unreadable() {
        let fields = [bytes(1, b"1"), bytes(2, b"\xff"), number(6, 2)];
        let message = [bytes(1, &fields.concat()), github(), end([1, 1, 0, 5])];
        let found = read(&message.concat()).unwrap();
        assert_eq!(found.entries.len(), 1);
        let [refused] = &found.refused[..] else {
            panic!("one is refused");
        };
        assert_eq!((refused.position, &refused.name), (1, &None));
        assert_eq!(refused.reason, Reason::Unreadable);
    }

    #[test]
    fn parts_of_two_exports_can_be_told_apart() {
        let read = |end_of| read(&[github(), end(end_of)].concat()).unwrap().part;
        assert_eq!(read([1, 2, 0, 1000]), part(1000, 0, 2));
        assert_eq!(read([1, 2, 1, 1000]), part(1000, 1, 2));
        // Negative ids are written with 64 bits, and shorter ones by some libraries.
        assert_eq!(read([1, 2, 1, u64::MAX - 999]), part(-1000, 1, 2));
        assert_eq!(read([1, 2, 1, (1 << 32) - 1000]), part(-1000, 1, 2));
    }

    /// The id is the last field, so a message without it may lack accounts too.
    #[test]
    fn an_export_that_is_cut_off_is_damaged() {
        let last = end([1, 3, 2, u64::MAX - 999]);
        let message = [github(), github(), github(), last].concat();
        assert_eq!(read(&message).unwrap().entries.len(), 3);
        for length in 0..message.len() {
            assert_eq!(read(&message[..length]), Err(Error::Damaged), "{length}");
        }
        let link = link(&message);
        // The padding at the end is not needed.
        let link = link.trim_end_matches("%3D");
        for length in "otpauth-migration://offline?data=".len()..link.len() {
            let (cut, _) = link.split_at_checked(length).unwrap();
            assert_eq!(read_text(cut), Err(Error::Damaged), "{length}");
        }
        assert_eq!(read_text(link).unwrap().entries.len(), 3);
    }

    #[test]
    fn the_place_of_a_part() {
        let place = |end: Vec<u8>| read(&[github(), end].concat()).map(|found| found.part);
        // A 0 can be left out.
        let without_index = [number(2, 1), number(3, 2), number(5, 9)].concat();
        assert_eq!(place(without_index), Ok(part(9, 0, 2)));
        // The version is not known to matter.
        assert_eq!(place(end([2, 1, 0, 9])), Ok(part(9, 0, 1)));
        assert_eq!(
            place(end([1, i32::MAX.unsigned_abs().into(), 0, 9])),
            Ok(part(9, 0, 0x7fff_ffff))
        );
        for (size, index) in [
            (0, 0),
            (1, 1),
            (2, 3),
            (u64::MAX, 0),
            (1 << 31, 0),
            (2, u64::MAX),
            ((1 << 32) + 1, 0),
        ] {
            assert_eq!(
                place(end([1, size, index, 9])),
                Err(Error::Damaged),
                "{index} of {size}"
            );
        }
        assert_eq!(
            place([number(2, 1), number(4, 0), number(5, 9)].concat()),
            Err(Error::Damaged)
        );
    }

    #[test]
    fn malformed_messages_are_damaged() {
        let last = end([1, 1, 0, 5]);
        for (name, message) in [
            (
                "a length over the end",
                [github(), last.clone(), vec![0x0a, 9, 1]].concat(),
            ),
            (
                "an account with a length over its end",
                [bytes(1, &[0x0a, 9, 1]), last.clone()].concat(),
            ),
            (
                "a number of 11 bytes",
                [
                    github(),
                    number(2, 1),
                    vec![0x18],
                    vec![0x80; 10],
                    vec![1],
                    number(5, 5),
                ]
                .concat(),
            ),
            (
                "the size twice",
                [github(), last.clone(), number(3, 1)].concat(),
            ),
            (
                "the id twice",
                [github(), last.clone(), number(5, 5)].concat(),
            ),
            (
                "a secret twice",
                [
                    bytes(1, &[bytes(1, b"1"), bytes(1, b"2")].concat()),
                    last.clone(),
                ]
                .concat(),
            ),
            (
                "a type twice",
                [
                    bytes(1, &[bytes(1, b"1"), number(6, 1), number(6, 2)].concat()),
                    last.clone(),
                ]
                .concat(),
            ),
            (
                "an account that is a number",
                [number(1, 5), last.clone()].concat(),
            ),
            (
                "a size that is bytes",
                [github(), bytes(3, &[1]), number(5, 5)].concat(),
            ),
            (
                "a secret that is a number",
                [bytes(1, &number(1, 5)), last.clone()].concat(),
            ),
            (
                "a type that is bytes",
                [
                    bytes(1, &[bytes(1, b"1"), bytes(6, &[2])].concat()),
                    last.clone(),
                ]
                .concat(),
            ),
        ] {
            assert_eq!(read(&message), Err(Error::Damaged), "{name}");
        }
    }

    #[test]
    fn unknown_fields_are_skipped() {
        let unknown = [
            number(9, 7),
            [vec![0x51], vec![1; 8]].concat(), // 10: 64 bits
            bytes(11, b"new"),
            vec![0x63, 0x08, 1, 0x64], // 12: a group
            vec![0x6d, 1, 2, 3, 4],    // 13: 32 bits
        ]
        .concat();
        // The counter and the unique id are not needed.
        let entry = [
            bytes(1, b"1"),
            bytes(2, b"alex"),
            unknown.clone(),
            number(7, 3),
            bytes(8, b"id"),
        ];
        let message = [
            unknown.clone(),
            bytes(1, &entry.concat()),
            end([1, 1, 0, 5]),
            unknown,
        ];
        let found = read(&message.concat()).unwrap();
        assert_eq!(found.entries, [item("alex", "", b"1", Sha1, 6, 30)]);
        assert_eq!((found.refused, found.part), (Vec::new(), part(5, 0, 1)));
    }

    #[test]
    fn data_in_every_spelling() {
        // Its base64 has both `+` and `/`, and padding.
        let entry = account(b"12\xfb\xef\xbe\xff\xff\xff", "alex", "GitHub", [1, 1, 2]);
        let message = [entry, end([1, 1, 0, 5])].concat();
        let (padded, unpadded) = (
            Base64::encode_string(&message),
            Base64Unpadded::encode_string(&message),
        );
        assert!(padded.contains('+') && padded.contains('/') && padded.ends_with('='));
        let expected = read(&message).unwrap();
        assert_eq!(expected.entries.len(), 1);
        for text in [
            format!("otpauth-migration://offline?data={padded}"),
            format!("otpauth-migration://offline?data={unpadded}"),
            format!(
                "otpauth-migration://offline?data={}",
                unpadded.replace('+', " ")
            ),
            format!(
                "otpauth-migration://offline?data={}",
                unpadded.replace('+', "%20")
            ),
            format!(
                " OTPAUTH-MIGRATION://Offline?x=1&DATA={} \r\n",
                unpadded.replace('+', "%2b").replace('/', "%2f")
            ),
        ] {
            assert_eq!(read_text(&text).as_ref(), Ok(&expected), "{text}");
        }
        let start = "otpauth-migration://offline";
        for text in [
            start.to_owned(),
            format!("{start}?"),
            format!("{start}?data="),
            format!("{start}?data=="),
            format!("{start}?data={padded}*"),
            format!("{start}?data=*{padded}"),
            format!("{start}?data=%ff{padded}"),
            format!("{start}?data={unpadded}&data={unpadded}"),
        ] {
            assert_eq!(read_text(&text), Err(Error::Damaged), "{text}");
        }
        for text in [
            "otpauth-migration://",
            "otpauth-migration://online?data=CgA",
        ] {
            assert_eq!(read_text(text), Err(Error::NotRecognised), "{text}");
        }
    }

    #[test]
    fn at_most_2000_accounts() {
        let accounts = |count| [github().repeat(count), end([1, 1, 0, 5])].concat();
        assert_eq!(read(&accounts(2000)).unwrap().entries.len(), 2000);
        assert_eq!(read(&accounts(2001)), Err(Error::TooLarge));
    }
}
