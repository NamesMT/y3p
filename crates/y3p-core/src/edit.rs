//! Edits of entries, and what people see of them (section 6 of merging, and of
//! the codes). Every edit makes its checks in the order of the spec, takes the
//! ticks it needs only after that, and changes nothing if it fails.

use std::collections::BTreeMap;
use std::fmt;
use std::mem::take;

use zeroize::Zeroizing;

use crate::body::{entry_length, is_entry_value};
use crate::cbor::{Value, compare};
use crate::limits::{
    MAX_ACCOUNT_BYTES, MAX_ADDRESS_BYTES, MAX_ICON_BYTES, MAX_NAME_BYTES, MAX_NOTES_BYTES,
    MAX_PASSWORD_BYTES, MAX_TOKEN_BYTES, MAX_USER_NAME_BYTES, MAX_WEBSITES,
};
use crate::lock::{EntryLock, LOCKED, is_empty, is_sealed, needs_seal};
use crate::site_passkey::{can_be_written, fit, names};
use crate::site_recovery_codes::{self, SiteRecoveryCode};
use crate::totp::{Algorithm, OtpSettings, base32, totp};
use crate::{
    DeviceId, Entry, EntryId, Error, Field, History, ItemKey, Record, Seen, Shared, SitePasskey,
    SitePasskeyInfo, Stamp,
};

// Fields of an entry (section 8 of the format).
pub(crate) const NAME: u64 = 1;
pub(crate) const ACCOUNT: u64 = 2;
pub(crate) const ICON: u64 = 3;
pub(crate) const ICON_HUE: u64 = 4;
const NOTES: u64 = 5;
const OTP: u64 = 6;
const PASSWORD: u64 = 7;
const TOKEN: u64 = 8;
pub(crate) const TOKEN_EXPIRY: u64 = 9;
pub(crate) const WEBSITES: u64 = 10;
pub(crate) const SITE_PASSKEY: u64 = 17;
pub(crate) const SITE_RECOVERY_CODES: u64 = 18;
/// What is needed to find the passkey. Readable in a locked entry.
pub(crate) const SITE_PASSKEY_INFO: u64 = 257;
/// Which of the recovery codes were used.
pub(crate) const USED_RECOVERY_CODES: u64 = 258;

/// The entry type with one-time codes.
const CODE: u64 = 1;
const LOGIN: u64 = 2;
const TOKEN_ENTRY: u64 = 3;

/// The types of entries that this version can edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryType {
    Code = 1,
    Password = 2,
    Token = 3,
}

/// One change of a visible entry. `None` leaves a value empty.
#[derive(Clone, PartialEq, Eq)]
pub enum Edit {
    Name(Zeroizing<String>),
    Account(Option<Zeroizing<String>>),
    Icon(Option<Zeroizing<String>>),
    /// 0 to 359.
    IconHue(Option<u16>),
    Notes(Zeroizing<String>),
    Otp(OtpSettings),
    Password(Zeroizing<String>),
    Token(Zeroizing<String>),
    /// In days since 1970.
    TokenExpiry(Option<u64>),
    /// Adds a website, or changes whether its subdomains count too.
    AddWebsite {
        address: Zeroizing<String>,
        subdomains: bool,
    },
    RemoveWebsite(Zeroizing<String>),
    /// The passkey of a website. Only in a new password entry: it never changes, so none can get
    /// lost in a merge.
    SitePasskey(SitePasskey),
    /// All recovery codes of a website, in the order that it gave them. Also marks those that are
    /// used. An empty list leaves none.
    SiteRecoveryCodes(Vec<SiteRecoveryCode>),
    /// Marks one as used, by its id. This needs no key: the marks of a locked entry stay readable.
    SiteRecoveryCodeUsed([u8; 16]),
}

/// Shows only what is edited.
impl fmt::Debug for Edit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Name(_) => "Name",
            Self::Account(_) => "Account",
            Self::Icon(_) => "Icon",
            Self::IconHue(_) => "IconHue",
            Self::Notes(_) => "Notes",
            Self::Otp(_) => "Otp",
            Self::Password(_) => "Password",
            Self::Token(_) => "Token",
            Self::TokenExpiry(_) => "TokenExpiry",
            Self::AddWebsite { .. } => "AddWebsite",
            Self::RemoveWebsite(_) => "RemoveWebsite",
            Self::SitePasskey(_) => "SitePasskey",
            Self::SiteRecoveryCodes(_) => "SiteRecoveryCodes",
            Self::SiteRecoveryCodeUsed(_) => "SiteRecoveryCodeUsed",
        })
    }
}

/// The fields that keep older versions. All of them are secrets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryField {
    Notes,
    Otp,
    Password,
    Token,
    /// All its versions are the same passkey, unless somebody forged one.
    SitePasskey,
    /// The codes that a website gave for signing in without the second step.
    SiteRecoveryCodes,
}

/// Gives the stamp of the next change, or `ClockExhausted`. An edit calls it once
/// for every value it writes, and only after all its other checks. If the edit
/// still fails, forget the ticks it took.
///
/// Every tick must be greater than all ticks in the vault: from
/// [`next_tick`](crate::next_tick), after the clock was raised. An edit refuses
/// one that is not greater than all in its entry with `InvalidValue`: the change
/// would be lost in the next merge.
pub type NextStamp<'a> = dyn FnMut() -> Result<Stamp, Error> + 'a;

/// What a list of entries shows. Holds no notes, one-time codes, passwords or
/// tokens.
#[derive(Clone, PartialEq, Eq)]
pub struct EntrySummary {
    pub id: EntryId,
    /// As in [`Entry::kind`](crate::Entry::kind): it can be an unknown type.
    pub kind: u64,
    /// Empty if there is none.
    pub name: Zeroizing<String>,
    pub account: Option<Zeroizing<String>>,
    pub icon: Option<Zeroizing<String>>,
    pub icon_hue: Option<u16>,
    /// In days since 1970.
    pub token_expiry: Option<u64>,
    /// Each address, and whether its subdomains count too.
    pub websites: Vec<(Zeroizing<String>, bool)>,
    /// The date it was put in the trash, if it is there.
    pub in_trash: Option<u64>,
    /// Whether it has a one-time code: a password can have one too.
    pub has_code: bool,
    /// Whether it has a password: an entry with the passkey of a website can be without one.
    pub has_password: bool,
    /// Whether the website gave it recovery codes. Also of a locked entry.
    pub has_recovery_codes: bool,
    /// The fields that were changed on two devices, of those that its type can have.
    pub conflicts: Vec<HistoryField>,
    /// Whether it has fields that only a later version understands.
    pub has_unknown_fields: bool,
    /// When a value was last written, in milliseconds since 1970, and on which device.
    /// Not exact: see [`next_tick`](crate::next_tick). `None` if it never had a value.
    pub last_change: Option<(u64, DeviceId)>,
    /// How many bytes it takes in the contents of a file, with its older versions.
    pub size: usize,
    /// Whether the user has put the extra lock on it.
    pub locked: bool,
    /// It is locked, but another device brought a value that is not sealed yet.
    pub partly_locked: bool,
    /// The secrets whose value in use needs a key ([`EntryLock`]). Not only in a locked entry.
    pub sealed: Vec<HistoryField>,
    /// The passkey of a website, also if it has the extra lock.
    pub site_passkey: Option<SitePasskeyInfo>,
}

/// Leaves out everything that people typed.
impl fmt::Debug for EntrySummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EntrySummary")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("in_trash", &self.in_trash)
            .field("conflicts", &self.conflicts)
            .field("has_unknown_fields", &self.has_unknown_fields)
            .finish_non_exhaustive()
    }
}

/// A one-time code.
#[derive(Clone, PartialEq, Eq)]
pub struct Code {
    pub code: Zeroizing<String>,
    /// 1 to the period.
    pub valid_seconds: u16,
    /// In seconds.
    pub period: u16,
}

/// Leaves out the code.
impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Code").finish_non_exhaustive()
    }
}

/// One version of a secret field.
#[derive(Clone, PartialEq, Eq)]
pub struct RevealedVersion {
    /// Picks this version in [`Shared::choose_version`].
    pub stamp: Stamp,
    /// The text, or the secret of a one-time code in base32. Recovery codes are one per line. Empty
    /// for a passkey: nothing shows its private key.
    pub value: Zeroizing<String>,
    /// Algorithm, digits and period of a one-time code.
    pub otp: Option<(Algorithm, u8, u16)>,
    pub site_passkey: Option<SitePasskeyInfo>,
    /// Each with what is known about it now, also in an earlier version.
    pub recovery_codes: Option<Vec<SiteRecoveryCode>>,
    /// Whether it is the newest version, the one in use.
    pub current: bool,
    /// Whether it is one of the versions that were changed on two devices.
    pub conflicting: bool,
    /// Its sealed value does not open, or it is a passkey or a list of recovery codes
    /// without the right form. `value` is empty.
    pub unreadable: bool,
    /// It has the extra lock and nobody gave the key, so `value` is empty.
    pub locked: bool,
}

/// Leaves out the value.
impl fmt::Debug for RevealedVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RevealedVersion")
            .field("stamp", &self.stamp)
            .field("current", &self.current)
            .field("conflicting", &self.conflicting)
            .finish_non_exhaustive()
    }
}

impl HistoryField {
    /// By ascending number.
    pub(crate) const ALL: [Self; 6] = [
        Self::Notes,
        Self::Otp,
        Self::Password,
        Self::Token,
        Self::SitePasskey,
        Self::SiteRecoveryCodes,
    ];

    pub(crate) fn number(self) -> u64 {
        match self {
            Self::Notes => NOTES,
            Self::Otp => OTP,
            Self::Password => PASSWORD,
            Self::Token => TOKEN,
            Self::SitePasskey => SITE_PASSKEY,
            Self::SiteRecoveryCodes => SITE_RECOVERY_CODES,
        }
    }
}

/// One value that an edit writes.
pub(crate) struct Write {
    pub field: u64,
    /// The website, in that field, or the id of a used recovery code.
    pub address: Option<ItemKey>,
    /// `Null` removes a website.
    pub value: Value,
    /// The version of another copy whose value this is: the user has seen that one too.
    pub copied: Option<Stamp>,
}

impl Edit {
    fn into_writes(self) -> Vec<Write> {
        let text = |mut text: Zeroizing<String>| Value::Text(take(&mut *text));
        let or_null = |value: Option<_>| value.map_or(Value::Null, text);
        let (field, address, value) = match self {
            Edit::Name(name) => (NAME, None, text(name)),
            Edit::Account(account) => (ACCOUNT, None, or_null(account)),
            Edit::Icon(icon) => (ICON, None, or_null(icon)),
            Edit::IconHue(hue) => {
                let hue = hue.map_or(Value::Null, |hue| Value::Uint(hue.into()));
                (ICON_HUE, None, hue)
            }
            Edit::Notes(notes) => (NOTES, None, text(notes)),
            Edit::Otp(settings) => (OTP, None, settings.into_value()),
            Edit::Password(password) => (PASSWORD, None, text(password)),
            Edit::Token(token) => (TOKEN, None, text(token)),
            Edit::TokenExpiry(day) => {
                let day = day.map_or(Value::Null, Value::Uint);
                (TOKEN_EXPIRY, None, day)
            }
            Edit::AddWebsite {
                address,
                subdomains,
            } => (
                WEBSITES,
                Some(text(address)),
                Value::Uint(subdomains.into()),
            ),
            Edit::RemoveWebsite(address) => (WEBSITES, Some(text(address)), Value::Null),
            Edit::SitePasskey(passkey) => {
                let fields = [SITE_PASSKEY, SITE_PASSKEY_INFO].into_iter();
                let writes = fields.zip(passkey.into_values());
                return writes
                    .map(|(field, value)| Write::new(field, value))
                    .collect();
            }
            Edit::SiteRecoveryCodes(codes) => {
                let used = codes.iter().filter(|code| code.used);
                let mut writes: Vec<_> = used.map(|code| Write::used_code(code.id)).collect();
                let codes = site_recovery_codes::to_value(codes);
                writes.push(Write::new(SITE_RECOVERY_CODES, codes));
                return writes;
            }
            Edit::SiteRecoveryCodeUsed(id) => return vec![Write::used_code(id)],
        };
        vec![Write {
            address: address.map(ItemKey),
            ..Write::new(field, value)
        }]
    }
}

impl Write {
    /// A new value of a field that is no website.
    pub(crate) fn new(field: u64, value: Value) -> Self {
        Self {
            field,
            address: None,
            value,
            copied: None,
        }
    }

    fn used_code(id: [u8; 16]) -> Self {
        Self {
            address: Some(site_recovery_codes::mark_key(id)),
            ..Self::new(USED_RECOVERY_CODES, Value::Uint(1))
        }
    }

    /// What it writes to. An entry gets its values in this order.
    fn place(&self) -> (u64, Option<&ItemKey>) {
        (self.field, self.address.as_ref())
    }

    fn is_too_long(&self) -> bool {
        let limit = match self.field {
            NAME => MAX_NAME_BYTES,
            ACCOUNT => MAX_ACCOUNT_BYTES,
            ICON => MAX_ICON_BYTES,
            NOTES => MAX_NOTES_BYTES,
            PASSWORD => MAX_PASSWORD_BYTES,
            TOKEN => MAX_TOKEN_BYTES,
            WEBSITES => MAX_ADDRESS_BYTES,
            SITE_PASSKEY_INFO => MAX_USER_NAME_BYTES,
            SITE_RECOVERY_CODES => return site_recovery_codes::are_too_long(&self.value),
            _ => return false,
        };
        let is_too_long = |text: &Value| matches!(text, Value::Text(text) if text.len() > limit);
        let text = match (&self.address, &self.value) {
            // A longer address from a file can still be removed.
            (Some(_), Value::Null) => return false,
            (Some(address), _) => &address.0,
            (None, value) => value,
        };
        is_too_long(text) || names(text).any(is_too_long)
    }
}

/// Whether this version understands a field of an entry.
pub(crate) fn is_known(field: u64) -> bool {
    matches!(
        field,
        NAME..=WEBSITES
            | LOCKED
            | SITE_PASSKEY..=SITE_RECOVERY_CODES
            | SITE_PASSKEY_INFO..=USED_RECOVERY_CODES
    )
}

/// Whether a history with this number in an entry is a secret, which the extra lock seals: one that
/// this version knows, or one that only a later version understands (section 8 of the format).
pub(crate) fn is_secret(field: u64) -> bool {
    matches!(field, NOTES..=TOKEN | 17..=255)
}

/// Whether a secret with this number can have any value in a file, also if this version knows it: one
/// that it cannot use must not take the whole vault with it (section 8 of the format).
pub(crate) fn can_have_any_value(field: u64) -> bool {
    matches!(field, 17..=255)
}

/// The table of section 6 of merging: which fields of an entry of a type can get a new value.
pub(crate) fn fits(kind: u64, field: u64) -> bool {
    match kind {
        CODE => matches!(
            field,
            1..=6 | 10 | SITE_RECOVERY_CODES | USED_RECOVERY_CODES
        ),
        LOGIN => matches!(
            field,
            1..=5 | 7 | 10 | SITE_RECOVERY_CODES | USED_RECOVERY_CODES
        ),
        TOKEN_ENTRY => matches!(field, 1..=5 | 8 | 9),
        _ => false,
    }
}

/// Whether an entry of this type can have a field. A password can have a one-time code beside it:
/// nothing here makes such an entry, but a later version can. Its passkey is only written with the
/// entry.
pub(crate) fn holds(kind: u64, field: u64) -> bool {
    fits(kind, field)
        || (kind == LOGIN && matches!(field, OTP | SITE_PASSKEY | SITE_PASSKEY_INFO))
        || (field == LOCKED && fits(kind, NAME))
}

/// Whether the user can pick a version of a field and clear its history. A secret from 17 on counts
/// for the lock of every type, so its conflict can be ended in every known type.
fn can_pick(kind: u64, field: HistoryField) -> bool {
    holds(kind, field.number()) || (can_have_any_value(field.number()) && fits(kind, NAME))
}

/// The value of a version. `Locked` if it is sealed and there is no key.
pub(crate) fn open_with(
    key: Option<&EntryLock>,
    field: HistoryField,
    value: &Value,
) -> Result<Value, Error> {
    match key {
        Some(key) => key.open(field.number(), value),
        None if is_sealed(value) => Err(Error::Locked),
        None => Ok(value.clone()),
    }
}

/// By the number of the field, in ascending order each.
pub(crate) type OpenVersions = BTreeMap<u64, Vec<Stamp>>;

// These can leave a part of the change behind when they fail, so they only work
// on a copy or on a new entry.

impl Entry {
    /// What these edits write, in the order of [`Entry::put_all`], if all checks allow it.
    fn checked(&self, edits: Vec<Edit>, is_new: bool) -> Result<Vec<Write>, Error> {
        let mut writes: Vec<_> = edits.into_iter().flat_map(Edit::into_writes).collect();
        writes.sort_by(|a, b| a.place().cmp(&b.place()));
        self.check(&writes, is_new)?;
        writes.retain(|write| !self.has_mark(write));
        Ok(writes)
    }

    /// Whether this only marks a recovery code that is marked already.
    fn has_mark(&self, write: &Write) -> bool {
        let id = write.address.as_ref();
        let id = id.filter(|_| write.field == USED_RECOVERY_CODES);
        id.is_some_and(|id| self.is_used(id))
    }

    /// The keys of the recovery codes that were used.
    pub(crate) fn used_codes(&self) -> impl Iterator<Item = &ItemKey> {
        let items = match self.fields.get(&USED_RECOVERY_CODES) {
            Some(Field::Items(items)) => Some(items),
            _ => None,
        };
        items.into_iter().flat_map(|items| items.keys())
    }

    /// Whether the recovery code with this key was used.
    pub(crate) fn is_used(&self, code: &ItemKey) -> bool {
        matches!(self.fields.get(&USED_RECOVERY_CODES), Some(Field::Items(items)) if items.contains_key(code))
    }

    /// The versions that nothing replaced, of each secret that these write.
    pub(crate) fn open_versions(&self, writes: &[Write]) -> OpenVersions {
        let is_written = |number: &u64| writes.iter().any(|write| write.field == *number);
        let fields = self.fields.iter().filter(|(number, _)| is_written(number));
        let open = fields.filter_map(|(number, field)| match field {
            Field::History(history) => Some((*number, history.open())),
            _ => None,
        });
        open.collect()
    }

    /// Writes values in this order, without a check. No version in `keep` is cleared, although it
    /// is replaced.
    pub(crate) fn put_all(
        &mut self,
        writes: Vec<Write>,
        next: &mut NextStamp<'_>,
        keep: &OpenVersions,
    ) -> Result<(), Error> {
        for write in writes {
            let stamp = self.next_stamp(next)?;
            self.put(write, stamp, keep)?;
        }
        Ok(())
    }

    /// Checks 3 to 6 of section 6 of merging, each for all values before the
    /// next one. The values are in the order of their places.
    fn check(&self, writes: &[Write], is_new: bool) -> Result<(), Error> {
        let is_allowed = |field| match field {
            SITE_PASSKEY | SITE_PASSKEY_INFO => is_new && self.kind == LOGIN,
            _ => fits(self.kind, field),
        };
        if !writes.iter().all(|write| is_allowed(write.field)) {
            return Err(Error::NotAllowedForType);
        }

        let (mut added, mut removed) = (0_usize, 0_usize);
        for write in writes {
            let Some(address) = write.address.as_ref().filter(|_| write.field == WEBSITES) else {
                continue;
            };
            let is_held = self.websites().any(|(held, _)| held == address);
            match (is_held, write.value == Value::Null) {
                (false, true) => return Err(Error::NotFound),
                (false, false) => added = added.saturating_add(1),
                (true, true) => removed = removed.saturating_add(1),
                (true, false) => {}
            }
        }

        let is_allowed = |write: &Write| {
            is_entry_value(write.field, &write.value)
                && (write.field != SITE_PASSKEY || can_be_written(&write.value))
        };
        if !writes.iter().all(is_allowed) || !writes.is_sorted_by(|a, b| a.place() < b.place()) {
            return Err(Error::InvalidValue);
        }

        let count = self.websites().count().saturating_add(added);
        let count = count.saturating_sub(removed);
        if writes.iter().any(Write::is_too_long) || added > 0 && count > MAX_WEBSITES {
            return Err(Error::TooLarge);
        }
        Ok(())
    }

    /// Whether this needs the key of a locked entry: a secret, or a website that is new or counts
    /// for more pages. Otherwise somebody at an open vault could have the password filled into a
    /// page of their own.
    fn needs_key(&self, write: &Write) -> bool {
        match &write.address {
            Some(_) if write.field == USED_RECOVERY_CODES => false,
            None => is_secret(write.field) && needs_seal(&write.value),
            Some(address) => {
                let held = self.websites().find(|(held, _)| *held == address);
                write.value != Value::Null
                    && held.is_none_or(|(_, value)| compare(&write.value, value).is_gt())
            }
        }
    }

    /// Takes the stamp of a change and adds it to the included list.
    pub(crate) fn next_stamp(&mut self, next: &mut NextStamp<'_>) -> Result<Stamp, Error> {
        let stamp = next()?;
        // The included list covers every stamp in the fields.
        let lists = self.trash.iter().map(|(_, list)| list);
        let mut known = lists.chain([&self.included]).flat_map(Seen::stamps);
        let is_new = known.all(|known| known.tick < stamp.tick);
        drop(known);
        if !is_new || !stamp.is_valid() {
            return Err(Error::InvalidValue);
        }
        self.included.add(&stamp);
        Ok(stamp)
    }

    pub(crate) fn put(
        &mut self,
        write: Write,
        stamp: Stamp,
        keep: &OpenVersions,
    ) -> Result<(), Error> {
        let Write {
            field,
            address,
            value,
            copied,
        } = write;
        let new = match (field, address) {
            (_, Some(address)) => {
                let mut items = match self.fields.remove(&field) {
                    Some(Field::Items(items)) => items,
                    _ => Default::default(),
                };
                items.insert(address, (stamp, value));
                Field::Items(items)
            }
            (_, None) if is_secret(field) => {
                let mut history = match self.fields.remove(&field) {
                    Some(Field::History(history)) => history,
                    _ => History::default(),
                };
                let keep = keep.get(&field).map_or(&[][..], |keep| &keep[..]);
                history.write_keeping(stamp, value, keep)?;
                if let Some(copied) = copied {
                    history.note_seen(&stamp, &copied);
                }
                Field::History(history)
            }
            _ => Field::Single(stamp, value),
        };
        self.fields.insert(field, new);
        Ok(())
    }

    pub(crate) fn single(&self, field: u64) -> Option<&Value> {
        match self.fields.get(&field) {
            Some(Field::Single(_, value)) => Some(value),
            _ => None,
        }
    }

    fn text(&self, field: u64) -> Option<Zeroizing<String>> {
        self.single(field)?.clone().into_text()
    }

    fn uint(&self, field: u64) -> Option<u64> {
        match self.single(field) {
            Some(Value::Uint(number)) => Some(*number),
            _ => None,
        }
    }

    pub(crate) fn history(&self, field: HistoryField) -> Option<&History> {
        self.history_at(field.number())
    }

    /// The same, also for a field that this version does not know.
    pub(crate) fn history_at(&self, field: u64) -> Option<&History> {
        match self.fields.get(&field) {
            Some(Field::History(history)) => Some(history),
            _ => None,
        }
    }

    /// Its secrets, by ascending number: also those that its type does not have, and those that this
    /// version does not know.
    pub(crate) fn secrets(&self) -> impl Iterator<Item = (u64, &History)> {
        self.fields
            .iter()
            .filter_map(|(number, field)| match field {
                Field::History(history) if is_secret(*number) => Some((*number, history)),
                _ => None,
            })
    }

    /// Those that count for its lock: the ones that its type has. Every type has every secret from 17
    /// on, or two versions would not agree on whether an entry is locked.
    pub(crate) fn own_secrets(&self) -> impl Iterator<Item = (u64, &History)> {
        let kind = self.kind;
        let secrets = self.secrets();
        secrets.filter(move |(number, _)| can_have_any_value(*number) || holds(kind, *number))
    }

    /// The fields that were changed on two devices. Leaves out those that its type
    /// does not have, after a merge of two types: the user could not end that.
    pub(crate) fn conflicts(&self) -> Vec<HistoryField> {
        let conflict = |field: &HistoryField| {
            let history = self.history(*field);
            can_pick(self.kind, *field) && history.is_some_and(History::conflict)
        };
        HistoryField::ALL.into_iter().filter(conflict).collect()
    }

    /// Whether it has fields that only a later version understands.
    pub(crate) fn has_unknown_fields(&self) -> bool {
        self.fields.keys().any(|field| !is_known(*field))
    }

    /// Whether its type is known and can have all of its fields.
    pub(crate) fn is_understood(&self) -> bool {
        fits(self.kind, NAME) && self.fields.keys().all(|field| holds(self.kind, *field))
    }

    /// What a list shows of it.
    pub(crate) fn summary(&self, id: EntryId) -> EntrySummary {
        let website = |(address, value): (&ItemKey, &Value)| {
            Some((address.0.clone().into_text()?, *value == Value::Uint(1)))
        };
        let trash = self.trash.as_ref().filter(|_| self.in_trash());
        let newest = self.fields.values().flat_map(Field::stamps).max();
        let has = |field: HistoryField| {
            holds(self.kind, field.number())
                && self.history(field).and_then(History::current).is_some()
        };
        let codes = self.history(HistoryField::SiteRecoveryCodes);
        let codes = codes.and_then(History::current);
        EntrySummary {
            id,
            kind: self.kind,
            name: self.text(NAME).unwrap_or_default(),
            account: self.text(ACCOUNT),
            icon: self.text(ICON),
            icon_hue: self.uint(ICON_HUE).and_then(|hue| u16::try_from(hue).ok()),
            token_expiry: self.uint(TOKEN_EXPIRY),
            websites: self.websites().filter_map(website).collect(),
            in_trash: trash.map(|(date, _)| *date),
            has_code: has(HistoryField::Otp),
            has_password: has(HistoryField::Password),
            has_recovery_codes: codes.is_some_and(|(_, codes)| !is_empty(&codes.value)),
            conflicts: self.conflicts(),
            has_unknown_fields: self.has_unknown_fields(),
            last_change: newest.map(|stamp| (stamp.date_ms(), stamp.device)),
            size: entry_length(self),
            locked: self.is_locked(),
            partly_locked: self.is_partly_locked(),
            sealed: self.sealed_now(),
            site_passkey: self.site_passkey(),
        }
    }

    /// What a list shows of its passkey.
    fn site_passkey(&self) -> Option<SitePasskeyInfo> {
        let info = self.single(SITE_PASSKEY_INFO);
        info.filter(|_| holds(self.kind, SITE_PASSKEY_INFO))
            .and_then(SitePasskeyInfo::from_value)
    }

    /// What a version of its recovery codes has. `None` if that is something else.
    fn recovery_codes(&self, value: &Value) -> Option<Vec<SiteRecoveryCode>> {
        let codes = site_recovery_codes::from_value(value)?.into_iter();
        let codes = codes.map(|(id, text)| SiteRecoveryCode {
            id,
            text: text.to_owned().into(),
            used: self.is_used(&site_recovery_codes::mark_key(id)),
        });
        Some(codes.collect())
    }

    /// The websites that are not removed.
    pub(crate) fn websites(&self) -> impl Iterator<Item = (&ItemKey, &Value)> {
        let items = match self.fields.get(&WEBSITES) {
            Some(Field::Items(items)) => Some(items),
            _ => None,
        };
        let items = items.into_iter().flatten();
        items
            .map(|(address, (_, value))| (address, value))
            .filter(|(_, value)| **value != Value::Null)
    }
}

/// An entry without values, and what these edits write in it, if all checks allow it.
pub(crate) fn new_entry(kind: EntryType, edits: Vec<Edit>) -> Result<(Entry, Vec<Write>), Error> {
    let entry = Entry {
        kind: match kind {
            EntryType::Code => CODE,
            EntryType::Password => LOGIN,
            EntryType::Token => TOKEN_ENTRY,
        },
        included: Seen::default(),
        fields: Record::new(),
        trash: None,
    };
    let writes = entry.checked(edits, true)?;
    Ok((entry, writes))
}

impl Shared {
    /// Adds an entry with these values. `id` must be a new random id: one that is
    /// in use or erased gives `InvalidValue`, and so do two edits of the same
    /// field or website.
    pub fn add_entry(
        &mut self,
        id: EntryId,
        kind: EntryType,
        next: &mut NextStamp<'_>,
        edits: Vec<Edit>,
    ) -> Result<(), Error> {
        if self.entries.contains_key(&id) || self.erased.contains_key(&id) {
            return Err(Error::InvalidValue);
        }
        let (mut entry, writes) = new_entry(kind, edits)?;
        entry.put_all(writes, next, &OpenVersions::new())?;
        self.entries.insert(id, entry);
        Ok(())
    }

    /// Writes these values of a visible entry, all of them or none. An empty list gives
    /// `InvalidValue`, and so do two edits of the same field or website.
    pub fn edit(
        &mut self,
        id: EntryId,
        next: &mut NextStamp<'_>,
        edits: Vec<Edit>,
    ) -> Result<(), Error> {
        self.edit_with(id, next, edits, false)
    }

    /// `has_key`: the caller seals the entry afterwards. Otherwise `Locked` for a secret of a
    /// locked entry.
    pub(crate) fn edit_with(
        &mut self,
        id: EntryId,
        next: &mut NextStamp<'_>,
        edits: Vec<Edit>,
        has_key: bool,
    ) -> Result<(), Error> {
        self.change(id, |entry| {
            if edits.is_empty() {
                return Err(Error::InvalidValue);
            }
            let writes = entry.checked(edits, false)?;
            if !has_key && entry.is_locked() && writes.iter().any(|write| entry.needs_key(write)) {
                return Err(Error::Locked);
            }
            entry.put_all(writes, next, &OpenVersions::new())
        })
    }

    /// Writes the value of the version `pick` again, as the newest one. Picking
    /// the current version ends a conflict. Any version can be picked, also one
    /// that is too long to be entered.
    pub fn choose_version(
        &mut self,
        id: EntryId,
        next: &mut NextStamp<'_>,
        field: HistoryField,
        pick: Stamp,
    ) -> Result<(), Error> {
        self.choose_version_with(id, next, field, pick, false)
    }

    /// `has_key` as in [`Shared::edit_with`]. A sealed value stays sealed, and needs no key.
    pub(crate) fn choose_version_with(
        &mut self,
        id: EntryId,
        next: &mut NextStamp<'_>,
        field: HistoryField,
        pick: Stamp,
        has_key: bool,
    ) -> Result<(), Error> {
        self.change(id, |entry| {
            if !can_pick(entry.kind, field) {
                return Err(Error::NotAllowedForType);
            }
            let versions = entry.history(field).map(|history| &history.versions);
            let picked = versions
                .and_then(|versions| versions.get(&pick))
                .ok_or(Error::NotFound)?;
            if !has_key && entry.is_locked() && needs_seal(&picked.value) {
                return Err(Error::Locked);
            }
            let write = Write::new(field.number(), picked.value.clone());
            let stamp = entry.next_stamp(next)?;
            entry.put(write, stamp, &OpenVersions::new())
        })
    }

    /// Clears all replaced versions of a field for good. Takes a tick only if
    /// there are any.
    pub fn clear_history(
        &mut self,
        id: EntryId,
        next: &mut NextStamp<'_>,
        field: HistoryField,
    ) -> Result<(), Error> {
        self.change(id, |entry| {
            if !can_pick(entry.kind, field) {
                return Err(Error::NotAllowedForType);
            }
            if let Some(Field::History(history)) = entry.fields.get_mut(&field.number())
                && history.clear()
            {
                entry.next_stamp(next)?;
            }
            Ok(())
        })
    }

    /// Puts a visible entry in the trash, whatever its type. The caller works out
    /// the date (section 2 of merging). A later one from an earlier time in the
    /// trash stays.
    pub fn trash(&mut self, id: EntryId, date_ms: u64) -> Result<(), Error> {
        self.visible(id)?;
        let entry = self.entries.get_mut(&id).ok_or(Error::NotFound)?;
        let (date, list) = entry.trash.get_or_insert_default();
        *date = date_ms.max(*date);
        list.add_all(&entry.included);
        Ok(())
    }

    /// Takes an entry out of the trash.
    pub fn restore(&mut self, id: EntryId, next: &mut NextStamp<'_>) -> Result<(), Error> {
        let entry = self.entries.get_mut(&id).ok_or(Error::NotFound)?;
        if !entry.in_trash() {
            return Err(Error::NotAllowedForType);
        }
        entry.next_stamp(next)?;
        Ok(())
    }

    /// Erases an entry that is in the trash. What another device changed in it
    /// without this one knowing comes back in a merge.
    pub fn erase(&mut self, id: EntryId) -> Result<(), Error> {
        let entry = self.entries.get(&id).ok_or(Error::NotFound)?;
        if !entry.in_trash() {
            return Err(Error::NotAllowedForType);
        }
        let list = self.erased.entry(id).or_default();
        list.add_all(&entry.included);
        self.entries.remove(&id);
        Ok(())
    }

    /// The one-time code of a visible entry at a time in milliseconds since 1970.
    pub fn code(&self, id: EntryId, unix_ms: u64) -> Result<Code, Error> {
        self.code_with(id, unix_ms, None)
    }

    pub(crate) fn code_with(
        &self,
        id: EntryId,
        unix_ms: u64,
        key: Option<&EntryLock>,
    ) -> Result<Code, Error> {
        let entry = self.visible(id)?;
        if !holds(entry.kind, HistoryField::Otp.number()) {
            return Err(Error::NotAllowedForType);
        }
        let history = entry.history(HistoryField::Otp);
        let (_, version) = history.and_then(History::current).ok_or(Error::NotFound)?;
        let value = open_with(key, HistoryField::Otp, &version.value)?;
        let settings = OtpSettings::from_value(&value).ok_or(Error::InvalidContents)?;
        let (code, valid_seconds) = totp(&settings, unix_ms)?;
        Ok(Code {
            code,
            valid_seconds,
            period: settings.period,
        })
    }

    /// All entries by ascending id, also those in the trash and of unknown types.
    pub fn list(&self) -> Vec<EntrySummary> {
        let entries = self.entries.iter();
        entries.map(|(id, entry)| entry.summary(*id)).collect()
    }

    /// The versions of a secret field, newest first, also of an entry in the trash.
    /// Empty if there are none. Those with the extra lock are listed without their value, and a
    /// passkey never shows its private key.
    pub fn reveal(&self, id: EntryId, field: HistoryField) -> Result<Vec<RevealedVersion>, Error> {
        self.reveal_with(id, field, None)
    }

    pub(crate) fn reveal_with(
        &self,
        id: EntryId,
        field: HistoryField,
        key: Option<&EntryLock>,
    ) -> Result<Vec<RevealedVersion>, Error> {
        let entry = self.entries.get(&id).ok_or(Error::NotFound)?;
        let Some(history) = entry.history(field) else {
            return Ok(vec![]);
        };
        let current = history.current().map(|(stamp, _)| stamp);
        let conflicting = if entry.conflicts().contains(&field) {
            history.unreplaced()
        } else {
            vec![]
        };
        let versions = history.versions.iter().rev();
        versions
            .map(|(stamp, version)| {
                let opened = match open_with(key, field, &version.value) {
                    Ok(value) => Some(value),
                    Err(Error::Damaged | Error::InvalidContents | Error::Locked) => None,
                    Err(error) => return Err(error),
                };
                let locked = opened.is_none() && key.is_none();
                let mut unreadable = opened.is_none() && !locked;
                let mut otp = None;
                let mut site_passkey = None;
                let mut recovery_codes = None;
                let value = match opened {
                    None => Zeroizing::default(),
                    Some(value) if field == HistoryField::SitePasskey => {
                        let info = entry.single(SITE_PASSKEY_INFO);
                        let info = info.filter(|info| fit(&value, info));
                        site_passkey = info.and_then(SitePasskeyInfo::from_value);
                        unreadable = site_passkey.is_none();
                        Zeroizing::default()
                    }
                    Some(value) if field == HistoryField::SiteRecoveryCodes => {
                        recovery_codes = entry.recovery_codes(&value);
                        unreadable = recovery_codes.is_none();
                        let codes = recovery_codes.iter().flatten();
                        let codes: Vec<_> = codes.map(|code| code.text.as_str()).collect();
                        codes.join("\n").into()
                    }
                    Some(value) => {
                        otp = OtpSettings::from_value(&value);
                        match &otp {
                            Some(settings) => base32(&settings.secret),
                            None => value.into_text().ok_or(Error::InvalidContents)?,
                        }
                    }
                };
                Ok(RevealedVersion {
                    stamp: *stamp,
                    value,
                    otp: otp.map(|otp| (otp.algorithm, otp.digits, otp.period)),
                    site_passkey,
                    recovery_codes,
                    current: current == Some(stamp),
                    conflicting: conflicting
                        .binary_search_by_key(&stamp, |(stamp, _)| stamp)
                        .is_ok(),
                    unreadable,
                    locked,
                })
            })
            .collect()
    }

    fn visible(&self, id: EntryId) -> Result<&Entry, Error> {
        let entry = self.entries.get(&id);
        entry
            .filter(|entry| !entry.in_trash())
            .ok_or(Error::NotFound)
    }

    /// Changes a copy of a visible entry, and keeps it only if that works.
    fn change(
        &mut self,
        id: EntryId,
        change: impl FnOnce(&mut Entry) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut entry = self.visible(id)?.clone();
        change(&mut entry)?;
        self.entries.insert(id, entry);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::string_slice)]
mod tests {
    use zeroize::Zeroizing;

    use super::{Edit, EntryType, HistoryField, NextStamp, RevealedVersion};
    use crate::cbor::Value;
    use crate::testing::{A, B, BODY, C, at, hex, seen};
    use crate::totp::{Algorithm, OtpSettings};
    use crate::{
        DeviceId, Entry, EntryId, Error, Field, History, ItemKey, Notes, Record, Shared, Stamp,
        decode_body, encode_body,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const E: EntryId = EntryId([0xe1; 16]);
    const OTHER: EntryId = EntryId([0xe2; 16]);

    /// An entry type that only a later version knows.
    const UNKNOWN: u64 = 9;

    const HISTORIES: [(HistoryField, u64); 4] = [
        (HistoryField::Notes, 5),
        (HistoryField::Otp, 6),
        (HistoryField::Password, 7),
        (HistoryField::Token, 8),
    ];

    fn string(text: &str) -> Zeroizing<String> {
        text.to_owned().into()
    }

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    fn name(text: &str) -> Edit {
        Edit::Name(string(text))
    }

    fn password(text: &str) -> Edit {
        Edit::Password(string(text))
    }

    fn add(address: &str, subdomains: bool) -> Edit {
        Edit::AddWebsite {
            address: string(address),
            subdomains,
        }
    }

    fn remove(address: &str) -> Edit {
        Edit::RemoveWebsite(string(address))
    }

    fn otp(secret: usize, digits: u8, period: u16) -> OtpSettings {
        OtpSettings {
            secret: vec![7; secret].into(),
            algorithm: Algorithm::Sha256,
            digits,
            period,
        }
    }

    /// The secret of the examples, with 6 digits.
    fn example_otp() -> OtpSettings {
        OtpSettings {
            secret: b"12345678901234567890".to_vec().into(),
            algorithm: Algorithm::Sha1,
            digits: 6,
            period: 30,
        }
    }

    /// One of each edit, with the field it writes and the types that have it: 1
    /// code, 2 password, 3 token.
    fn one_of_each() -> Vec<(Edit, u64, &'static [u64])> {
        vec![
            (name("Mail"), 1, &[1, 2, 3]),
            (Edit::Account(Some(string("me"))), 2, &[1, 2, 3]),
            (Edit::Icon(Some(string("star"))), 3, &[1, 2, 3]),
            (Edit::IconHue(Some(120)), 4, &[1, 2, 3]),
            (Edit::Notes(string("a note")), 5, &[1, 2, 3]),
            (Edit::Otp(example_otp()), 6, &[1]),
            (password("crimson"), 7, &[2]),
            (Edit::Token(string("abc")), 8, &[3]),
            (Edit::TokenExpiry(Some(20_819)), 9, &[3]),
            (add("https://a.example", true), 10, &[1, 2]),
            (remove("https://there.example"), 10, &[1, 2]),
        ]
    }

    /// Stamps by one device with rising ticks.
    fn from(device: DeviceId, first: u64) -> impl FnMut() -> Result<Stamp, Error> {
        let mut ticks = first..;
        move || Ok(at(device, ticks.next().unwrap()))
    }

    /// For edits that must not take a tick: no edit gives this error by itself.
    fn none() -> Result<Stamp, Error> {
        Err(Error::RandomFailed)
    }

    fn entry(kind: u64, included: &[Stamp], fields: Vec<(u64, Field)>) -> Entry {
        Entry {
            kind,
            included: seen(included),
            fields: fields.into_iter().collect(),
            trash: None,
        }
    }

    /// A history as if each value was written on a device that had seen the ones
    /// before it.
    fn history(writes: &[(Stamp, Value)]) -> Field {
        let mut history = History::default();
        for (stamp, value) in writes {
            history.write(*stamp, value.clone()).unwrap();
        }
        Field::History(history)
    }

    fn website(address: &str, stamp: Stamp, value: Value) -> Field {
        Field::Items([(ItemKey(text(address)), (stamp, value))].into())
    }

    fn vault(entry: Entry) -> Shared {
        Shared {
            entries: [(E, entry)].into(),
            ..Shared::default()
        }
    }

    /// An entry with one website and every kind of secret.
    fn full(kind: u64) -> Shared {
        let code = example_otp().into_value();
        vault(entry(
            kind,
            &[at(A, 9)],
            vec![
                (1, Field::Single(at(A, 2), text("Old name"))),
                (
                    5,
                    history(&[(at(A, 3), text("one")), (at(A, 4), text("two"))]),
                ),
                (6, history(&[(at(A, 5), code.clone()), (at(A, 6), code)])),
                (
                    7,
                    history(&[(at(A, 3), text("one")), (at(A, 4), text("two"))]),
                ),
                (
                    8,
                    history(&[(at(A, 3), text("one")), (at(A, 4), text("two"))]),
                ),
                (
                    10,
                    website("https://there.example", at(A, 7), Value::Uint(0)),
                ),
            ],
        ))
    }

    fn trashed(mut shared: Shared) -> Shared {
        shared.trash(E, 1000).unwrap();
        shared
    }

    /// The result of an edit that must be refused before it takes a tick, and
    /// must change nothing.
    fn refusal(
        shared: &Shared,
        edit: impl FnOnce(&mut Shared, &mut NextStamp<'_>) -> Result<(), Error>,
    ) -> Error {
        let mut after = shared.clone();
        let error = edit(&mut after, &mut none).unwrap_err();
        assert_eq!(after, *shared, "{error:?}");
        error
    }

    /// Whatever an edit leaves must open again.
    fn assert_saves(shared: &Shared) {
        let notes = Notes::default();
        let bytes = encode_body(shared, &notes, A).unwrap();
        assert!(decode_body(&bytes, 1, A) == Ok((shared.clone(), notes)));
    }

    fn versions(shared: &Shared, field: HistoryField) -> Vec<(Stamp, String, bool, bool)> {
        let versions = shared.reveal(E, field).unwrap();
        let version = |version: &RevealedVersion| {
            let RevealedVersion {
                stamp,
                value,
                current,
                conflicting,
                ..
            } = version;
            (*stamp, value.to_string(), *current, *conflicting)
        };
        versions.iter().map(version).collect()
    }

    /// The conflict in section 3 of merging: `A:8` "red" and `B:9` "blue", both
    /// after `A:5` "old".
    fn conflict() -> Shared {
        let start = vault(entry(
            2,
            &[at(A, 5)],
            vec![(7, history(&[(at(A, 5), text("old"))]))],
        ));
        let (mut on_a, mut on_b) = (start.clone(), start);
        on_a.edit(E, &mut from(A, 8), vec![password("red")])
            .unwrap();
        on_b.edit(E, &mut from(B, 9), vec![password("blue")])
            .unwrap();
        on_a.merge(&on_b)
    }

    // What fits which type.

    #[test]
    fn edits_fit_the_type_of_the_entry() {
        for kind in [0, 1, 2, 3, UNKNOWN] {
            for (edit, _, kinds) in one_of_each() {
                let mut shared = full(kind);
                let what = format!("{edit:?} on type {kind}");
                if kinds.contains(&kind) {
                    let result = shared.edit(E, &mut from(A, 10), vec![edit]);
                    assert_eq!(result, Ok(()), "{what}");
                    assert_saves(&shared);
                } else {
                    let error = refusal(&shared, |shared, next| shared.edit(E, next, vec![edit]));
                    assert_eq!(error, Error::NotAllowedForType, "{what}");
                }
            }
        }
    }

    #[test]
    fn values_of_a_new_entry_fit_its_type() {
        for (kind, number) in [
            (EntryType::Code, 1),
            (EntryType::Password, 2),
            (EntryType::Token, 3),
        ] {
            let edits = one_of_each().into_iter();
            // A new entry has no website to remove.
            let edits = edits.filter(|(edit, ..)| !matches!(edit, Edit::RemoveWebsite(_)));
            for (edit, field, kinds) in edits {
                let mut shared = full(1);
                let what = format!("{edit:?} on type {number}");
                // The others fit, so only this one decides.
                let edits = if field == 1 {
                    vec![edit]
                } else {
                    vec![name("Name"), edit]
                };
                if kinds.contains(&number) {
                    let result = shared.add_entry(OTHER, kind, &mut from(A, 10), edits);
                    assert_eq!(result, Ok(()), "{what}");
                    assert_eq!(shared.entries[&OTHER].kind, number);
                    assert!(shared.entries[&OTHER].fields.contains_key(&field));
                    assert_saves(&shared);
                } else {
                    let error = refusal(&shared, |shared, next| {
                        shared.add_entry(OTHER, kind, next, edits)
                    });
                    assert_eq!(error, Error::NotAllowedForType, "{what}");
                }
            }
        }
    }

    /// Picking a version and clearing are edits of the field too.
    #[test]
    fn histories_fit_the_type_of_the_entry() {
        for (field, kinds) in [
            (HistoryField::Notes, &[1, 2, 3][..]),
            (HistoryField::Otp, &[1, 2]),
            (HistoryField::Password, &[2]),
            (HistoryField::Token, &[3]),
        ] {
            for kind in [0, 1, 2, 3, UNKNOWN] {
                let shared = full(kind);
                let pick = shared.reveal(E, field).unwrap()[1].stamp;
                if kinds.contains(&kind) {
                    let mut picked = shared.clone();
                    let result = picked.choose_version(E, &mut from(A, 10), field, pick);
                    assert_eq!(result, Ok(()), "{field:?} on type {kind}");
                    assert_saves(&picked);
                    let mut cleared = shared;
                    let result = cleared.clear_history(E, &mut from(A, 10), field);
                    assert_eq!(result, Ok(()), "{field:?} on type {kind}");
                    assert_saves(&cleared);
                    continue;
                }
                let errors = [
                    refusal(&shared, |shared, next| {
                        shared.choose_version(E, next, field, pick)
                    }),
                    refusal(&shared, |shared, next| shared.clear_history(E, next, field)),
                ];
                assert_eq!(errors, [Error::NotAllowedForType; 2], "{field:?}, {kind}");
            }
        }
    }

    // Values and limits.

    #[test]
    fn values_have_limits() {
        let long = |bytes| -> Zeroizing<String> {
            let mut text = "x".repeat(bytes % 2);
            while text.len() < bytes {
                // 2 bytes in UTF-8.
                text.push('é');
            }
            text.into()
        };
        type FromText = fn(Zeroizing<String>) -> Edit;
        let cases: [(EntryType, u64, usize, FromText); 7] = [
            (EntryType::Password, 2, 1024, Edit::Name),
            (EntryType::Password, 2, 1024, |text| {
                Edit::Account(Some(text))
            }),
            (EntryType::Password, 2, 64, |text| Edit::Icon(Some(text))),
            (EntryType::Password, 2, 65_536, Edit::Notes),
            (EntryType::Password, 2, 4096, Edit::Password),
            (EntryType::Token, 3, 65_536, Edit::Token),
            (EntryType::Password, 2, 2048, |address| Edit::AddWebsite {
                address,
                subdomains: false,
            }),
        ];
        for (new_kind, kind, limit, from_text) in cases {
            let edit = |length| from_text(long(length));
            for length in [0, limit] {
                let mut shared = full(kind);
                let result = shared.edit(E, &mut from(A, 10), vec![edit(length)]);
                assert_eq!(result, Ok(()), "{:?}, {length} bytes", edit(0));
                let new = shared.add_entry(OTHER, new_kind, &mut from(A, 20), vec![edit(length)]);
                assert_eq!(new, Ok(()), "{:?}, {length} bytes", edit(0));
                assert_saves(&shared);
            }
            let shared = full(kind);
            let errors = [
                refusal(&shared, |shared, next| {
                    shared.edit(E, next, vec![edit(limit + 1)])
                }),
                refusal(&shared, |shared, next| {
                    shared.add_entry(OTHER, new_kind, next, vec![edit(limit + 1)])
                }),
            ];
            assert_eq!(errors, [Error::TooLarge; 2], "{:?}", edit(0));
        }
    }

    #[test]
    fn numbers_and_secrets_have_a_range() {
        for (kind, new_kind, edit, valid) in [
            (1, EntryType::Code, Edit::IconHue(Some(0)), true),
            (1, EntryType::Code, Edit::IconHue(Some(359)), true),
            (1, EntryType::Code, Edit::IconHue(Some(360)), false),
            (1, EntryType::Code, Edit::IconHue(Some(u16::MAX)), false),
            (1, EntryType::Code, Edit::Otp(otp(1, 6, 1)), true),
            (1, EntryType::Code, Edit::Otp(otp(128, 8, 300)), true),
            (1, EntryType::Code, Edit::Otp(otp(0, 6, 30)), false),
            (1, EntryType::Code, Edit::Otp(otp(129, 6, 30)), false),
            (1, EntryType::Code, Edit::Otp(otp(20, 5, 30)), false),
            (1, EntryType::Code, Edit::Otp(otp(20, 9, 30)), false),
            (1, EntryType::Code, Edit::Otp(otp(20, 6, 0)), false),
            (1, EntryType::Code, Edit::Otp(otp(20, 6, 301)), false),
            (3, EntryType::Token, Edit::TokenExpiry(Some(0)), true),
            (3, EntryType::Token, Edit::TokenExpiry(Some(u64::MAX)), true),
        ] {
            let mut shared = full(kind);
            if valid {
                let result = shared.edit(E, &mut from(A, 10), vec![edit.clone()]);
                assert_eq!(result, Ok(()), "{edit:?}");
                let new = shared.add_entry(OTHER, new_kind, &mut from(A, 20), vec![edit]);
                assert_eq!(new, Ok(()));
                assert_saves(&shared);
                continue;
            }
            let errors = [
                refusal(&shared, |shared, next| {
                    shared.edit(E, next, vec![edit.clone()])
                }),
                refusal(&shared, |shared, next| {
                    shared.add_entry(OTHER, new_kind, next, vec![edit.clone()])
                }),
            ];
            assert_eq!(errors, [Error::InvalidValue; 2], "{edit:?}");
        }
    }

    #[test]
    fn entry_has_at_most_100_websites() {
        let address = |number| format!("https://{number}.example");
        let adds = |count| (0..count).map(|n| add(&address(n), false)).collect();
        let mut shared = vault(entry(2, &[at(A, 1)], vec![]));
        let error = refusal(&shared, |shared, next| {
            shared.add_entry(OTHER, EntryType::Password, next, adds(101))
        });
        assert_eq!(error, Error::TooLarge);
        let added = shared.add_entry(OTHER, EntryType::Password, &mut from(A, 2), adds(100));
        assert_eq!(added, Ok(()));

        let next = &mut from(A, 200);
        let too_many = |shared: &Shared, number| {
            let error = refusal(shared, |shared, next| {
                shared.edit(OTHER, next, vec![add(&address(number), false)])
            });
            assert_eq!(error, Error::TooLarge);
        };
        too_many(&shared, 100);
        // Changing one that is there adds none, and a removed one does not count.
        assert_eq!(
            shared.edit(OTHER, next, vec![add(&address(5), true)]),
            Ok(())
        );
        assert_eq!(shared.edit(OTHER, next, vec![remove(&address(5))]), Ok(()));
        assert_eq!(
            shared.edit(OTHER, next, vec![add(&address(100), true)]),
            Ok(())
        );
        // The removed one would count again.
        too_many(&shared, 5);
        // What counts is how many there are after the whole edit.
        let swap = |out: &[u32], into: &[u32]| -> Vec<_> {
            let out = out.iter().map(|number| remove(&address(*number)));
            let into = into.iter().map(|number| add(&address(*number), true));
            into.chain(out).collect()
        };
        let error = refusal(&shared, |shared, next| {
            shared.edit(OTHER, next, swap(&[6], &[5, 101]))
        });
        assert_eq!(error, Error::TooLarge);
        let mut swapped = shared.clone();
        let result = swapped.edit(OTHER, next, swap(&[6, 7], &[5, 101]));
        assert_eq!(result, Ok(()));
        assert_eq!(swapped.list()[1].websites.len(), 100);

        // After a merge there can be more. Those can still be changed and removed.
        let mut other = shared.clone();
        other.edit(OTHER, next, vec![remove(&address(0))]).unwrap();
        other
            .edit(OTHER, next, vec![add(&address(200), true)])
            .unwrap();
        let next = &mut from(B, 1000);
        shared.edit(OTHER, next, vec![remove(&address(1))]).unwrap();
        shared
            .edit(OTHER, next, vec![add(&address(201), true)])
            .unwrap();
        // This wins over the removal.
        shared
            .edit(OTHER, next, vec![add(&address(0), true)])
            .unwrap();
        let mut merged = shared.merge(&other);
        assert_eq!(merged.list()[1].websites.len(), 101);
        too_many(&merged, 5);
        assert_eq!(
            merged.edit(OTHER, next, vec![add(&address(7), true)]),
            Ok(())
        );
        assert_eq!(merged.edit(OTHER, next, vec![remove(&address(7))]), Ok(()));
        too_many(&merged, 5);
        assert_eq!(merged.edit(OTHER, next, vec![remove(&address(8))]), Ok(()));
        assert_eq!(
            merged.edit(OTHER, next, vec![add(&address(5), true)]),
            Ok(())
        );
        assert_saves(&merged);
    }

    /// Limits are not checked when reading, so longer values can be there. They
    /// count only for what the user enters.
    #[test]
    fn longer_values_from_a_file_can_be_picked_and_removed_but_not_entered() {
        let address = "a".repeat(2049);
        let long = "x".repeat(4097);
        let mut shared = vault(entry(
            2,
            &[at(A, 5)],
            vec![
                (
                    7,
                    history(&[(at(A, 2), text(&long)), (at(A, 3), text("b"))]),
                ),
                (10, website(&address, at(A, 4), Value::Uint(0))),
            ],
        ));
        let errors = [add(&address, true), password(&long)]
            .map(|edit| refusal(&shared, |shared, next| shared.edit(E, next, vec![edit])));
        assert_eq!(errors, [Error::TooLarge; 2]);

        let next = &mut from(A, 6);
        let picked = shared.choose_version(E, next, HistoryField::Password, at(A, 2));
        assert_eq!(picked, Ok(()));
        let current = &versions(&shared, HistoryField::Password)[0];
        assert_eq!(*current, (at(A, 6), long, true, false));
        assert_saves(&shared);
        assert_eq!(shared.edit(E, next, vec![remove(&address)]), Ok(()));
        let cleared = shared.clear_history(E, next, HistoryField::Password);
        assert_eq!(cleared, Ok(()));
        assert_saves(&shared);
    }

    // Order of the checks.

    #[test]
    fn missing_and_trashed_entries_are_not_found() {
        for (shared, id) in [(full(1), OTHER), (trashed(full(1)), E)] {
            for (edit, ..) in one_of_each() {
                let error = refusal(&shared, |shared, next| shared.edit(id, next, vec![edit]));
                assert_eq!(error, Error::NotFound);
            }
            for (field, _) in HISTORIES {
                let errors = [
                    refusal(&shared, |shared, next| {
                        shared.choose_version(id, next, field, at(A, 4))
                    }),
                    refusal(&shared, |shared, next| {
                        shared.clear_history(id, next, field)
                    }),
                ];
                assert_eq!(errors, [Error::NotFound; 2], "{field:?}");
            }
            let error = refusal(&shared, |shared, _| shared.trash(id, 2000));
            assert_eq!(error, Error::NotFound);
            assert_eq!(shared.code(id, 59_000), Err(Error::NotFound));
            // Before the value: there is none.
            let error = refusal(&shared, |shared, next| shared.edit(id, next, vec![]));
            assert_eq!(error, Error::NotFound);
        }
        let shared = trashed(full(1));
        let errors = [
            refusal(&shared, |shared, next| shared.restore(OTHER, next)),
            refusal(&shared, |shared, _| shared.erase(OTHER)),
        ];
        assert_eq!(errors, [Error::NotFound; 2]);
    }

    #[test]
    fn only_entries_in_the_trash_are_restored_and_erased() {
        let mut restored = trashed(full(1));
        restored.restore(E, &mut from(A, 10)).unwrap();
        for shared in [full(1), full(UNKNOWN), restored] {
            let errors = [
                refusal(&shared, |shared, next| shared.restore(E, next)),
                refusal(&shared, |shared, _| shared.erase(E)),
            ];
            assert_eq!(errors, [Error::NotAllowedForType; 2]);
        }
    }

    #[test]
    fn first_failed_check_decides() {
        let long = "x".repeat(70_000);
        let edit = |shared: &Shared, edit| {
            refusal(shared, |shared, next| shared.edit(E, next, vec![edit]))
        };
        let new = |edits| {
            refusal(&full(1), |shared, next| {
                shared.add_entry(OTHER, EntryType::Code, next, edits)
            })
        };
        let pick = |shared: &Shared, field| {
            refusal(shared, |shared, next| {
                shared.choose_version(E, next, field, at(C, 77))
            })
        };
        let wrong_hue = || Edit::IconHue(Some(360));
        let missing = "https://missing.example";

        // In the trash, before the type.
        assert_eq!(edit(&trashed(full(1)), password(&long)), Error::NotFound);
        assert_eq!(
            pick(&trashed(full(1)), HistoryField::Token),
            Error::NotFound
        );
        // The type, before the version, website or value.
        assert_eq!(edit(&full(1), password(&long)), Error::NotAllowedForType);
        assert_eq!(
            edit(&full(2), Edit::Otp(otp(0, 6, 30))),
            Error::NotAllowedForType
        );
        assert_eq!(edit(&full(3), remove(missing)), Error::NotAllowedForType);
        assert_eq!(edit(&full(UNKNOWN), wrong_hue()), Error::NotAllowedForType);
        assert_eq!(
            pick(&full(1), HistoryField::Token),
            Error::NotAllowedForType
        );
        // The website, before the limit.
        assert_eq!(edit(&full(1), remove(&long)), Error::NotFound);

        // Several values: each check for all of them, before the next check.
        let password = || password("red");
        assert_eq!(
            new(vec![remove(missing), wrong_hue(), name(&long), password()]),
            Error::NotAllowedForType
        );
        assert_eq!(
            new(vec![name(&long), wrong_hue(), remove(missing)]),
            Error::NotFound
        );
        assert_eq!(new(vec![name(&long), wrong_hue()]), Error::InvalidValue);
        assert_eq!(new(vec![name(&long), name("a")]), Error::InvalidValue);
        assert_eq!(new(vec![name(&long)]), Error::TooLarge);
    }

    /// The same for an entry that is there: one wrong value, and none is written.
    #[test]
    fn several_edits_are_refused_together() {
        let there = "https://there.example";
        for (edits, expected) in [
            (vec![], Error::InvalidValue),
            (vec![name("a"), name("a")], Error::InvalidValue),
            (
                vec![password("a"), name("a"), password("b")],
                Error::InvalidValue,
            ),
            (vec![add(there, true), remove(there)], Error::InvalidValue),
            (
                vec![name("a"), Edit::IconHue(Some(360))],
                Error::InvalidValue,
            ),
            (
                vec![name("a"), remove("https://a.example")],
                Error::NotFound,
            ),
            (
                vec![name("a"), Edit::Token(string("a"))],
                Error::NotAllowedForType,
            ),
            (
                vec![password("a"), add(there, true), name(&"x".repeat(1025))],
                Error::TooLarge,
            ),
        ] {
            let what = format!("{edits:?}");
            let error = refusal(&full(2), |shared, next| shared.edit(E, next, edits));
            assert_eq!(error, expected, "{what}");
        }
    }

    /// The error of the clock comes last, also after some values got their tick.
    #[test]
    fn edit_without_a_tick_changes_nothing() {
        let same = |shared: &Shared, before: &Shared, result| {
            assert_eq!(result, Err(Error::ClockExhausted));
            assert_eq!(shared, before);
        };
        let ends = &mut || Err(Error::ClockExhausted);
        let before = full(2);
        let mut shared = before.clone();
        let result = shared.edit(E, ends, vec![name("New")]);
        same(&shared, &before, result);
        let result = shared.edit(E, ends, vec![password("new")]);
        same(&shared, &before, result);
        let result = shared.edit(E, ends, vec![add("https://new.example", true)]);
        same(&shared, &before, result);
        let result = shared.choose_version(E, ends, HistoryField::Password, at(A, 3));
        same(&shared, &before, result);
        let result = shared.clear_history(E, ends, HistoryField::Password);
        same(&shared, &before, result);

        let mut left = vec![at(A, 10)];
        let once = &mut || left.pop().ok_or(Error::ClockExhausted);
        let edits = vec![name("New"), password("new")];
        let result = shared.add_entry(OTHER, EntryType::Password, once, edits);
        same(&shared, &before, result);

        let before = trashed(before);
        let mut shared = before.clone();
        let result = shared.restore(E, ends);
        same(&shared, &before, result);
    }

    /// A change with such a stamp would be lost in the next merge.
    #[test]
    fn stamps_must_be_new() {
        let one = |stamp| move || Ok(stamp);
        // The included list goes up to `A:9`, the trash list to `B:20`.
        let mut before = full(2);
        let ahead = Some((1000, seen(&[at(A, 9), at(B, 20)])));
        before.entries.get_mut(&E).unwrap().trash = ahead;
        let visible = {
            let mut shared = before.clone();
            shared.entries.get_mut(&E).unwrap().included = seen(&[at(A, 9), at(C, 12)]);
            shared
        };
        for stamp in [
            at(A, 9),
            at(C, 9),
            at(C, 12),
            at(B, 20),
            at(C, 20),
            at(A, 0),
            at(A, 1 << 63),
        ] {
            let check = |before: &Shared, edit: &dyn Fn(&mut Shared) -> Result<(), Error>| {
                let mut shared = before.clone();
                assert_eq!(edit(&mut shared), Err(Error::InvalidValue), "{stamp:?}");
                assert_eq!(shared, *before);
            };
            check(&before, &|shared| shared.restore(E, &mut one(stamp)));
            check(&visible, &|shared| {
                shared.edit(E, &mut one(stamp), vec![name("New")])
            });
            check(&visible, &|shared| {
                shared.edit(E, &mut one(stamp), vec![password("new")])
            });
            check(&visible, &|shared| {
                shared.edit(E, &mut one(stamp), vec![remove("https://there.example")])
            });
            check(&visible, &|shared| {
                shared.clear_history(E, &mut one(stamp), HistoryField::Password)
            });
        }
        // The same stamp for two values.
        let edits = vec![name("New"), password("new")];
        let result =
            before
                .clone()
                .add_entry(OTHER, EntryType::Password, &mut one(at(A, 30)), edits);
        assert_eq!(result, Err(Error::InvalidValue));

        for stamp in [at(A, 21), at(C, (1 << 63) - 1)] {
            let mut shared = before.clone();
            assert_eq!(shared.restore(E, &mut one(stamp)), Ok(()));
            assert!(!shared.entries[&E].in_trash());
            let mut shared = visible.clone();
            assert_eq!(shared.edit(E, &mut one(stamp), vec![name("New")]), Ok(()));
        }
    }

    // What each edit writes.

    #[test]
    fn edits_write_one_field_and_the_included_list() {
        let stamp = at(B, 10);
        let single = |value| Field::Single(stamp, value);
        let after = |old: &[&str], new: Value| {
            let old = old.iter().zip(3..);
            let old = old.map(|(value, tick)| (at(A, tick), text(value)));
            history(&old.chain([(stamp, new)]).collect::<Vec<_>>())
        };
        let websites = |address: &str, value| {
            let mut field = website("https://there.example", at(A, 7), Value::Uint(0));
            if let Field::Items(items) = &mut field {
                items.insert(ItemKey(text(address)), (stamp, value));
            }
            field
        };
        for (kind, edit, number, field) in [
            (1, name("Mail"), 1, single(text("Mail"))),
            (1, Edit::Account(Some(string("me"))), 2, single(text("me"))),
            (1, Edit::Account(None), 2, single(Value::Null)),
            (1, Edit::Icon(Some(string("star"))), 3, single(text("star"))),
            (1, Edit::Icon(None), 3, single(Value::Null)),
            (1, Edit::IconHue(Some(120)), 4, single(Value::Uint(120))),
            (1, Edit::IconHue(None), 4, single(Value::Null)),
            (
                1,
                Edit::Notes(string("three")),
                5,
                after(&["one", "two"], text("three")),
            ),
            (
                2,
                password("three"),
                7,
                after(&["one", "two"], text("three")),
            ),
            // Writing what is there already is a normal edit.
            (2, password("two"), 7, after(&["one", "two"], text("two"))),
            (
                3,
                Edit::Token(string("three")),
                8,
                after(&["one", "two"], text("three")),
            ),
            (
                3,
                Edit::TokenExpiry(Some(20_819)),
                9,
                single(Value::Uint(20_819)),
            ),
            (3, Edit::TokenExpiry(None), 9, single(Value::Null)),
            (
                1,
                add("https://a.example", false),
                10,
                websites("https://a.example", Value::Uint(0)),
            ),
            (
                1,
                add("https://a.example", true),
                10,
                websites("https://a.example", Value::Uint(1)),
            ),
            (
                1,
                add("https://there.example", true),
                10,
                websites("https://there.example", Value::Uint(1)),
            ),
            (
                1,
                remove("https://there.example"),
                10,
                websites("https://there.example", Value::Null),
            ),
        ] {
            let mut expected = full(kind);
            let entry = expected.entries.get_mut(&E).unwrap();
            entry.fields.insert(number, field);
            entry.included = seen(&[at(A, 9), stamp]);
            let mut shared = full(kind);
            shared
                .edit(E, &mut from(B, 10), vec![edit.clone()])
                .unwrap();
            assert_eq!(shared, expected, "{edit:?}");
        }
    }

    #[test]
    fn websites_are_removed_only_once() {
        let mut shared = full(1);
        let address = "https://there.example";
        let next = &mut from(B, 10);
        shared.edit(E, next, vec![remove(address)]).unwrap();
        for address in [address, "https://There.example", ""] {
            let error = refusal(&shared, |shared, next| {
                shared.edit(E, next, vec![remove(address)])
            });
            assert_eq!(error, Error::NotFound);
        }
        shared.edit(E, next, vec![add(address, false)]).unwrap();
        assert_eq!(shared.edit(E, next, vec![remove(address)]), Ok(()));
        // An entry without the field.
        let shared = vault(entry(1, &[], vec![]));
        let error = refusal(&shared, |shared, next| {
            shared.edit(E, next, vec![remove(address)])
        });
        assert_eq!(error, Error::NotFound);
    }

    /// The entry of the worked example in section 12 of the format. Its name has
    /// the tick after this device's own record.
    #[test]
    fn new_entry_is_the_one_in_the_worked_example() {
        let device = DeviceId(hex("a1a2a3a4a5a6a7a8").try_into().unwrap());
        let (expected, _) = decode_body(&hex(BODY), 1, device).unwrap();
        let mut shared = expected.clone();
        shared.entries.clear();
        let id = EntryId(hex("f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff").try_into().unwrap());
        // In another order than the fields.
        let edits = vec![Edit::Otp(example_otp()), name("Example")];
        let next = &mut from(device, 0x01a2_ce8b_d400_0007);
        shared.add_entry(id, EntryType::Code, next, edits).unwrap();
        assert_eq!(shared, expected);
    }

    #[test]
    fn values_of_a_new_entry_take_ticks_in_order() {
        let mut shared = Shared::default();
        let edits = vec![
            // By encoded address: the shorter one first.
            add("aa", true),
            password("red"),
            add("b", false),
            Edit::Notes(string("note")),
            add("a", false),
            Edit::IconHue(None),
            name("Mail"),
        ];
        let next = &mut from(A, 1);
        shared
            .add_entry(E, EntryType::Password, next, edits)
            .unwrap();
        let website = |address, tick, value| (ItemKey(text(address)), (at(A, tick), value));
        let websites = [
            website("a", 5, Value::Uint(0)),
            website("b", 6, Value::Uint(0)),
            website("aa", 7, Value::Uint(1)),
        ];
        let expected = entry(
            2,
            &[at(A, 7)],
            vec![
                (1, Field::Single(at(A, 1), text("Mail"))),
                (4, Field::Single(at(A, 2), Value::Null)),
                (5, history(&[(at(A, 3), text("note"))])),
                (7, history(&[(at(A, 4), text("red"))])),
                (10, Field::Items(websites.into())),
            ],
        );
        assert_eq!(shared.entries, [(E, expected)].into());

        // Without values it takes no tick.
        shared
            .add_entry(OTHER, EntryType::Token, &mut none, vec![])
            .unwrap();
        assert_eq!(shared.entries[&OTHER], entry(3, &[], vec![]));
    }

    /// Only what is given changes, whatever the order in which it is given.
    #[test]
    fn several_edits_take_ticks_in_order() {
        let mut edits = vec![
            add("https://bb.example", true),
            password("three"),
            remove("https://there.example"),
            add("https://a.example", false),
            name("New name"),
        ];
        let mut results = [false, true].map(|reversed| {
            if reversed {
                edits.reverse();
            }
            let mut shared = full(2);
            shared.edit(E, &mut from(B, 10), edits.clone()).unwrap();
            assert_saves(&shared);
            shared
        });
        assert_eq!(results[0], results[1]);

        let before = &full(2).entries[&E];
        let after = results[0].entries.get_mut(&E).unwrap();
        assert_eq!(after.included, seen(&[at(A, 9), at(B, 14)]));
        assert_eq!(after.fields[&1], Field::Single(at(B, 10), text("New name")));
        let password = history(&[
            (at(A, 3), text("one")),
            (at(A, 4), text("two")),
            (at(B, 11), text("three")),
        ]);
        assert_eq!(after.fields[&7], password);
        // By encoded address: the shorter one first.
        let website = |address, tick, value| (ItemKey(text(address)), (at(B, tick), value));
        let websites = [
            website("https://a.example", 12, Value::Uint(0)),
            website("https://bb.example", 13, Value::Uint(1)),
            website("https://there.example", 14, Value::Null),
        ];
        assert_eq!(after.fields[&10], Field::Items(websites.into()));
        for field in [5, 6, 8] {
            assert_eq!(after.fields[&field], before.fields[&field]);
        }
    }

    #[test]
    fn new_entry_refuses_two_edits_of_one_thing() {
        for (kind, edits) in [
            (EntryType::Password, vec![name("a"), name("a")]),
            (
                EntryType::Password,
                vec![password("a"), name("a"), password("b")],
            ),
            (
                EntryType::Code,
                vec![add("a", true), add("b", true), add("a", false)],
            ),
            (
                EntryType::Token,
                vec![Edit::TokenExpiry(None), Edit::TokenExpiry(Some(1))],
            ),
        ] {
            let error = refusal(&full(1), |shared, next| {
                shared.add_entry(OTHER, kind, next, edits)
            });
            assert_eq!(error, Error::InvalidValue);
        }
    }

    #[test]
    fn new_entry_needs_a_new_id() {
        let mut shared = full(1);
        shared.erased.insert(OTHER, seen(&[at(A, 1)]));
        for id in [E, OTHER] {
            let error = refusal(&shared, |shared, next| {
                shared.add_entry(id, EntryType::Code, next, vec![name("a")])
            });
            assert_eq!(error, Error::InvalidValue);
        }
    }

    #[test]
    fn picking_a_version_ends_the_conflict() {
        let shared = conflict();
        assert_eq!(shared.list()[0].conflicts, [HistoryField::Password]);
        assert_eq!(
            versions(&shared, HistoryField::Password),
            [
                (at(B, 9), "blue".into(), true, true),
                (at(A, 8), "red".into(), false, true),
                (at(A, 5), "old".into(), false, false),
            ]
        );
        for (pick, value) in [(at(A, 8), "red"), (at(B, 9), "blue"), (at(A, 5), "old")] {
            let mut shared = shared.clone();
            let next = &mut from(B, 12);
            let picked = shared.choose_version(E, next, HistoryField::Password, pick);
            assert_eq!(picked, Ok(()));
            assert_eq!(shared.list()[0].conflicts, []);
            assert_eq!(
                versions(&shared, HistoryField::Password),
                [
                    (at(B, 12), value.into(), true, false),
                    (at(B, 9), "blue".into(), false, false),
                    (at(A, 8), "red".into(), false, false),
                    (at(A, 5), "old".into(), false, false),
                ]
            );
            let entry = &shared.entries[&E];
            assert_eq!(entry.included, seen(&[at(A, 8), at(B, 12)]));
            assert_saves(&shared);
        }
    }

    #[test]
    fn missing_versions_are_not_found() {
        let empty = vault(entry(
            2,
            &[at(A, 5)],
            vec![(7, Field::History(History::default()))],
        ));
        let no_field = vault(entry(2, &[], vec![]));
        for (shared, pick) in [
            (conflict(), at(A, 9)),
            (conflict(), at(C, 8)),
            (empty, at(A, 5)),
            (no_field, at(A, 5)),
        ] {
            let error = refusal(&shared, |shared, next| {
                shared.choose_version(E, next, HistoryField::Password, pick)
            });
            assert_eq!(error, Error::NotFound);
        }
    }

    #[test]
    fn clearing_takes_a_tick_only_if_something_was_replaced() {
        let mut shared = full(2);
        let next = &mut from(B, 10);
        shared
            .clear_history(E, next, HistoryField::Password)
            .unwrap();
        let expected = {
            let mut expected = full(2);
            let entry = expected.entries.get_mut(&E).unwrap();
            entry.included = seen(&[at(A, 9), at(B, 10)]);
            if let Some(Field::History(history)) = entry.fields.get_mut(&7) {
                history.cleared = seen(&[at(A, 3)]);
                history.versions.remove(&at(A, 3));
            }
            expected
        };
        assert_eq!(shared, expected);
        assert_saves(&shared);

        // Nothing is left to clear, and two versions in conflict are not replaced.
        let mut two = conflict();
        two.clear_history(E, next, HistoryField::Password).unwrap();
        assert_eq!(two.list()[0].conflicts, [HistoryField::Password]);
        let empty = vault(entry(2, &[], vec![(7, Field::History(History::default()))]));
        for before in [shared, two, empty, vault(entry(2, &[], vec![]))] {
            let mut shared = before.clone();
            let result = shared.clear_history(E, &mut none, HistoryField::Password);
            assert_eq!(result, Ok(()));
            assert_eq!(shared, before);
        }
    }

    /// B erased the entry without having seen that A cleared the old password. A
    /// copy on C still has it, with an edit that nobody has seen.
    #[test]
    fn cleared_password_does_not_come_back_with_an_erased_entry() {
        let start = full(2);
        let mut on_b = trashed(start.clone());
        on_b.erase(E).unwrap();
        let mut on_a = start.clone();
        on_a.clear_history(E, &mut from(A, 10), HistoryField::Password)
            .unwrap();
        let mut on_c = start;
        on_c.edit(E, &mut from(C, 11), vec![name("New")]).unwrap();

        let all = on_b.merge(&on_a).merge(&on_c);
        let passwords = all.reveal(E, HistoryField::Password).unwrap();
        assert_eq!(passwords.len(), 1);
        assert_eq!(*passwords[0].value, "two");
    }

    /// The example of trimming in section 6 of merging.
    #[test]
    fn twelfth_password_drops_the_first() {
        let mut shared = vault(entry(2, &[], vec![]));
        let next = &mut from(A, 1);
        for number in 1..=12 {
            let edit = password(&number.to_string());
            shared.edit(E, next, vec![edit]).unwrap();
        }
        let left = versions(&shared, HistoryField::Password);
        let values: Vec<_> = left.iter().map(|(_, value, ..)| value.as_str()).collect();
        assert_eq!(
            values,
            ["12", "11", "10", "9", "8", "7", "6", "5", "4", "3", "2"]
        );
        assert_eq!(shared.entries[&E].included, seen(&[at(A, 12)]));
        assert_saves(&shared);
    }

    // Trash.

    /// The examples of trash in section 5 and of restoring in section 6 of
    /// merging.
    #[test]
    fn trash_restore_and_erase() {
        let mut shared = vault(entry(2, &[at(A, 5)], vec![]));
        shared.trash(E, 1000).unwrap();
        assert_eq!(shared.entries[&E].trash, Some((1000, seen(&[at(A, 5)]))));
        assert_eq!(shared.entries[&E].included, seen(&[at(A, 5)]));
        assert_eq!(shared.list()[0].in_trash, Some(1000));

        shared.restore(E, &mut from(B, 9)).unwrap();
        let entry = &shared.entries[&E];
        assert_eq!(entry.included, seen(&[at(A, 5), at(B, 9)]));
        assert_eq!(entry.trash, Some((1000, seen(&[at(A, 5)]))));
        assert_eq!(shared.list()[0].in_trash, None);
        assert_saves(&shared);

        // An earlier date now: the later one stays, and the lists join.
        shared.trash(E, 900).unwrap();
        let both = seen(&[at(A, 5), at(B, 9)]);
        assert_eq!(shared.entries[&E].trash, Some((1000, both.clone())));
        shared.restore(E, &mut from(B, 10)).unwrap();
        shared.trash(E, 1500).unwrap();
        let both = seen(&[at(A, 5), at(B, 10)]);
        assert_eq!(shared.entries[&E].trash, Some((1500, both.clone())));
        assert_eq!(shared.list()[0].in_trash, Some(1500));

        shared.erase(E).unwrap();
        assert!(shared.entries.is_empty() && shared.list().is_empty());
        assert_eq!(shared.erased, [(E, both)].into());
        assert_saves(&shared);
    }

    /// The trash list can name more than the entry holds: it joins the list from
    /// before, and what is erased is only what the entry holds.
    #[test]
    fn erasing_keeps_the_included_list() {
        let mut shared = vault(entry(2, &[at(A, 5)], vec![]));
        let ahead = Some((1000, seen(&[at(A, 3), at(C, 9)])));
        shared.entries.get_mut(&E).unwrap().trash = ahead;
        shared.trash(E, 500).unwrap();
        let joined = seen(&[at(A, 5), at(C, 9)]);
        assert_eq!(shared.entries[&E].trash, Some((1000, joined)));
        shared.erase(E).unwrap();
        assert_eq!(shared.erased, [(E, seen(&[at(A, 5)]))].into());
    }

    #[test]
    fn unknown_types_can_be_trashed_restored_and_erased() {
        let mut shared = full(UNKNOWN);
        shared.trash(E, 1000).unwrap();
        shared.restore(E, &mut from(A, 10)).unwrap();
        shared.trash(E, 1000).unwrap();
        shared.erase(E).unwrap();
        assert_eq!(shared.erased, [(E, seen(&[at(A, 10)]))].into());
    }

    // What people see.

    /// The code of the current version, with the settings in it.
    #[test]
    fn code_uses_the_settings_of_the_current_version() {
        let mut shared = vault(entry(1, &[], vec![]));
        let next = &mut from(A, 1);
        shared
            .edit(E, next, vec![Edit::Otp(example_otp())])
            .unwrap();
        let code = |shared: &Shared, unix_ms| {
            let code = shared.code(E, unix_ms).unwrap();
            (code.code.to_string(), code.valid_seconds, code.period)
        };
        // The example in section 6 of the codes.
        assert_eq!(code(&shared, 59_000), ("287082".into(), 1, 30));

        // The SHA-512 row of RFC 6238 for 1111111109 seconds, the SHA-256 row for
        // 59, and a period of 60 with counter 1.
        let long = |algorithm, length, digits, period| {
            Edit::Otp(OtpSettings {
                secret: b"1234567890".repeat(7)[..length].to_vec().into(),
                algorithm,
                digits,
                period,
            })
        };
        shared
            .edit(E, next, vec![long(Algorithm::Sha512, 64, 8, 30)])
            .unwrap();
        assert_eq!(code(&shared, 1_111_111_109_000), ("25091201".into(), 1, 30));
        shared
            .edit(E, next, vec![long(Algorithm::Sha256, 32, 7, 30)])
            .unwrap();
        assert_eq!(code(&shared, 59_000), ("6119246".into(), 1, 30));
        shared
            .edit(E, next, vec![long(Algorithm::Sha1, 20, 8, 60)])
            .unwrap();
        assert_eq!(code(&shared, 60_000), ("94287082".into(), 60, 60));

        // Another device's newer one.
        let mut other = shared.clone();
        shared
            .edit(E, next, vec![Edit::Otp(otp(20, 6, 30))])
            .unwrap();
        other
            .edit(E, &mut from(B, 90), vec![Edit::Otp(example_otp())])
            .unwrap();
        let both = shared.merge(&other);
        assert_eq!(both.list()[0].conflicts, [HistoryField::Otp]);
        assert_eq!(code(&both, 59_000), ("287082".into(), 1, 30));
    }

    #[test]
    fn codes_and_passwords_can_have_a_code() {
        let combined = full(2);
        assert!(combined.list()[0].has_code);
        assert_eq!(combined.code(E, 59_000), full(1).code(E, 59_000));
        for kind in [3, UNKNOWN] {
            assert!(!full(kind).list()[0].has_code);
            let code = full(kind).code(E, 59_000);
            assert_eq!(code, Err(Error::NotAllowedForType), "{kind}");
        }
        for fields in [vec![], vec![(6, Field::History(History::default()))]] {
            for kind in [1, 2] {
                let shared = vault(entry(kind, &[], fields.clone()));
                assert!(!shared.list()[0].has_code);
                assert_eq!(shared.code(E, 59_000), Err(Error::NotFound));
            }
        }
    }

    #[test]
    fn a_list_says_whether_there_is_a_password() {
        assert!(full(2).list()[0].has_password);
        for kind in [1, 3, UNKNOWN] {
            assert!(!full(kind).list()[0].has_password, "{kind}");
        }
        assert!(!vault(entry(2, &[], vec![])).list()[0].has_password);
    }

    #[test]
    fn list_shows_every_entry() {
        let mut shared = Shared::default();
        let next = &mut from(A, 1);
        let edits = vec![
            name("Mail"),
            Edit::Account(Some(string("me"))),
            Edit::Icon(Some(string("star"))),
            Edit::IconHue(Some(359)),
            add("https://bb.example", true),
            add("https://c.example", false),
            add("https://a.example", false),
        ];
        shared.add_entry(E, EntryType::Code, next, edits).unwrap();
        shared
            .edit(E, next, vec![remove("https://a.example")])
            .unwrap();
        let edits = vec![Edit::TokenExpiry(Some(20_819)), Edit::Account(None)];
        shared
            .add_entry(OTHER, EntryType::Token, next, edits)
            .unwrap();
        shared.trash(OTHER, 1000).unwrap();
        // Fields of a later version, and a name and hue that were taken away.
        let later = entry(
            UNKNOWN,
            &[at(A, 90)],
            vec![
                (1, Field::Single(at(A, 88), Value::Null)),
                (4, Field::Single(at(A, 89), Value::Null)),
                (11, Field::Mark(Value::Null)),
            ],
        );
        shared.entries.insert(EntryId([0xe3; 16]), later);
        let zero = entry(1, &[at(A, 90)], vec![(0, Field::Mark(Value::Null))]);
        shared.entries.insert(EntryId([0xe0; 16]), zero);

        let [zero, code, token, later] = &shared.list()[..] else {
            panic!("another number of entries");
        };
        assert_eq!((code.id, code.kind), (E, 1));
        assert_eq!(*code.name, "Mail");
        assert_eq!(code.account, Some(string("me")));
        assert_eq!(code.icon, Some(string("star")));
        assert_eq!(code.icon_hue, Some(359));
        assert_eq!(code.token_expiry, None);
        // The removed one is gone, and the shorter one comes first.
        let websites = [
            (string("https://c.example"), false),
            (string("https://bb.example"), true),
        ];
        assert_eq!(code.websites, websites);
        assert_eq!(code.in_trash, None);
        assert_eq!(code.conflicts, []);
        assert!(!code.has_unknown_fields);

        assert_eq!((token.id, token.kind), (OTHER, 3));
        assert_eq!((&**token.name, &token.account), ("", &None));
        assert_eq!((&token.icon, token.icon_hue), (&None, None));
        assert_eq!(token.token_expiry, Some(20_819));
        assert_eq!(token.websites, []);
        assert_eq!(token.in_trash, Some(1000));

        assert_eq!((later.kind, &**later.name), (UNKNOWN, ""));
        assert_eq!(later.icon_hue, None);
        assert!(later.has_unknown_fields && zero.has_unknown_fields);
    }

    /// The greatest stamp of a value, whoever wrote it and in whatever kind of field.
    #[test]
    fn list_says_what_was_changed_last() {
        const MS: u64 = 65_536;
        let last = |shared: &Shared| shared.list()[0].last_change;
        let mut shared = vault(entry(2, &[at(A, 9 * MS)], vec![]));
        assert_eq!(last(&shared), None);
        shared
            .edit(E, &mut from(A, 10 * MS + 5), vec![password("a"), name("a")])
            .unwrap();
        assert_eq!(last(&shared), Some((10, A)));

        let mut other = shared.clone();
        let edits = vec![add("https://a.example", true)];
        shared.edit(E, &mut from(C, 20 * MS), edits).unwrap();
        assert_eq!(last(&shared), Some((20, C)));
        other
            .edit(E, &mut from(B, 21 * MS - 1), vec![password("b")])
            .unwrap();
        assert_eq!(last(&other), Some((20, B)));
        assert_eq!(last(&shared.merge(&other)), Some((20, B)));

        // These change no value.
        let mut merged = other.merge(&shared);
        merged
            .clear_history(E, &mut from(A, 30 * MS), HistoryField::Password)
            .unwrap();
        merged.trash(E, 31).unwrap();
        merged.restore(E, &mut from(A, 32 * MS)).unwrap();
        assert_eq!(last(&merged), Some((20, B)));
    }

    /// The whole entry, also its older versions and lists, as it is in the file.
    #[test]
    fn list_says_how_large_an_entry_is() {
        let of = |shared: &Shared| shared.list()[0].size;
        let length = |shared: &Shared| {
            let bytes = encode_body(shared, &Notes::default(), A).unwrap();
            bytes.len()
        };
        // a3 01 02 02 80 03 a0
        let empty = vault(entry(2, &[], vec![]));
        assert_eq!(of(&empty), 7);
        for shared in [full(2), trashed(full(1)), conflict()] {
            assert_eq!(of(&shared) - of(&empty), length(&shared) - length(&empty));
        }
    }

    /// Only in fields that the type has: the user could not end another conflict.
    #[test]
    fn conflicts_show_in_fields_that_fit_the_type() {
        // Written on two devices that had not seen each other.
        let of = |device| {
            let secret = if device == A { 10 } else { 20 };
            let value = if device == A { "a" } else { "b" };
            let mut fields = Record::new();
            for (tick, (_, field)) in (1..).zip(HISTORIES) {
                let value = match field {
                    6 => otp(secret, 6, 30).into_value(),
                    _ => text(value),
                };
                fields.insert(field, history(&[(at(device, tick), value)]));
            }
            fields
        };
        let with_all = |kind, device| Entry {
            kind,
            included: seen(&[at(device, 9)]),
            fields: of(device),
            trash: None,
        };
        for (kind, fitting) in [
            (1, &[HistoryField::Notes, HistoryField::Otp][..]),
            (
                2,
                &[
                    HistoryField::Notes,
                    HistoryField::Otp,
                    HistoryField::Password,
                ],
            ),
            (3, &[HistoryField::Notes, HistoryField::Token]),
            (UNKNOWN, &[]),
        ] {
            let every = vault(with_all(kind, A)).merge(&vault(with_all(kind, B)));
            assert_eq!(every.list()[0].conflicts, fitting, "type {kind}");

            for (field, number) in HISTORIES {
                let mut one = with_all(kind, B);
                one.fields.retain(|other, _| *other == number);
                let both = vault(with_all(kind, A)).merge(&vault(one));
                let shown: &[_] = if fitting.contains(&field) {
                    &[field]
                } else {
                    &[]
                };
                assert_eq!(both.list()[0].conflicts, shown, "{field:?}, type {kind}");
                // Both versions are there all the same.
                let versions = versions(&both, field);
                let marked = !shown.is_empty();
                assert!(versions.iter().all(|version| version.3 == marked));
                assert_eq!(versions.len(), 2);
            }
        }
    }

    /// Every secret is in the vault in several versions, and in the trash.
    #[test]
    fn list_and_debug_hold_no_secrets() {
        let secrets = ["note-1", "note-2", "pass-1", "pass-2", "token-1", "token-2"];
        let mut shared = Shared::default();
        let next = &mut from(A, 1);
        let mut id = 0;
        for in_trash in [false, true] {
            for kind in [EntryType::Code, EntryType::Password, EntryType::Token] {
                id += 1;
                let id = EntryId([id; 16]);
                let edits = vec![name("the-name"), Edit::Account(Some(string("the-account")))];
                shared.add_entry(id, kind, next, edits).unwrap();
                for version in ["1", "2"] {
                    let secret = |what: &str| string(&format!("{what}-{version}"));
                    let edits = [
                        Edit::Notes(secret("note")),
                        Edit::Password(secret("pass")),
                        Edit::Token(secret("token")),
                        Edit::Otp(example_otp()),
                    ];
                    for edit in edits {
                        // Those of the other types are refused.
                        let _ = shared.edit(id, next, vec![edit]);
                    }
                }
                if in_trash {
                    shared.trash(id, 1000).unwrap();
                }
            }
        }
        let list = shared.list();
        assert_eq!(list.len(), 6);
        // Everything in it, as text.
        let mut all = String::new();
        for entry in &list {
            let texts = [
                Some(&entry.name),
                entry.account.as_ref(),
                entry.icon.as_ref(),
            ];
            let websites = entry.websites.iter().map(|(address, _)| address);
            for text in texts.into_iter().flatten().chain(websites) {
                all.push_str(text);
            }
        }
        assert!(all.contains("the-name") && all.contains("the-account"));
        let revealed = shared.reveal(EntryId([1; 16]), HistoryField::Otp).unwrap();
        assert_eq!(revealed.len(), 2);
        let one_time = [
            "12345678901234567890",
            "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
            "287082",
        ];
        for secret in secrets.iter().chain(&one_time) {
            assert!(!all.contains(secret), "{secret}");
        }

        let edits: Vec<_> = one_of_each().into_iter().map(|(edit, ..)| edit).collect();
        let code = shared.code(EntryId([1; 16]), 59_000).unwrap();
        let debug = format!("{list:?} {revealed:?} {code:?} {shared:?} {edits:?}");
        assert!(debug.contains("EntrySummary") && debug.contains("AddWebsite"));
        let typed = [
            "the-name",
            "the-account",
            "Mail",
            "star",
            "crimson",
            "example",
        ];
        for secret in secrets.iter().chain(&one_time).chain(&typed) {
            assert!(!debug.contains(secret), "{secret}");
        }
    }

    #[test]
    fn reveal_shows_versions_newest_first() {
        let shared = full(1);
        for field in [
            HistoryField::Notes,
            HistoryField::Password,
            HistoryField::Token,
        ] {
            let shown = shared.reveal(E, field).unwrap();
            assert!(shown.iter().all(|version| version.otp.is_none()));
            assert_eq!(
                versions(&shared, field),
                [
                    (at(A, 4), "two".into(), true, false),
                    (at(A, 3), "one".into(), false, false),
                ]
            );
        }
        let code = |stamp, current| RevealedVersion {
            stamp,
            // Base32 of `12345678901234567890`.
            value: string("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"),
            otp: Some((Algorithm::Sha1, 6, 30)),
            site_passkey: None,
            recovery_codes: None,
            current,
            conflicting: false,
            unreadable: false,
            locked: false,
        };
        assert_eq!(
            shared.reveal(E, HistoryField::Otp),
            Ok(vec![code(at(A, 6), true), code(at(A, 5), false)])
        );
        // Also in the trash.
        assert_eq!(
            trashed(full(1)).reveal(E, HistoryField::Otp),
            shared.reveal(E, HistoryField::Otp)
        );
        assert_eq!(
            shared.reveal(OTHER, HistoryField::Otp),
            Err(Error::NotFound)
        );
        // Also in types that this version cannot edit.
        assert_eq!(
            versions(&full(UNKNOWN), HistoryField::Password),
            versions(&shared, HistoryField::Password)
        );
    }

    /// Two devices typed the same: both versions count, but nothing conflicts.
    #[test]
    fn equal_values_do_not_conflict() {
        let start = vault(entry(2, &[], vec![]));
        let (mut on_a, mut on_b) = (start.clone(), start);
        on_a.edit(E, &mut from(A, 8), vec![password("red")])
            .unwrap();
        on_b.edit(E, &mut from(B, 9), vec![password("red")])
            .unwrap();
        let both = on_a.merge(&on_b);
        assert_eq!(both.list()[0].conflicts, []);
        assert_eq!(
            versions(&both, HistoryField::Password),
            [
                (at(B, 9), "red".into(), true, false),
                (at(A, 8), "red".into(), false, false),
            ]
        );
    }

    #[test]
    fn histories_without_versions_show_nothing() {
        let empty = Field::History(History {
            cleared: seen(&[at(A, 4)]),
            ..History::default()
        });
        let fields = HISTORIES.map(|(_, number)| (number, empty.clone()));
        let shared = vault(entry(1, &[at(A, 4)], fields.to_vec()));
        assert_eq!(shared.list()[0].conflicts, []);
        for shared in [shared.clone(), vault(entry(1, &[], vec![]))] {
            for (field, _) in HISTORIES {
                assert_eq!(shared.reveal(E, field), Ok(vec![]));
            }
        }
        // Writing again sees what was cleared.
        let mut shared = shared;
        shared
            .edit(E, &mut from(A, 5), vec![Edit::Notes(string("new"))])
            .unwrap();
        let Field::History(history) = &shared.entries[&E].fields[&5] else {
            panic!("another kind");
        };
        assert_eq!(history.versions[&at(A, 5)].seen, seen(&[at(A, 4)]));
        assert_eq!(history.cleared, seen(&[at(A, 4)]));
    }
}
