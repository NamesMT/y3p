//! Our own export without encryption, as JSON: section 3 of `spec/export.md`. Whoever opens
//! one got it from somewhere, so it is as foreign as any other file.

use serde_json::Value;
use zeroize::Zeroizing;

use crate::base32;
use crate::found::{
    Algorithm, Earlier, EntryKind, Error, Extra, Found, Item, Lack, Look, MAX_EARLIER, Otp, Reason,
    RecoveryCode, Refusal, Secret,
};
use crate::json::{present, text};

pub(crate) fn is_export(file: &Value) -> bool {
    file.get("format").and_then(Value::as_str) == Some("y3p-export")
}

pub(crate) fn read(file: &Value) -> Result<Found, Error> {
    match file.get("version").and_then(Value::as_u64) {
        Some(1) => {}
        Some(2..) => return Err(Error::NeedsNewerVersion),
        Some(0) | None => return Err(Error::Damaged),
    }
    let entries = file.get("entries").and_then(Value::as_array);
    let mut found = Found::default();
    for entry in entries.ok_or(Error::Damaged)? {
        for item in read_entry(entry) {
            found.add(item)?;
        }
    }
    Ok(found)
}

/// Usually one. After a merge an entry can have secrets of another type too: each type becomes
/// an entry of its own, because a new entry has only those of its type.
fn read_entry(entry: &Value) -> Vec<Result<Item, Refusal>> {
    let name = present(entry, "name").and_then(Value::as_str);
    let refusal = |reason| {
        let name = name.map(|name| name.to_owned().into());
        vec![Err((name, reason))]
    };
    let own = match entry.get("type").and_then(Value::as_str) {
        Some("code") => EntryKind::Code,
        Some("password") => EntryKind::Password,
        Some("token") => EntryKind::Token,
        _ => return refusal(Reason::UnknownType),
    };
    let mut items = vec![];
    for kind in [EntryKind::Code, EntryKind::Password, EntryKind::Token] {
        match read_kind(entry, kind, kind == own) {
            Ok(Some(item)) => items.push(Ok(item)),
            Ok(None) => {}
            Err(reason) => return refusal(reason),
        }
    }
    items
}

/// `None` if there is nothing of this type, and the entry is of another one.
fn read_kind(entry: &Value, kind: EntryKind, is_own: bool) -> Result<Option<Item>, Reason> {
    let owned = |key| {
        let value = text(entry, key).ok_or(Reason::Unreadable)?;
        Ok((!value.is_empty()).then(|| Zeroizing::new(value.to_owned())))
    };
    let secret = match kind {
        EntryKind::Code => match present(entry, "code") {
            Some(code) => Some(Secret::Otp(settings(code)?)),
            None => None,
        },
        EntryKind::Password => owned("password")?.map(Secret::Password),
        EntryKind::Token => owned("token")?.map(Secret::Token),
    };
    let passkey = match (kind, present(entry, "passkey")) {
        (EntryKind::Password, Some(value)) => {
            Some(crate::passkey::own(value).ok_or(Reason::Unreadable)?)
        }
        _ => None,
    };
    let (mut earlier, mut left_out) = earlier(entry, kind, is_own)?;
    let mut codes = vec![];
    let mut lacks = vec![];
    if is_own {
        codes = recovery_codes(list(entry, "recoveryCodes")?)?;
        let mut lists = vec![];
        for version in list(entry, "earlierRecoveryCodes")? {
            lists.push(recovery_codes(list(version, "codes")?)?);
        }
        if kind == EntryKind::Token {
            // Only after a merge of two types. A new token takes none.
            if !codes.is_empty() || !lists.is_empty() {
                lacks.push(Lack::Fields);
            }
            codes.clear();
        } else {
            left_out = left_out.saturating_add(lists.len().saturating_sub(MAX_EARLIER));
            lists.truncate(MAX_EARLIER);
            earlier.extend(lists.into_iter().map(Earlier::RecoveryCodes));
        }
    }
    let has_code = |version| matches!(version, &Earlier::Secret(Secret::Otp(_)));
    if secret.is_none() && earlier.iter().any(has_code) {
        // An old code would be in use again: unlike a text, a code cannot be empty.
        return Err(Reason::Secret);
    }
    if !is_own && passkey.is_none() && secret.is_none() && earlier.is_empty() {
        return Ok(None);
    }

    let (mut websites, mut subdomains) = (vec![], vec![]);
    // A token has none.
    if kind != EntryKind::Token {
        for website in list(entry, "websites")? {
            let address = website.get("address").and_then(Value::as_str);
            websites.push(address.ok_or(Reason::Unreadable)?.to_owned().into());
            let with_subdomains = website.get("subdomains").and_then(Value::as_bool);
            subdomains.push(with_subdomains.ok_or(Reason::Unreadable)?);
        }
    }
    let hue = present(entry, "iconHue").map(|hue| {
        let hue = hue.as_u64().and_then(|hue| u16::try_from(hue).ok());
        hue.filter(|hue| *hue < 360).ok_or(Reason::Unreadable)
    });
    Ok(Some(Item {
        name: owned("name")?.unwrap_or_default(),
        account: owned("account")?,
        notes: if is_own { owned("notes")? } else { None },
        websites,
        secret: secret.unwrap_or(Secret::Missing(kind)),
        extra: Some(Extra {
            passkey,
            recovery_codes: codes,
            subdomains,
            look: Some(Look {
                icon: owned("icon")?,
                icon_hue: hue.transpose()?,
            }),
            expires_on: if kind == EntryKind::Token {
                match present(entry, "expiresOn") {
                    Some(date) => {
                        let day = date.as_str().and_then(day);
                        Some(day.ok_or(Reason::Unreadable)?)
                    }
                    None => None,
                }
            } else {
                None
            },
            in_trash: entry.get("inTrash").and_then(Value::as_bool) == Some(true),
            archived: false,
            earlier,
            left_out,
            lacks,
        }),
    }))
}

/// The days since 1970 of a date as `YYYY-MM-DD`. A year over 9999 has a `+` and six digits.
pub(crate) fn day(date: &str) -> Option<u32> {
    let (year, rest) = match date.strip_prefix('+') {
        Some(long) => long.split_at_checked(6)?,
        None => date.split_at_checked(4)?,
    };
    let (month, day) = rest.strip_prefix('-')?.split_once('-')?;
    let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if month.len() != 2 || day.len() != 2 || ![year, month, day].into_iter().all(is_number) {
        return None;
    }
    let [year, month, day]: [u32; 3] = [year.parse().ok()?, month.parse().ok()?, day.parse().ok()?];
    let is_leap =
        |year: u32| year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let february = if is_leap(year) { 29 } else { 28 };
    let months = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let before = usize::try_from(month.checked_sub(1)?).ok()?;
    if !(1..=*months.get(before)?).contains(&day) || year < 1970 {
        return None;
    }
    let past = year.checked_sub(1)?;
    let leap_days = |year: u32| {
        let without = year.checked_div(4)?.checked_sub(year.checked_div(100)?)?;
        without.checked_add(year.checked_div(400)?)
    };
    let years = year.checked_sub(1970)?.checked_mul(365)?;
    let days = years.checked_add(leap_days(past)?.checked_sub(leap_days(1969)?)?)?;
    let days = days.checked_add(months.iter().take(before).sum())?;
    days.checked_add(day.checked_sub(1)?)
}

/// Those of this type, newest first, and how many were too many. The notes are only in the
/// entry of the own type.
fn earlier(entry: &Value, kind: EntryKind, is_own: bool) -> Result<(Vec<Earlier>, usize), Reason> {
    let (mut secrets, mut notes) = (vec![], vec![]);
    for version in list(entry, "earlier")? {
        let value = version.get("value").ok_or(Reason::Unreadable)?;
        let owned = || {
            let text = value.as_str().ok_or(Reason::Unreadable)?;
            Ok(Zeroizing::new(text.to_owned()))
        };
        match (version.get("field").and_then(Value::as_str), kind) {
            (Some("code"), EntryKind::Code) => {
                secrets.push(Earlier::Secret(Secret::Otp(settings(value)?)));
            }
            (Some("password"), EntryKind::Password) => {
                secrets.push(Earlier::Secret(Secret::Password(owned()?)));
            }
            (Some("token"), EntryKind::Token) => {
                secrets.push(Earlier::Secret(Secret::Token(owned()?)));
            }
            (Some("notes"), _) if is_own => notes.push(Earlier::Notes(owned()?)),
            (Some("code" | "password" | "token" | "notes"), _) => {}
            _ => return Err(Reason::Unreadable),
        }
    }
    let count = |list: &Vec<_>| list.len().saturating_sub(MAX_EARLIER);
    let left_out = count(&secrets).saturating_add(count(&notes));
    secrets.truncate(MAX_EARLIER);
    notes.truncate(MAX_EARLIER);
    secrets.append(&mut notes);
    Ok((secrets, left_out))
}

fn recovery_codes(codes: &[Value]) -> Result<Vec<RecoveryCode>, Reason> {
    let code = |code: &Value| {
        let text = code.get("code").and_then(Value::as_str);
        let text = text.filter(|text| !text.is_empty());
        Some(RecoveryCode {
            text: text?.to_owned().into(),
            used: code.get("used").and_then(Value::as_bool)?,
        })
    };
    let codes = codes.iter().map(code).collect::<Option<_>>();
    codes.ok_or(Reason::Unreadable)
}

/// Nothing gets a usual value: the export always has all four.
fn settings(code: &Value) -> Result<Otp, Reason> {
    let text = |key| code.get(key).and_then(Value::as_str);
    let number = |key| code.get(key).and_then(Value::as_u64);
    Ok(Otp {
        secret: text("secret")
            .and_then(base32::read)
            .ok_or(Reason::Secret)?,
        algorithm: Algorithm::named(text("algorithm").unwrap_or_default())?,
        digits: number("digits")
            .and_then(|digits| u8::try_from(digits).ok())
            .ok_or(Reason::Digits)?,
        period: number("period")
            .and_then(|period| u16::try_from(period).ok())
            .ok_or(Reason::Period)?,
    })
}

fn list<'a>(entry: &'a Value, key: &str) -> Result<&'a [Value], Reason> {
    match present(entry, key) {
        None => Ok(&[]),
        Some(list) => Ok(list.as_array().ok_or(Reason::Unreadable)?),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::testing::refused;
    use crate::{Earlier, EntryKind, Error, Found, Lack, Reason, RecoveryCode, Secret, read_file};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn code() -> Value {
        json!({"secret": "GEZDGNBV", "algorithm": "SHA256", "digits": 8, "period": 60, "link": ""})
    }

    fn entry(change: impl FnOnce(&mut Value)) -> Value {
        let mut entry = json!({
            "type": "password", "complete": true, "name": " Forum ", "account": "alex",
            "websites": [{"address": "https://forum.example", "subdomains": true}],
            "password": "one", "token": null, "expiresOn": null, "code": null, "notes": "two\nlines",
            "icon": "star", "iconHue": 359, "changedAt": null, "inTrash": false,
            "inTrashSince": null, "earlier": [], "new": "of a later version"
        });
        change(&mut entry);
        entry
    }

    fn file(entries: &[Value]) -> Value {
        json!({"format": "y3p-export", "version": 1, "vault": "Home", "entries": entries})
    }

    fn read(file: &Value) -> Result<Found, Error> {
        read_file(file.to_string().as_bytes(), None)
    }

    #[test]
    fn everything_of_an_entry() {
        let found = read(&file(&[entry(|entry| {
            entry["inTrash"] = true.into();
            entry["earlier"] = json!([
                {"field": "notes", "value": "", "changedAt": null, "conflicting": false},
                {"field": "password", "value": "newer"},
                {"field": "password", "value": "older"},
            ]);
        })]))
        .unwrap();
        assert_eq!(found.refused, []);
        let [item] = &found.entries[..] else {
            panic!("{found:?}")
        };
        // As it was in the vault, with its spaces.
        assert_eq!(item.name.as_str(), " Forum ");
        assert_eq!(item.account.as_ref().unwrap().as_str(), "alex");
        assert_eq!(item.notes.as_ref().unwrap().as_str(), "two\nlines");
        assert_eq!(item.websites[0].as_str(), "https://forum.example");
        let password = |text: &str| Secret::Password(text.to_owned().into());
        assert_eq!(item.secret, password("one"));
        let extra = item.extra.as_ref().unwrap();
        assert_eq!(extra.subdomains, [true]);
        let look = extra.look.as_ref().unwrap();
        assert_eq!(look.icon.as_ref().unwrap().as_str(), "star");
        assert_eq!((look.icon_hue, extra.in_trash), (Some(359), true));
        assert_eq!(
            extra.earlier,
            [
                Earlier::Secret(password("newer")),
                Earlier::Secret(password("older")),
                Earlier::Notes(String::new().into()),
            ]
        );
    }

    #[test]
    fn recovery_codes_keep_their_order_and_marks() {
        let codes = |texts: &[&str]| -> Value {
            let code = |text: &&str| json!({"code": text, "used": *text == "blue"});
            texts.iter().map(code).collect()
        };
        let with_codes = entry(|entry| {
            entry["recoveryCodes"] = codes(&["red", "blue"]);
            entry["earlierRecoveryCodes"] =
                json!([{"codes": codes(&["old"]), "changedAt": null, "conflicting": false}]);
        });
        let found = read(&file(std::slice::from_ref(&with_codes))).unwrap();
        let code = |text: &str, used| RecoveryCode {
            text: text.to_owned().into(),
            used,
        };
        let extra = found.entries[0].extra.as_ref().unwrap();
        assert_eq!(
            extra.recovery_codes,
            [code("red", false), code("blue", true)]
        );
        let old = Earlier::RecoveryCodes(vec![code("old", false)]);
        assert_eq!(extra.earlier, [old]);
        assert_eq!(extra.lacks, []);

        // A token cannot have any.
        let mut token = with_codes.clone();
        token["type"] = "token".into();
        token["token"] = "secret".into();
        token["password"] = Value::Null;
        let found = read(&file(&[token])).unwrap();
        let extra = found.entries[0].extra.as_ref().unwrap();
        assert_eq!(extra.lacks, [Lack::Fields]);
        assert!(extra.recovery_codes.is_empty() && extra.earlier.is_empty());

        for (wrong, reason) in [
            (codes(&[""]), Reason::Unreadable),
            (json!([{"code": "red"}]), Reason::Unreadable),
            (json!("red"), Reason::Unreadable),
            (codes(&["x"; 101]), Reason::TooLong),
            (codes(&[&"x".repeat(257)]), Reason::TooLong),
        ] {
            let mut entry = with_codes.clone();
            entry["recoveryCodes"] = wrong;
            let found = read(&file(&[entry])).unwrap();
            assert_eq!(found.refused[0].reason, reason);
        }
    }

    #[test]
    fn a_secret_of_another_type_is_an_entry_of_its_own() {
        let found = read(&file(&[entry(|entry| {
            entry["code"] = code();
            entry["earlier"] = json!([{"field": "token", "value": "old"}]);
        })]))
        .unwrap();
        let kinds: Vec<_> = found
            .entries
            .iter()
            .map(|item| item.secret.kind())
            .collect();
        assert_eq!(
            kinds,
            [EntryKind::Code, EntryKind::Password, EntryKind::Token]
        );
        let notes = found.entries.iter().map(|item| item.notes.is_some());
        assert_eq!(notes.collect::<Vec<_>>(), [false, true, false]);
        assert_eq!(found.entries[2].secret, Secret::Missing(EntryKind::Token));
        assert_eq!(found.entries[2].websites, []);
    }

    #[test]
    fn a_token_and_an_entry_without_a_secret() {
        let found = read(&file(&[
            entry(|entry| {
                entry["type"] = "token".into();
                entry["password"] = Value::Null;
                entry["token"] = "secret".into();
                entry["expiresOn"] = "2027-01-31".into();
            }),
            entry(|entry| entry["password"] = Value::Null),
        ]))
        .unwrap();
        let expires_on = found.entries[0].extra.as_ref().unwrap().expires_on.as_ref();
        assert_eq!(expires_on, Some(&20_849));
        assert_eq!(
            found.entries[1].secret,
            Secret::Missing(EntryKind::Password)
        );
        assert_eq!(found.refused, []);
    }

    #[test]
    fn as_many_versions_as_a_vault_keeps() {
        let versions = |field: &str, count: usize| {
            (0..count)
                .map(|at| json!({"field": field, "value": at.to_string()}))
                .collect::<Vec<_>>()
        };
        let all = [versions("notes", 12), versions("password", 12)].concat();
        let found = read(&file(&[entry(|entry| entry["earlier"] = all.into())])).unwrap();
        let earlier = &found.entries[0].extra.as_ref().unwrap().earlier;
        assert_eq!(earlier.len(), 20);
        assert_eq!(found.entries[0].extra.as_ref().unwrap().left_out, 4);
        assert_eq!(
            earlier[9],
            Earlier::Secret(Secret::Password("9".to_owned().into()))
        );
    }

    #[test]
    fn what_is_wrong_is_refused_by_name() {
        let wrong_code = |key: &str, value: Value| {
            let mut code = code();
            code[key] = value;
            entry(|entry| entry["code"] = code)
        };
        for (entry, reason) in [
            (
                entry(|entry| entry["type"] = "unknown".into()),
                Reason::UnknownType,
            ),
            (
                entry(|entry| entry["type"] = "card".into()),
                Reason::UnknownType,
            ),
            (
                entry(|entry| entry["password"] = 1.into()),
                Reason::Unreadable,
            ),
            (
                entry(|entry| entry["notes"] = json!([])),
                Reason::Unreadable,
            ),
            (
                entry(|entry| entry["iconHue"] = 360.into()),
                Reason::Unreadable,
            ),
            (
                entry(|entry| entry["websites"] = json!(["a"])),
                Reason::Unreadable,
            ),
            (
                entry(|entry| entry["earlier"] = json!([{"field": "card", "value": ""}])),
                Reason::Unreadable,
            ),
            (
                entry(|entry| entry["earlier"] = json!([{"field": "password"}])),
                Reason::Unreadable,
            ),
            (
                entry(|entry| {
                    entry["earlier"] = json!([{"field": "password", "value": "x".repeat(4097)}])
                }),
                Reason::TooLong,
            ),
            (
                entry(|entry| entry["password"] = "x".repeat(4097).into()),
                Reason::TooLong,
            ),
            (
                entry(|entry| entry["icon"] = "x".repeat(65).into()),
                Reason::TooLong,
            ),
            (
                entry(|entry| {
                    entry["type"] = "token".into();
                    entry["password"] = Value::Null;
                    entry["token"] = "x".repeat(65_537).into();
                }),
                Reason::TooLong,
            ),
            (
                entry(|entry| entry["earlier"] = json!([{"field": "code", "value": code()}])),
                Reason::Secret,
            ),
            (
                entry(|entry| {
                    entry["code"] = code();
                    entry["earlier"] = json!([{"field": "code", "value": "GEZDGNBV"}]);
                }),
                Reason::Secret,
            ),
            (wrong_code("secret", "1".into()), Reason::Secret),
            (wrong_code("algorithm", Value::Null), Reason::Algorithm),
            (wrong_code("digits", "8".into()), Reason::Digits),
            (wrong_code("digits", 9.into()), Reason::Digits),
            (wrong_code("period", 0.into()), Reason::Period),
        ] {
            let found = read(&file(std::slice::from_ref(&entry))).unwrap();
            assert_eq!(refused(&found), [(1, Some(" Forum "), reason)], "{entry}");
        }
        let found = read(&file(&[json!(1)])).unwrap();
        assert_eq!(refused(&found), [(1, None, Reason::UnknownType)]);
    }

    #[test]
    fn dates() {
        for (date, wanted) in [
            ("1970-01-01", Some(0)),
            ("2000-02-29", Some(11_016)),
            ("2027-01-02", Some(20_820)),
            ("2100-03-01", Some(47_541)),
            ("+275760-09-13", Some(100_000_000)),
            ("1969-12-31", None),
            ("2027-02-29", None),
            ("2100-02-29", None),
            ("2027-13-01", None),
            ("2027-00-01", None),
            ("2027-01-00", None),
            ("2027", None),
            ("2027-1-1", None),
            ("2027-01-01T00:00:00Z", None),
            ("+2027-01-01", None),
            ("Jan 1, 2027", None),
            ("é027-01-01", None),
            ("", None),
        ] {
            assert_eq!(super::day(date), wanted, "{date}");
        }
    }

    #[test]
    fn versions_of_the_format() {
        let version = |version: Value| {
            let mut file = file(&[]);
            file["version"] = version;
            read(&file)
        };
        assert_eq!(version(1.into()), Ok(Found::default()));
        assert_eq!(version(2.into()), Err(Error::NeedsNewerVersion));
        assert_eq!(version("1".into()), Err(Error::Damaged));
        assert_eq!(
            read(&json!({"format": "y3p-export", "version": 1})),
            Err(Error::Damaged)
        );
    }
}
