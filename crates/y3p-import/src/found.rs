//! What a text or a file held, in the same form for every source.

use std::fmt;

use zeroize::Zeroizing;

// Our own limit, not one of the core: a hostile file cannot make an endless list.
const MAX_ENTRIES: usize = 2000;
// The limits of the core, because a vault takes nothing larger.
const MAX_SECRET_BYTES: usize = 128;
const MAX_NAME_BYTES: usize = 1024;
const MAX_ACCOUNT_BYTES: usize = 1024;
const MAX_PASSWORD_BYTES: usize = 4 * 1024;
const MAX_NOTES_BYTES: usize = 64 * 1024;
const MAX_TOKEN_BYTES: usize = 64 * 1024;
const MAX_ICON_BYTES: usize = 64;
const MAX_RECOVERY_CODES: usize = 100;
const MAX_RECOVERY_CODE_BYTES: usize = 256;
/// What a vault keeps of each secret, without the one in use.
pub(crate) const MAX_EARLIER: usize = 10;
pub(crate) const MAX_ADDRESS_BYTES: usize = 2 * 1024;
pub(crate) const MAX_WEBSITES: usize = 100;

/// Everything that was found. Nothing is left out without a word: what cannot be
/// imported is in `refused`.
#[derive(Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub struct Found {
    pub entries: Vec<Item>,
    pub refused: Vec<Refused>,
    /// Only for an export of Google Authenticator.
    pub part: Option<Part>,
    /// The names of columns of a list of passwords that have values and are not read. Of a file
    /// of Bitwarden also those of its lists.
    pub unread: Vec<Zeroizing<String>>,
}

/// An entry that a vault can take.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub struct Item {
    /// The issuer, or the account if there is none. Empty if there is neither.
    pub name: Zeroizing<String>,
    pub account: Option<Zeroizing<String>>,
    pub notes: Option<Zeroizing<String>>,
    pub websites: Vec<Zeroizing<String>>,
    pub secret: Secret,
    /// Only from our own export and from Bitwarden.
    pub extra: Option<Extra>,
}

/// The secret in use, or its kind if the entry has none in use.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub enum Secret {
    Otp(Otp),
    /// Exactly as it stands in the file.
    Password(Zeroizing<String>),
    Token(Zeroizing<String>),
    /// An entry of our own export that has none in use.
    Missing(EntryKind),
}

/// What an entry holds, even when its secret is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub enum EntryKind {
    Code,
    Password,
    Token,
}

impl Secret {
    pub fn kind(&self) -> EntryKind {
        match self {
            Self::Otp(_) => EntryKind::Code,
            Self::Password(_) => EntryKind::Password,
            Self::Token(_) => EntryKind::Token,
            Self::Missing(kind) => *kind,
        }
    }
}

/// What only some files say about an entry.
#[derive(Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub struct Extra {
    /// In a login, with or without a password.
    pub passkey: Option<crate::Passkey>,
    /// Of the website, in its order. Only from our own export.
    pub recovery_codes: Vec<RecoveryCode>,
    /// Of each website, whether its subdomains count too.
    pub subdomains: Vec<bool>,
    /// `None` if the file says nothing about it.
    pub look: Option<Look>,
    /// In days since 1970.
    pub expires_on: Option<u32>,
    pub in_trash: bool,
    /// The user has put it aside in the other app.
    pub archived: bool,
    /// Newest first for each field, and at most as many as a vault keeps. They can be empty.
    pub earlier: Vec<Earlier>,
    /// How many more there were.
    pub left_out: usize,
    /// What else of it stays behind. Each at most once.
    pub lacks: Vec<Lack>,
}

/// A code for signing in without the second step.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub struct RecoveryCode {
    pub text: Zeroizing<String>,
    pub used: bool,
}

/// The picture of an entry.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub struct Look {
    pub icon: Option<Zeroizing<String>>,
    /// 0 to 359.
    pub icon_hue: Option<u16>,
}

/// A part of an entry that could not be imported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub enum Lack {
    /// Fields that the user has made.
    Fields,
    Passkeys,
    /// Websites that are a regular expression, or on which nothing may be filled in.
    WebsiteRules,
}

/// A version that is not in use any more.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub enum Earlier {
    Notes(Zeroizing<String>),
    /// Of the kind of the entry.
    Secret(Secret),
    RecoveryCodes(Vec<RecoveryCode>),
}

/// What a one-time code is calculated from.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub struct Otp {
    /// 1 to 128 bytes.
    pub secret: Zeroizing<Vec<u8>>,
    pub algorithm: Algorithm,
    /// 6 to 8.
    pub digits: u8,
    /// In seconds, 1 to 300.
    pub period: u16,
}

/// The hash function for a one-time code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}

impl Algorithm {
    /// Reads a name like `SHA1`, in any case.
    pub(crate) fn named(name: &str) -> Result<Self, Reason> {
        match &*name.to_ascii_uppercase() {
            "SHA1" => Ok(Self::Sha1),
            "SHA256" => Ok(Self::Sha256),
            "SHA512" => Ok(Self::Sha512),
            _ => Err(Reason::Algorithm),
        }
    }
}

/// An entry that cannot be imported.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub struct Refused {
    /// Counts from 1 in the order of the file. In a backup of authenticator.cc the accounts
    /// have an `index` instead, and that is their order.
    pub position: usize,
    /// `None` if it has no name, or none that can be shown.
    pub name: Option<Zeroizing<String>>,
    pub reason: Reason,
}

/// Why one entry was refused while the rest could still be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub enum Reason {
    /// Its codes count uses, not time (HOTP).
    Counter,
    Steam,
    Algorithm,
    Digits,
    Period,
    /// Missing or not readable.
    Secret,
    UnknownType,
    /// An entry of a list of passwords has none.
    NoPassword,
    /// Its only secret is an unreadable or unsupported passkey.
    Passkey,
    Note,
    Card,
    Identity,
    SshKey,
    /// A bank account, a driver's license or a passport.
    Document,
    TooLong,
    Unreadable,
}

/// One QR code of a Google Authenticator export. The numbers are as they stand in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub struct Part {
    /// The same in all parts of one export.
    pub export: i32,
    /// Counts from 0, and is below `count`.
    pub index: u32,
    pub count: u32,
}

/// Why nothing at all could be read. No variant carries data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "answer", derive(serde::Serialize, serde::Deserialize))]
pub enum Error {
    /// The input matches none of the formats this crate reads.
    NotRecognised,
    /// The code belongs to a recovery kit.
    RecoveryKit,
    /// The backup is encrypted and no password was supplied.
    NeedsPassword,
    /// Only the account that it is from can open it, so no password helps.
    OnlyForAccount,
    /// The supplied password could not open the backup.
    WrongPassword,
    /// The export or backup uses a newer version of its format.
    NeedsNewerVersion,
    /// The input exceeds a size or count limit.
    TooLarge,
    /// The format is recognised but the contents are malformed.
    Damaged,
    /// Memory could not be reserved.
    OutOfMemory,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotRecognised => "not recognised",
            Self::RecoveryKit => "code of a recovery kit",
            Self::NeedsPassword => "needs a password",
            Self::OnlyForAccount => "opens only in its account",
            Self::WrongPassword => "wrong password",
            Self::NeedsNewerVersion => "needs a newer version of y3p",
            Self::TooLarge => "too large",
            Self::Damaged => "damaged",
            Self::OutOfMemory => "out of memory",
        })
    }
}

impl std::error::Error for Error {}

/// Why one entry cannot be imported, with its name if that is known.
pub(crate) type Refusal = (Option<Zeroizing<String>>, Reason);

impl Found {
    /// Takes the next entry of the file, after checking it against the limits.
    pub(crate) fn add(&mut self, read: Result<Item, Refusal>) -> Result<(), Error> {
        let before = self.entries.len().saturating_add(self.refused.len());
        if before >= MAX_ENTRIES {
            return Err(Error::TooLarge);
        }
        let checked = read.and_then(|item| match wrong_item(&item) {
            Some(reason) => Err((Some(item.name), reason)),
            None => Ok(item),
        });
        match checked {
            Ok(item) => self.entries.push(item),
            Err((name, reason)) => self.refused.push(Refused {
                position: before.saturating_add(1),
                name: name.filter(|name| (1..=MAX_NAME_BYTES).contains(&name.len())),
                reason,
            }),
        }
        Ok(())
    }

    /// How many there are, if this keeps to what the readers promise. What another process gave can be
    /// anything.
    #[cfg(feature = "answer")]
    pub(crate) fn checked_count(&self) -> Option<usize> {
        let count = self.entries.len().checked_add(self.refused.len())?;
        let mut positions: Vec<_> = self.refused.iter().map(|one| one.position).collect();
        positions.sort_unstable();
        let is_in_order = positions.is_sorted_by(|one, next| one < next)
            && positions
                .iter()
                .all(|position| (1..=count).contains(position));
        let is_short = |name: &Zeroizing<String>| name.len() <= MAX_NAME_BYTES;
        let is_right = count <= MAX_ENTRIES
            && is_in_order
            && self.entries.iter().all(|item| wrong_item(item).is_none())
            && self.entries.iter().all(has_few_versions)
            && self.refused.iter().flat_map(|one| &one.name).all(is_short)
            && self.part.is_none_or(|part| part.index < part.count);
        is_right.then_some(count)
    }
}

/// At most as many as a vault keeps, of the notes, the recovery codes and the secret.
#[cfg(feature = "answer")]
fn has_few_versions(item: &Item) -> bool {
    let extra = item.extra.as_ref();
    extra.is_none_or(|extra| extra.earlier.len() <= MAX_EARLIER.saturating_mul(3))
}

/// Why no vault can take this entry.
fn wrong_item(item: &Item) -> Option<Reason> {
    let is_over = |text: &Option<Zeroizing<String>>, limit| {
        text.as_ref().is_some_and(|text| text.len() > limit)
    };
    if matches!(&item.secret, Secret::Password(password) if password.is_empty()) {
        return Some(Reason::NoPassword);
    }
    let reason = wrong(&item.secret).or_else(|| wrong_extra(item.extra.as_ref()?));
    let is_too_long = item.name.len() > MAX_NAME_BYTES
        || is_over(&item.account, MAX_ACCOUNT_BYTES)
        || is_over(&item.notes, MAX_NOTES_BYTES)
        || item.websites.len() > MAX_WEBSITES
        || item
            .websites
            .iter()
            .any(|website| website.len() > MAX_ADDRESS_BYTES);
    reason.or(is_too_long.then_some(Reason::TooLong))
}

fn wrong(secret: &Secret) -> Option<Reason> {
    match secret {
        Secret::Otp(otp) if !(6..=8).contains(&otp.digits) => Some(Reason::Digits),
        Secret::Otp(otp) if !(1..=300).contains(&otp.period) => Some(Reason::Period),
        Secret::Otp(otp) if otp.secret.is_empty() => Some(Reason::Secret),
        Secret::Otp(otp) if otp.secret.len() > MAX_SECRET_BYTES => Some(Reason::TooLong),
        Secret::Password(text) if text.len() > MAX_PASSWORD_BYTES => Some(Reason::TooLong),
        Secret::Token(text) if text.len() > MAX_TOKEN_BYTES => Some(Reason::TooLong),
        _ => None,
    }
}

fn wrong_extra(extra: &Extra) -> Option<Reason> {
    let is_over = |text: &Option<Zeroizing<String>>, limit| {
        text.as_ref().is_some_and(|text| text.len() > limit)
    };
    if (extra.look.as_ref()).is_some_and(|look| is_over(&look.icon, MAX_ICON_BYTES)) {
        return Some(Reason::TooLong);
    }
    let are_wrong = |codes: &[RecoveryCode]| {
        let is_long = |code: &RecoveryCode| code.text.len() > MAX_RECOVERY_CODE_BYTES;
        let is_wrong = codes.len() > MAX_RECOVERY_CODES || codes.iter().any(is_long);
        is_wrong.then_some(Reason::TooLong)
    };
    if let Some(reason) = are_wrong(&extra.recovery_codes) {
        return Some(reason);
    }
    extra.earlier.iter().find_map(|version| match version {
        Earlier::Notes(notes) => (notes.len() > MAX_NOTES_BYTES).then_some(Reason::TooLong),
        Earlier::Secret(secret) => wrong(secret),
        Earlier::RecoveryCodes(codes) => are_wrong(codes),
    })
}

type Names = (Zeroizing<String>, Option<Zeroizing<String>>);

/// The name and account of an entry, without the spaces around them.
pub(crate) fn names(issuer: &str, account: &str) -> Names {
    let (name, account) = match (issuer.trim(), account.trim()) {
        ("", account) => (account, ""),
        both => both,
    };
    let account = (!account.is_empty()).then(|| account.to_owned().into());
    (name.to_owned().into(), account)
}

/// An entry without notes and websites.
pub(crate) fn entry((name, account): Names, otp: Result<Otp, Reason>) -> Result<Item, Refusal> {
    match otp {
        Ok(otp) => Ok(Item {
            name,
            account,
            notes: None,
            websites: Vec::new(),
            secret: Secret::Otp(otp),
            extra: None,
        }),
        Err(reason) => Err((Some(name), reason)),
    }
}

#[cfg(test)]
mod tests {
    use zeroize::Zeroizing;

    use super::{Algorithm, Error, Found, Item, Reason, Refusal, names};
    use crate::testing::{item, otp};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn text(length: usize) -> Zeroizing<String> {
        "x".repeat(length).into()
    }

    fn plain() -> Item {
        item("GitHub", "alex", b"secret", Algorithm::Sha1, 6, 30)
    }

    /// The reason why this change of a good entry is refused, and its name.
    fn refusal(change: impl FnOnce(&mut Item)) -> Option<Refusal> {
        let mut item = plain();
        change(&mut item);
        let mut found = Found::default();
        found.add(Ok(item)).unwrap();
        assert_eq!(found.entries.len() + found.refused.len(), 1);
        found.refused.pop().map(|refused| {
            assert_eq!(refused.position, 1);
            (refused.name, refused.reason)
        })
    }

    #[test]
    fn limits_are_those_of_the_core() {
        use y3p_core::limits;
        assert_eq!(super::MAX_SECRET_BYTES, limits::MAX_OTP_SECRET_BYTES);
        assert_eq!(super::MAX_NAME_BYTES, limits::MAX_NAME_BYTES);
        assert_eq!(super::MAX_ACCOUNT_BYTES, limits::MAX_ACCOUNT_BYTES);
        assert_eq!(super::MAX_PASSWORD_BYTES, limits::MAX_PASSWORD_BYTES);
        assert_eq!(super::MAX_TOKEN_BYTES, limits::MAX_TOKEN_BYTES);
        assert_eq!(super::MAX_ICON_BYTES, limits::MAX_ICON_BYTES);
        assert_eq!(super::MAX_NOTES_BYTES, limits::MAX_NOTES_BYTES);
        assert_eq!(super::MAX_ADDRESS_BYTES, limits::MAX_ADDRESS_BYTES);
        assert_eq!(super::MAX_WEBSITES, limits::MAX_WEBSITES);
    }

    #[test]
    fn what_a_vault_takes_is_an_entry() {
        assert_eq!(refusal(|_| {}), None);
        assert_eq!(refusal(|item| item.name = text(0)), None);
        assert_eq!(refusal(|item| item.name = text(1024)), None);
        assert_eq!(refusal(|item| item.account = Some(text(1024))), None);
        assert_eq!(refusal(|item| item.notes = Some(text(65_536))), None);
        assert_eq!(refusal(|item| item.websites = vec![text(2048)]), None);
        assert_eq!(refusal(|item| item.websites = vec![text(1); 100]), None);
        for length in [1, 128] {
            assert_eq!(
                refusal(|item| otp(item).secret = vec![7; length].into()),
                None
            );
        }
        for digits in 6..=8 {
            assert_eq!(refusal(|item| otp(item).digits = digits), None);
        }
        for period in [1, 300] {
            assert_eq!(refusal(|item| otp(item).period = period), None);
        }
    }

    #[test]
    fn what_no_vault_takes_is_refused_by_name() {
        let refused = |reason| Some((Some("GitHub".to_owned().into()), reason));
        let too_long = refused(Reason::TooLong);
        assert_eq!(refusal(|item| item.account = Some(text(1025))), too_long);
        assert_eq!(refusal(|item| item.notes = Some(text(65_537))), too_long);
        assert_eq!(
            refusal(|item| item.websites = vec![text(1), text(2049)]),
            too_long
        );
        assert_eq!(refusal(|item| item.websites = vec![text(1); 101]), too_long);
        assert_eq!(
            refusal(|item| otp(item).secret = vec![7; 129].into()),
            too_long
        );
        assert_eq!(
            refusal(|item| otp(item).secret = Vec::new().into()),
            refused(Reason::Secret)
        );
        for digits in [0, 5, 9, 255] {
            let result = refusal(|item| otp(item).digits = digits);
            assert_eq!(result, refused(Reason::Digits));
        }
        for period in [0, 301, u16::MAX] {
            let result = refusal(|item| otp(item).period = period);
            assert_eq!(result, refused(Reason::Period));
        }
        // Too long to be shown.
        assert_eq!(
            refusal(|item| item.name = text(1025)),
            Some((None, Reason::TooLong))
        );
    }

    #[test]
    fn positions_count_all_entries() {
        let mut found = Found::default();
        found.add(Err((None, Reason::Steam))).unwrap();
        found.add(Ok(plain())).unwrap();
        found.add(Err((Some(text(0)), Reason::Counter))).unwrap();
        let refused = found.refused.iter();
        let refused: Vec<_> = refused.map(|r| (r.position, &r.name, r.reason)).collect();
        assert_eq!(
            refused,
            [(1, &None, Reason::Steam), (3, &None, Reason::Counter)]
        );
    }

    #[test]
    fn at_most_2000_entries() {
        let mut found = Found::default();
        for _ in 0..1000 {
            found.add(Ok(plain())).unwrap();
            found.add(Err((None, Reason::Counter))).unwrap();
        }
        assert_eq!(found.add(Ok(plain())), Err(Error::TooLarge));
        assert_eq!(
            found.add(Err((None, Reason::Counter))),
            Err(Error::TooLarge)
        );
    }

    #[test]
    fn an_entry_without_an_issuer_is_named_after_its_account() {
        for (issuer, account, name, rest) in [
            ("GitHub", "alex", "GitHub", Some("alex")),
            (" GitHub ", " alex ", "GitHub", Some("alex")),
            ("GitHub", " ", "GitHub", None),
            (" ", "alex", "alex", None),
            ("", "", "", None),
        ] {
            let (found_name, found_account) = names(issuer, account);
            let found_account = found_account.as_ref().map(|account| account.as_str());
            assert_eq!((found_name.as_str(), found_account), (name, rest));
        }
    }

    #[test]
    fn debug_and_errors_show_nothing() {
        let mut found = Found::default();
        found.add(Ok(plain())).unwrap();
        found.add(Err((Some(text(3)), Reason::Steam))).unwrap();
        let shown = format!("{found:?} {}", Error::Damaged);
        for secret in ["GitHub", "alex", "xxx", "115, 101"] {
            assert!(!shown.contains(secret), "{shown}");
        }
    }
}
