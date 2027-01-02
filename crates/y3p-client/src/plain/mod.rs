//! The export without encryption: `spec/export.md`. Its bytes are those of `locals/app/src/backup/plain.ts`.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use serde::Serialize;
use y3p_core::{
    Algorithm, EntryId, EntrySummary, Env, Error, HistoryField, Lock, RevealedVersion,
    SitePasskeyExport, SiteRecoveryCode, Vault,
};
use zeroize::Zeroizing;

use crate::website::website_address;
use crate::{Asked, Typed};

const DAY_MS: u64 = 86_400_000;
/// The last moment that a date of JavaScript can have
const MAX_MS: u64 = 100_000_000 * DAY_MS;

/// All that an entry can have: after a merge of two types, also what its own type does not have.
const FIELDS: [HistoryField; 5] = [
    HistoryField::Otp,
    HistoryField::Password,
    HistoryField::Token,
    HistoryField::Notes,
    HistoryField::SiteRecoveryCodes,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlainFormat {
    /// Everything
    Json,
    /// The passwords
    Csv,
    /// The codes
    Links,
}

/// A file that anybody can read, and what the user has to know before it is written.
pub struct PlainExport {
    pub file: Zeroizing<Vec<u8>>,
    pub parts: PlainParts,
}

/// What is in the file, and what it cannot have. Without secrets.
#[derive(Debug, PartialEq, Eq)]
pub struct PlainParts {
    /// Without the trash
    pub entries: usize,
    pub trash: usize,
    pub codes: usize,
    pub passwords: usize,
    /// Entries whose passkey or recovery codes only JSON can hold
    pub omitted_passkeys: usize,
    pub omitted_recovery_codes: usize,
    pub unreadable_passkeys: Vec<Zeroizing<String>>,
    /// How many in the file have the extra lock
    pub locked: usize,
    /// A value of these does not open.
    pub unreadable: Vec<Zeroizing<String>>,
    /// A later version put something in these that this one does not understand.
    pub left_out: Vec<Zeroizing<String>>,
    /// The same outside of the entries
    pub has_unknown: bool,
}

impl Asked {
    /// Makes the file of the vault as it was when the user was asked. Takes a second, and two if there are
    /// passkeys: the lock key and the private keys each need the password.
    ///
    /// # Errors
    ///
    /// `WrongCredential`, and the others of [`Vault::approve`].
    pub fn export_plain(
        &self,
        env: &impl Env,
        typed: Typed<'_>,
        format: PlainFormat,
    ) -> Result<PlainExport, crate::Error> {
        let lock = self.approve(typed)?.into_lock();
        let list = self.vault.list();
        let with_passkey = list.iter().filter(|entry| entry.site_passkey.is_some());
        let ids: Vec<_> = with_passkey.map(|entry| entry.id).collect();
        let mut passkeys = BTreeMap::new();
        if format == PlainFormat::Json && !ids.is_empty() {
            let approval = self.approve(typed)?;
            let exported = self.vault.export_site_passkeys(approval, &ids)?;
            passkeys.extend(ids.into_iter().zip(exported.into_iter().map(Result::ok)));
        }
        let open = Open {
            vault: &self.vault,
            list,
            lock,
            passkeys,
        };
        Ok(PlainExport {
            parts: open.parts(format)?,
            file: Zeroizing::new(match format {
                PlainFormat::Json => open.json(env)?,
                PlainFormat::Csv => open.csv()?,
                PlainFormat::Links => open.links()?,
            }),
        })
    }
}

/// A vault with all its secrets
struct Open<'a> {
    vault: &'a Vault,
    list: Vec<EntrySummary>,
    lock: Lock,
    passkeys: BTreeMap<EntryId, Option<SitePasskeyExport>>,
}

enum Passkey<'a> {
    None,
    Unreadable,
    Whole(&'a SitePasskeyExport),
}

/// A type that this version knows
fn is_known(entry: &EntrySummary) -> bool {
    (1..=3).contains(&entry.kind)
}

/// Whether a later version put something into it that this one does not understand.
fn is_partly(entry: &EntrySummary) -> bool {
    !is_known(entry) || entry.has_unknown_fields
}

fn current(versions: &[RevealedVersion]) -> Option<&RevealedVersion> {
    versions.iter().find(|version| version.current)
}

impl Open<'_> {
    /// Newest first. Also those with the extra lock.
    fn reveal(
        &self,
        entry: &EntrySummary,
        field: HistoryField,
    ) -> Result<Vec<RevealedVersion>, Error> {
        if !is_known(entry) {
            return Ok(Vec::new());
        }
        self.vault.reveal_locked(&self.lock.entry(entry.id), field)
    }

    /// Whether it has this secret in use, also one that does not open.
    fn has(&self, entry: &EntrySummary, field: HistoryField) -> Result<bool, Error> {
        let versions = self.reveal(entry, field)?;
        Ok(current(&versions).is_some_and(|now| now.unreadable || !now.value.is_empty()))
    }

    /// Whether one of these secrets has a version that does not open.
    fn is_unreadable(
        &self,
        entry: &EntrySummary,
        fields: &[HistoryField],
        only_in_use: bool,
    ) -> Result<bool, Error> {
        for field in fields {
            let versions = self.reveal(entry, *field)?;
            let mut counted = versions.iter().filter(|one| one.current || !only_in_use);
            if counted.any(|version| version.unreadable) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn passkey(&self, entry: &EntrySummary) -> Result<Passkey<'_>, Error> {
        let versions = self.reveal(entry, HistoryField::SitePasskey)?;
        let now = current(&versions);
        if !is_known(entry) || (now.is_none() && entry.site_passkey.is_none()) {
            return Ok(Passkey::None);
        }
        let exported = self.passkeys.get(&entry.id).and_then(Option::as_ref);
        Ok(match exported {
            Some(exported) if now.is_some_and(|now| !now.unreadable) => Passkey::Whole(exported),
            _ => Passkey::Unreadable,
        })
    }

    fn parts(&self, format: PlainFormat) -> Result<PlainParts, Error> {
        use HistoryField::{Notes, Otp, Password, SitePasskey, SiteRecoveryCodes};
        let is_json = format == PlainFormat::Json;
        let mut parts = PlainParts {
            entries: 0,
            trash: 0,
            codes: 0,
            passwords: 0,
            omitted_passkeys: 0,
            omitted_recovery_codes: 0,
            unreadable_passkeys: Vec::new(),
            locked: 0,
            unreadable: Vec::new(),
            left_out: Vec::new(),
            has_unknown: self.vault.has_unknown_outside_entries(),
        };
        let add = |count: &mut usize, is_one: bool| {
            *count = count.saturating_add(usize::from(is_one));
        };
        for entry in &self.list {
            if is_partly(entry) {
                parts.left_out.push(entry.name.clone());
            }
            if !is_known(entry) {
                continue;
            }
            let is_here = entry.in_trash.is_none();
            let has_code = is_here && self.has(entry, Otp)?;
            let has_password = is_here && self.has(entry, Password)?;
            let (is_meant, is_damaged) = match format {
                PlainFormat::Json => (true, self.is_unreadable(entry, &FIELDS, false)?),
                PlainFormat::Csv => (
                    has_password,
                    self.is_unreadable(entry, &[Password, Notes], true)?,
                ),
                PlainFormat::Links => (has_code, self.is_unreadable(entry, &[Otp], true)?),
            };
            if is_meant && is_damaged {
                parts.unreadable.push(entry.name.clone());
            }
            let is_in_file = is_json || !is_damaged;
            add(&mut parts.entries, is_here);
            add(&mut parts.trash, !is_here);
            let counts_codes = format != PlainFormat::Links || is_in_file;
            add(&mut parts.codes, has_code && counts_codes);
            let counts_passwords = format != PlainFormat::Csv || is_in_file;
            add(&mut parts.passwords, has_password && counts_passwords);
            let has_lock = entry.locked || !entry.sealed.is_empty();
            add(&mut parts.locked, is_meant && is_in_file && has_lock);
            if is_json {
                if matches!(self.passkey(entry)?, Passkey::Unreadable) {
                    parts.unreadable_passkeys.push(entry.name.clone());
                }
            } else if is_here {
                let has_passkey =
                    entry.site_passkey.is_some() || !self.reveal(entry, SitePasskey)?.is_empty();
                add(&mut parts.omitted_passkeys, has_passkey);
                let has_recovery_codes = self.has(entry, SiteRecoveryCodes)?;
                add(&mut parts.omitted_recovery_codes, has_recovery_codes);
            }
        }
        Ok(parts)
    }

    fn links(&self) -> Result<Vec<u8>, Error> {
        let mut file = String::new();
        for entry in self.list.iter().filter(|entry| entry.in_trash.is_none()) {
            let versions = self.reveal(entry, HistoryField::Otp)?;
            if let Some(now) = current(&versions)
                && let Some(settings) = settings_of(now)
            {
                file.push_str(&link(entry, &settings));
                file.push('\n');
            }
        }
        Ok(file.into_bytes())
    }

    fn csv(&self) -> Result<Vec<u8>, Error> {
        let mut file = "name,url,username,password,note\r\n".to_owned();
        for entry in self.list.iter().filter(|entry| entry.in_trash.is_none()) {
            let passwords = self.reveal(entry, HistoryField::Password)?;
            let notes = self.reveal(entry, HistoryField::Notes)?;
            let password = current(&passwords).filter(|now| !now.value.is_empty());
            let notes = current(&notes);
            let Some(password) = password else { continue };
            // No row if one of its values does not open.
            if notes.is_some_and(|notes| notes.unreadable) {
                continue;
            }
            // One for each website, because no other program takes several in one row.
            let urls = entry.websites.iter().map(|(address, _)| {
                website_address(address).unwrap_or_else(|| address.to_string())
            });
            let mut urls: Vec<_> = urls.collect();
            if urls.is_empty() {
                urls.push(String::new());
            }
            for url in urls {
                let row = [
                    entry.name.as_str(),
                    &url,
                    entry
                        .account
                        .as_ref()
                        .map_or("", |account| account.as_str()),
                    &password.value,
                    notes.map_or("", |notes| notes.value.as_str()),
                ];
                file.push_str(&row.map(quoted).join(","));
                file.push_str("\r\n");
            }
        }
        Ok(file.into_bytes())
    }

    fn json(&self, env: &impl Env) -> Result<Vec<u8>, Error> {
        let entries = self.list.iter().map(|entry| self.entry(entry));
        let entries = entries.collect::<Result<Vec<_>, _>>()?;
        let has_unknown = self.vault.has_unknown_outside_entries();
        let export = Export {
            format: "y3p-export",
            version: 1,
            exported_at: date(env.now_ms()),
            vault: self.vault.name(),
            complete: !has_unknown && entries.iter().all(|entry| entry.complete),
            entries,
        };
        let mut file = serde_json::to_vec_pretty(&export).map_err(|_| Error::OutOfMemory)?;
        file.push(b'\n');
        Ok(file)
    }

    fn entry(&self, entry: &EntrySummary) -> Result<Entry, Error> {
        let [otp, password, token, notes, codes] = FIELDS.map(|field| self.reveal(entry, field));
        let (otp, password, token, notes, codes) = (otp?, password?, token?, notes?, codes?);
        let all = [&otp, &password, &token, &notes, &codes];
        let mut all = all.into_iter().flatten();
        let text = |versions: &[RevealedVersion]| {
            let text = current(versions).map(|now| now.value.clone());
            text.filter(|text| !text.is_empty())
        };
        let passkey = self.passkey(entry)?;
        let fields = [
            ("code", &otp),
            ("password", &password),
            ("token", &token),
            ("notes", &notes),
        ];
        let earlier = fields.into_iter().flat_map(|(field, versions)| {
            earlier_in(versions).map(move |version| Earlier {
                field,
                value: match settings_of(version) {
                    Some(settings) => EarlierValue::Code(settings),
                    None => EarlierValue::Text(version.value.clone()),
                },
                changed_at: date(version.stamp.tick >> 16),
                conflicting: version.conflicting,
            })
        });
        let earlier_codes = earlier_in(&codes).map(|version| EarlierCodes {
            codes: codes_of(version).unwrap_or_default(),
            changed_at: date(version.stamp.tick >> 16),
            conflicting: version.conflicting,
        });
        let websites = entry.websites.iter();
        let websites = websites.map(|(address, subdomains)| Website {
            address: address.clone(),
            subdomains: *subdomains,
        });
        Ok(Entry {
            kind: match entry.kind {
                1 => "code",
                2 => "password",
                3 => "token",
                _ => "unknown",
            },
            complete: !matches!(passkey, Passkey::Unreadable)
                && !is_partly(entry)
                && !all.any(|version| version.unreadable),
            name: entry.name.clone(),
            account: entry.account.clone(),
            websites: websites.collect(),
            password: text(&password),
            passkey: match passkey {
                Passkey::Whole(exported) => Some(SitePasskey::of(exported)),
                _ => None,
            },
            token: text(&token),
            expires_on: entry.token_expiry.and_then(day),
            code: current(&otp).and_then(settings_of).map(|settings| Code {
                link: link(entry, &settings),
                settings,
            }),
            notes: text(&notes),
            icon: entry.icon.clone(),
            icon_hue: entry.icon_hue,
            changed_at: entry.last_change.and_then(|(at, _)| date(at)),
            in_trash: entry.in_trash.is_some(),
            in_trash_since: entry.in_trash.and_then(date),
            recovery_codes: current(&codes).and_then(codes_of),
            earlier_recovery_codes: earlier_codes.collect(),
            earlier: earlier.collect(),
        })
    }
}

fn earlier_in(versions: &[RevealedVersion]) -> impl Iterator<Item = &RevealedVersion> {
    versions
        .iter()
        .filter(|version| !version.current && !version.unreadable)
}

type Text = Zeroizing<String>;

// The names and their order are those of the file.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Export {
    format: &'static str,
    version: u8,
    exported_at: Option<String>,
    vault: Text,
    complete: bool,
    entries: Vec<Entry>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    #[serde(rename = "type")]
    kind: &'static str,
    complete: bool,
    name: Text,
    account: Option<Text>,
    websites: Vec<Website>,
    password: Option<Text>,
    passkey: Option<SitePasskey>,
    token: Option<Text>,
    expires_on: Option<String>,
    code: Option<Code>,
    notes: Option<Text>,
    icon: Option<Text>,
    icon_hue: Option<u16>,
    changed_at: Option<String>,
    in_trash: bool,
    in_trash_since: Option<String>,
    recovery_codes: Option<Vec<RecoveryCode>>,
    earlier_recovery_codes: Vec<EarlierCodes>,
    earlier: Vec<Earlier>,
}

#[derive(Serialize)]
struct Website {
    address: Text,
    subdomains: bool,
}

#[derive(Serialize)]
struct Settings {
    secret: Text,
    algorithm: &'static str,
    digits: u8,
    period: u16,
}

#[derive(Serialize)]
struct Code {
    #[serde(flatten)]
    settings: Settings,
    link: Text,
}

#[derive(Serialize)]
struct RecoveryCode {
    code: Text,
    used: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EarlierCodes {
    codes: Vec<RecoveryCode>,
    changed_at: Option<String>,
    conflicting: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Earlier {
    field: &'static str,
    value: EarlierValue,
    changed_at: Option<String>,
    conflicting: bool,
}

#[derive(Serialize)]
#[serde(untagged)]
enum EarlierValue {
    Code(Settings),
    Text(Text),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SitePasskey {
    credential_id: String,
    algorithm: &'static str,
    private_key: Text,
    prf_secret: Option<Text>,
    counter: &'static str,
    rp_id: String,
    user_handle: String,
    user_name: Text,
    user_display_name: Text,
    created_at: Option<String>,
}

impl SitePasskey {
    fn of(exported: &SitePasskeyExport) -> Self {
        let info = &exported.info;
        Self {
            credential_id: base64url(&info.credential_id),
            algorithm: "ES256",
            private_key: base64url(&exported.private_key).into(),
            prf_secret: (exported.prf_secret.as_ref()).map(|secret| base64url(secret).into()),
            counter: if exported.counts_by_time {
                "time"
            } else {
                "zero"
            },
            rp_id: info.rp_id.clone(),
            user_handle: base64url(&info.user_handle),
            user_name: info.user_name.clone(),
            user_display_name: info.display_name.clone(),
            created_at: date(info.created_ms),
        }
    }
}

fn base64url(bytes: &[u8]) -> String {
    use base64ct::{Base64UrlUnpadded, Encoding};
    Base64UrlUnpadded::encode_string(bytes)
}

fn codes_of(version: &RevealedVersion) -> Option<Vec<RecoveryCode>> {
    let codes = version.recovery_codes.as_ref()?.iter();
    let codes: Vec<_> = codes
        .map(|SiteRecoveryCode { text, used, .. }| RecoveryCode {
            code: text.clone(),
            used: *used,
        })
        .collect();
    (!codes.is_empty()).then_some(codes)
}

/// Nothing without a setup key
fn settings_of(version: &RevealedVersion) -> Option<Settings> {
    let (algorithm, digits, period) = version.otp?;
    let settings = Settings {
        secret: version.value.clone(),
        algorithm: match algorithm {
            Algorithm::Sha1 => "SHA1",
            Algorithm::Sha256 => "SHA256",
            Algorithm::Sha512 => "SHA512",
        },
        digits,
        period,
    };
    (!settings.secret.is_empty()).then_some(settings)
}

fn link(entry: &EntrySummary, settings: &Settings) -> Text {
    let name = entry.name.as_str();
    let account = entry
        .account
        .as_ref()
        .map_or("", |account| account.as_str());
    // The first colon in it ends the name. `issuer` has the name as it is.
    let label = [name, account].map(|part| encoded(&part.replace(':', " ")));
    let label: Vec<_> = label.into_iter().filter(|part| !part.is_empty()).collect();
    let Settings {
        secret,
        algorithm,
        digits,
        period,
    } = settings;
    let issuer = if name.is_empty() {
        String::new()
    } else {
        format!("&issuer={}", encoded(name))
    };
    format!(
        "otpauth://totp/{}?secret={}&algorithm={algorithm}&digits={digits}&period={period}{issuer}",
        label.join(":"),
        secret.as_str(),
    )
    .into()
}

/// As `encodeURIComponent` of JavaScript.
fn encoded(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            encoded.push(byte.into());
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn quoted(text: &str) -> String {
    // What `\s` is in JavaScript
    let is_space = |char: char| char == '\u{feff}' || (char.is_whitespace() && char != '\u{85}');
    if text.contains([',', '"', '\r', '\n'])
        || text.starts_with(is_space)
        || text.ends_with(is_space)
    {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// As `toISOString` of JavaScript. Nothing for a time that no calendar has.
fn date(ms: u64) -> Option<String> {
    let day = day(ms.checked_div(DAY_MS)?)?;
    if ms > MAX_MS {
        return None;
    }
    let ms = ms.checked_rem(DAY_MS)?;
    let part = |size: u64, count: u64| ms.checked_div(size)?.checked_rem(count);
    let (hour, minute, second) = (part(3_600_000, 24)?, part(60_000, 60)?, part(1000, 60)?);
    let ms = part(1, 1000)?;
    Some(format!("{day}T{hour:02}:{minute:02}:{second:02}.{ms:03}Z"))
}

/// Of a day that is counted since 1970
fn day(since_1970: u64) -> Option<String> {
    let mut days = i64::try_from(since_1970).ok()?;
    if since_1970 > MAX_MS.checked_div(DAY_MS)? {
        return None;
    }
    // After "days_from_civil" of Howard Hinnant: years begin in March, and 400 of them have 146,097 days.
    days = days.checked_add(719_468)?;
    let era = days.checked_div(146_097)?;
    let of_era = days.checked_rem(146_097)?;
    let leap = (of_era.checked_div(1460)?)
        .checked_sub(of_era.checked_div(36_524)?)?
        .checked_add(of_era.checked_div(146_096)?)?;
    let year = of_era.checked_sub(leap)?.checked_div(365)?;
    let before = (year.checked_mul(365)?)
        .checked_add(year.checked_div(4)?)?
        .checked_sub(year.checked_div(100)?)?;
    let of_year = of_era.checked_sub(before)?;
    let month = (of_year.checked_mul(5)?).checked_add(2)?.checked_div(153)?;
    let first = (month.checked_mul(153)?).checked_add(2)?.checked_div(5)?;
    let day = of_year.checked_sub(first)?.checked_add(1)?;
    let (month, next) = if month < 10 {
        (month.checked_add(3)?, 0)
    } else {
        (month.checked_sub(9)?, 1)
    };
    let year = era.checked_mul(400)?.checked_add(year)?.checked_add(next)?;
    Some(if year > 9999 {
        format!("+{year:06}-{month:02}-{day:02}")
    } else {
        format!("{year:04}-{month:02}-{day:02}")
    })
}
