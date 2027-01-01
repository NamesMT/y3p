//! Comparing the vault with another copy of it, and bringing values back from there
//! (section 12 of merging).

use crate::lock::VaultHash;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use zeroize::Zeroizing;

use super::open::{Opened, open_one};
use super::rounds::vault_length;
use super::{Credential, VAULT_NAME, Vault, name_in};
use crate::body::{READER_VERSION, has_unknown_outside_entries};
use crate::cbor::{Value, compare};
use crate::edit::{
    ACCOUNT, ICON, ICON_HUE, NAME, SITE_RECOVERY_CODES, TOKEN_EXPIRY, USED_RECOVERY_CODES,
    WEBSITES, Write, fits, is_known, is_secret,
};
use crate::field::REPLACED_VERSIONS;
use crate::{
    Entry, EntryId, EntrySummary, Error, Field, History, HistoryField, ItemKey, RevealedVersion,
    Seen, Shared, Stamp, Version, read_header,
};

/// How many versions of a history come with an entry that is not here.
const MOST_VERSIONS: usize = 11;

/// Another copy of the same vault, opened to look at: a backup, an earlier copy on this
/// device, or the old vault of a removed device. Or the vault that this one was made from, with
/// other keys ([`Vault::as_copy`]), or any backup ([`OtherCopy::open`]). Dropping it wipes it.
#[derive(Debug)]
pub struct OtherCopy {
    pub(super) vault: VaultHash,
    pub(super) shared: Shared,
    latest_date: u64,
    pub(super) needs_newer_version: bool,
}

/// An entry of the copy that is not the same here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub id: EntryId,
    /// As the copy has it.
    pub there: EntrySummary,
    pub here: Here,
    /// Only for an entry that is here, live or in the trash. Empty if it is only in the trash
    /// here, or if only something differs that this version does not understand. If it is in the
    /// trash of the copy, only the secrets with a value that is in no version here: none if that is
    /// a secret that this version does not know.
    pub fields: Vec<DifferentField>,
    /// `false` for an unknown type or unknown fields, or if it is here with another passkey: it can
    /// only be shown.
    pub can_take: bool,
}

/// What this vault has of an entry in the copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Here {
    Live,
    InTrash,
    Erased,
    /// This vault never had it.
    Missing,
}

/// A field whose value in the other copy differs from the one in this vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DifferentField {
    pub field: FieldName,
    /// The value of the copy is an earlier version here.
    pub in_history: Option<Stamp>,
    /// Which version of the copy this is about: its current one, or another one that nothing
    /// replaced there and whose value is in no version here. `None` for a field without
    /// history.
    pub version: Option<Stamp>,
}

/// A field of an entry, or one of its websites.
#[derive(Clone, PartialEq, Eq)]
pub enum FieldName {
    Name,
    Account,
    Icon,
    IconHue,
    TokenExpiry,
    /// By its address.
    Website(Zeroizing<String>),
    Secret(HistoryField),
    /// Recovery codes that are marked as used in the copy and not here.
    UsedRecoveryCodes,
}

/// Leaves out the address.
impl fmt::Debug for FieldName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name => f.write_str("Name"),
            Self::Account => f.write_str("Account"),
            Self::Icon => f.write_str("Icon"),
            Self::IconHue => f.write_str("IconHue"),
            Self::TokenExpiry => f.write_str("TokenExpiry"),
            Self::Website(_) => f.write_str("Website"),
            Self::UsedRecoveryCodes => f.write_str("UsedRecoveryCodes"),
            Self::Secret(field) => f.debug_tuple("Secret").field(field).finish(),
        }
    }
}

/// What the user wants back from one [`Difference`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub id: EntryId,
    /// `None`: the whole entry. The stamp is [`DifferentField::version`].
    pub fields: Option<Vec<(FieldName, Option<Stamp>)>>,
}

impl OtherCopy {
    /// Opens a backup to look at, without an open vault and without making a new device. So this
    /// also works for one that [`Vault::restore_backup`] cannot restore, because no file has room
    /// for the record of the new device.
    ///
    /// The errors are those of opening one file (section 6 of the format). Its values are for
    /// [`OtherCopy::copy_to`], or for [`Vault::bring_back`] if its vault is open.
    pub fn open(file: &[u8], credential: Credential<'_>) -> Result<Self, Error> {
        open_one(file, None, credential).map(Self::from_opened)
    }

    /// The lock key of a file of any vault, for its locked entries. Always `WrongCredential` for a
    /// vault key: only the master password or the kit gives it. The other errors are those of
    /// [`OtherCopy::open`].
    pub fn open_lock(file: &[u8], credential: Credential<'_>) -> Result<crate::Lock, Error> {
        if matches!(credential, Credential::Key(_)) {
            return Err(Error::WrongCredential);
        }
        let opened = open_one(file, None, credential)?;
        Ok(crate::Lock {
            vault: VaultHash::of(opened.header.vault, &opened.key),
            key: opened.lock.ok_or(Error::WrongCredential)?,
        })
    }

    fn from_opened(opened: Opened) -> Self {
        Self {
            vault: VaultHash::of(opened.header.vault, &opened.key),
            shared: opened.shared,
            latest_date: opened.notes.latest_date,
            needs_newer_version: opened.header.min_reader > READER_VERSION,
        }
    }

    /// The name of its vault. Empty if there is none.
    pub fn name(&self) -> Zeroizing<String> {
        name_in(&self.shared.settings, VAULT_NAME)
    }

    /// All its entries, as [`Shared::list`].
    pub fn list(&self) -> Vec<EntrySummary> {
        self.shared.list()
    }

    /// The latest date that the device of this copy knew when it was sealed, in milliseconds
    /// since 1970. `None` if its clock never looked right.
    pub fn date_ms(&self) -> Option<u64> {
        Some(self.latest_date).filter(|date| *date > 0)
    }

    /// Whether only a later version understands all of it. Then nothing can be taken, and
    /// something can be in it that [`Vault::compare`] does not see.
    pub fn needs_newer_version(&self) -> bool {
        self.needs_newer_version
    }

    /// Whether it holds something outside of its entries that this version does not know, as
    /// [`Vault::has_unknown_outside_entries`]. [`Vault::compare`] lists none of it.
    pub fn has_unknown_outside_entries(&self) -> bool {
        self.needs_newer_version || has_unknown_outside_entries(&self.shared)
    }

    /// The versions of a secret field in the copy, as [`Shared::reveal`].
    pub fn reveal(&self, id: EntryId, field: HistoryField) -> Result<Vec<RevealedVersion>, Error> {
        self.shared.reveal(id, field)
    }
}

impl Vault {
    /// Opens another copy of this vault to look at. The key of this vault opens every file of
    /// it, also one from before a new password or kit. Changes nothing.
    ///
    /// `WrongPlace` for another vault, `Damaged` if the key does not open it, and otherwise the
    /// errors of opening one file (section 6 of the format).
    pub fn open_copy(&self, file: &[u8]) -> Result<OtherCopy, Error> {
        // Every device can have made it.
        let device = read_header(file)?.device;
        let opened = open_one(file, Some((self.id, device)), Credential::Key(&self.key))?;
        Ok(OtherCopy::from_opened(opened))
    }

    /// This open vault as something that another one can be compared with. For the old vault of a
    /// device, when somebody started fresh keys on another one and everything was copied into a new
    /// vault with the same ids ([`Vault::copy_to`]).
    pub fn as_copy(&self) -> OtherCopy {
        OtherCopy {
            vault: self.hash(),
            shared: self.shared.clone(),
            latest_date: self.notes.latest_date,
            needs_newer_version: self.read_only,
        }
    }

    /// Puts these entries in place of what is there. `TooLarge` if the file of the vault would
    /// then have more than `max_bytes`.
    pub(super) fn replace_entries(
        &mut self,
        entries: BTreeMap<EntryId, Entry>,
        max_bytes: usize,
    ) -> Result<(), Error> {
        let entries = entries.into_iter();
        let before: Vec<_> = entries
            .map(|(id, entry)| (id, self.shared.entries.insert(id, entry)))
            .collect();
        let result = match vault_length(&self.shared, &self.slots, &self.notes) {
            Ok(length) if length > max_bytes => Err(Error::TooLarge),
            length => length.map(|_| ()),
        };
        if result.is_err() {
            for (id, entry) in before {
                match entry {
                    Some(entry) => self.shared.entries.insert(id, entry),
                    None => self.shared.entries.remove(&id),
                };
            }
        }
        result
    }
}

/// The open vault and a copy of it, both with every sealed value open that could be opened.
pub(super) struct Sides<'a> {
    pub ours: &'a Shared,
    pub theirs: &'a Shared,
    /// As it is, for what a list says about an entry.
    pub copy: &'a OtherCopy,
}

/// One pick, after all checks.
pub(super) struct Plan<'a> {
    pub id: EntryId,
    pub here: Here,
    /// The entry of the copy.
    pub there: &'a Entry,
    /// In this order.
    pub writes: Vec<Write>,
}

impl<'a> Sides<'a> {
    pub(super) fn differences(&self) -> Vec<Difference> {
        let entries = self.theirs.entries.keys();
        entries.filter_map(|id| self.difference(*id)).collect()
    }

    fn difference(&self, id: EntryId) -> Option<Difference> {
        let there = self.theirs.entries.get(&id)?;
        let here = self.ours.entries.get(&id);
        let mut can_take = !self.copy.needs_newer_version
            && there.is_understood()
            // Opened before, so this is one that does not open.
            && !there.has_sealed()
            && here.is_none_or(|here| {
                here.kind == there.kind && !here.has_unknown_fields() && !here.has_sealed()
            });

        let mut fields = vec![];
        let here = match here {
            Some(here) => {
                fields = different_fields(there, here);
                // The passkey of an entry never changes, so nothing takes its place.
                let passkey = FieldName::Secret(HistoryField::SitePasskey);
                can_take &= fields.iter().all(|field| field.field != passkey);
                let differs = if there.in_trash() {
                    keep_lost_secrets(&mut fields);
                    loses_unknown_secret(there, here)
                } else {
                    here.in_trash() || differs_in_unknown(there, here)
                };
                if fields.is_empty() && !differs {
                    return None;
                }
                if here.in_trash() {
                    Here::InTrash
                } else {
                    Here::Live
                }
            }
            None if self.ours.erased.contains_key(&id) => Here::Erased,
            None => Here::Missing,
        };
        Some(Difference {
            id,
            there: self.copy.shared.entries.get(&id)?.summary(id),
            here,
            fields,
            can_take,
        })
    }

    /// Checks 2 to 6 of bringing back (section 12 of merging), and what is written.
    pub(super) fn plans(&self, picks: &[Pick]) -> Result<Vec<Plan<'a>>, Error> {
        let found = picks.iter().map(|pick| {
            let found = self.difference(pick.id);
            let found = found.zip(self.theirs.entries.get(&pick.id));
            found.ok_or(Error::NotFound)
        });
        let found: Vec<_> = found.collect::<Result<_, _>>()?;
        if found.iter().any(|(difference, _)| !difference.can_take) {
            return Err(Error::NotAllowedForType);
        }
        let plans = picks.iter().zip(&found).map(|(pick, (difference, there))| {
            let here = self.ours.entries.get(&pick.id);
            Ok(Plan {
                id: pick.id,
                here: difference.here,
                there,
                writes: writes_of(pick, difference, there, here)?,
            })
        });
        let plans: Vec<_> = plans.collect::<Result<_, _>>()?;
        let mut ids = BTreeSet::new();
        let is_new = picks.iter().all(|pick| ids.insert(pick.id));
        let is_wrong = |(pick, plan): (&Pick, &Plan<'_>)| {
            // Without a field, an entry only leaves the trash.
            let can_be_empty = plan.here == Here::InTrash;
            pick.fields.as_ref().is_some_and(|fields| {
                places(fields).len() < fields.len() || fields.is_empty() && !can_be_empty
            })
        };
        if picks.is_empty() || !is_new || picks.iter().zip(&plans).any(is_wrong) {
            return Err(Error::InvalidValue);
        }
        if plans.iter().any(Plan::clears_current) {
            return Err(Error::TooLarge);
        }
        Ok(plans)
    }
}

pub(super) fn empty_entry(kind: u64) -> Entry {
    Entry {
        kind,
        included: Seen::default(),
        fields: BTreeMap::new(),
        trash: None,
    }
}

/// Missing, `null` and empty text are the same.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Text(text) => text.is_empty(),
        _ => false,
    }
}

fn filled(value: Option<&Value>) -> Option<&Value> {
    value.filter(|value| !is_empty(value))
}

fn is_same(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (filled(a), filled(b)) {
        (Some(a), Some(b)) => compare(a, b).is_eq(),
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// Whether a value in the history `field` means that there is none. In a secret, `null` can mean
/// something to a later version.
fn is_no_value(field: u64, value: &Value) -> bool {
    is_empty(value) && !(is_secret(field) && *value == Value::Null)
}

fn current(field: u64, history: Option<&History>) -> Option<(&Stamp, &Version)> {
    let current = history.and_then(History::current);
    current.filter(|(_, version)| !is_no_value(field, &version.value))
}

/// Versions in the order of their values, of equal ones only the newest. A forged copy can have
/// so many that looking through all of them for each one takes minutes.
fn by_value<'a>(
    versions: impl IntoIterator<Item = (&'a Stamp, &'a Version)>,
) -> Vec<(&'a Value, Stamp)> {
    let versions = versions.into_iter();
    let mut sorted: Vec<_> = versions
        .map(|(stamp, version)| (&version.value, *stamp))
        .collect();
    sorted.sort_by(|a, b| compare(a.0, b.0).then(b.1.cmp(&a.1)));
    sorted.dedup_by(|a, b| compare(a.0, b.0).is_eq());
    sorted
}

fn find(sorted: &[(&Value, Stamp)], value: &Value) -> Option<Stamp> {
    let at = sorted.binary_search_by(|(held, _)| compare(held, value));
    let (_, stamp) = sorted.get(at.ok()?)?;
    Some(*stamp)
}

/// The versions of `there` whose values are missing here, oldest first: the current one if it is
/// not the current one here, and those that nothing replaced and that are in no version here.
/// Each with the newest version here that has its value.
fn different_versions(
    field: u64,
    there: &History,
    here: Option<&History>,
) -> Vec<(Stamp, Option<Stamp>)> {
    let held = by_value(here.into_iter().flat_map(|here| &here.versions));
    let now = current(field, Some(there));
    let is_now = |value| now.is_some_and(|(_, now)| compare(&now.value, value).is_eq());
    let open = there.unreplaced();
    // Of equal values, the newest one counts.
    let newest = by_value(open.iter().copied());
    let mut found = vec![];
    for (stamp, Version { value: other, .. }) in open {
        let is_newest = find(&newest, other) == Some(*stamp);
        let is_known = is_no_value(field, other) || is_now(other);
        if is_newest && !is_known && find(&held, other).is_none() {
            found.push((*stamp, None));
        }
    }
    let is_here = current(field, here).is_some_and(|(_, here)| is_now(&here.value));
    let now = now.filter(|_| !is_here);
    found.extend(now.map(|(stamp, version)| (*stamp, find(&held, &version.value))));
    found
}

/// In the order of the numbers of the fields.
fn different_fields(there: &Entry, here: &Entry) -> Vec<DifferentField> {
    let mut fields = vec![];
    let mut add = |field, in_history, version| {
        fields.push(DifferentField {
            field,
            in_history,
            version,
        });
    };
    // What only this vault has can be a field that the type of the copy does not have.
    let has = |field| there.fields.contains_key(&field) || fits(there.kind, field);
    let differs = |field| has(field) && !is_same(there.single(field), here.single(field));

    // A name cannot be written back as empty.
    if differs(NAME) && filled(there.single(NAME)).is_some() {
        add(FieldName::Name, None, None);
    }
    for (name, field) in [
        (FieldName::Account, ACCOUNT),
        (FieldName::Icon, ICON),
        (FieldName::IconHue, ICON_HUE),
    ] {
        if differs(field) {
            add(name, None, None);
        }
    }
    let versions = |field: HistoryField| {
        let history = there.history(field);
        history.map(|history| different_versions(field.number(), history, here.history(field)))
    };
    for field in HistoryField::ALL {
        if field.number() < TOKEN_EXPIRY {
            for (stamp, in_history) in versions(field).into_iter().flatten() {
                add(FieldName::Secret(field), in_history, Some(stamp));
            }
        }
    }
    if differs(TOKEN_EXPIRY) {
        add(FieldName::TokenExpiry, None, None);
    }
    if has(WEBSITES) {
        let websites = there.websites().chain(here.websites());
        let mut addresses = BTreeSet::new();
        addresses.extend(websites.map(|(address, _)| address));
        for address in addresses {
            let [ours, theirs] = [here, there].map(|entry| website(entry, address));
            if let Some(name) = address.0.clone().into_text()
                && !is_same(ours, theirs)
            {
                add(FieldName::Website(name), None, None);
            }
        }
    }
    // They have higher numbers than the websites.
    for field in [HistoryField::SitePasskey, HistoryField::SiteRecoveryCodes] {
        for (stamp, in_history) in versions(field).into_iter().flatten() {
            add(FieldName::Secret(field), in_history, Some(stamp));
        }
    }
    if missing_marks(there, here).next().is_some() {
        add(FieldName::UsedRecoveryCodes, None, None);
    }
    fields
}

/// The recovery codes that were used there, and that nobody has marked here.
fn missing_marks<'a>(there: &'a Entry, here: &'a Entry) -> impl Iterator<Item = &'a ItemKey> {
    there.used_codes().filter(|id| !here.is_used(id))
}

/// Leaves only the secrets with a value that is in no version here.
fn keep_lost_secrets(fields: &mut Vec<DifferentField>) {
    let lost = fields.iter().filter(|field| field.in_history.is_none());
    let mut lost: Vec<_> = lost.map(|field| field.field.clone()).collect();
    lost.retain(|field| matches!(field, FieldName::Secret(_)));
    // The versions of one field follow each other.
    lost.dedup();
    fields.retain(|field| lost.contains(&field.field));
}

/// `Null` if it was removed.
fn website<'a>(entry: &'a Entry, address: &ItemKey) -> Option<&'a Value> {
    match entry.fields.get(&WEBSITES) {
        Some(Field::Items(items)) => items.get(address).map(|(_, value)| value),
        _ => None,
    }
}

/// Whether the copy has something that only a later version understands, and that is not here.
fn differs_in_unknown(there: &Entry, here: &Entry) -> bool {
    let unknown = there.fields.iter().filter(|(field, _)| !is_known(**field));
    there.kind != here.kind || { unknown }
        .any(|(number, field)| !is_held(*number, field, here.fields.get(number)))
}

/// Whether a secret that this version does not know has a value in the copy that is in no version
/// here.
fn loses_unknown_secret(there: &Entry, here: &Entry) -> bool {
    let mut unknown = there.secrets().filter(|(number, _)| !is_known(*number));
    unknown.any(|(number, history)| {
        let found = different_versions(number, history, here.history_at(number));
        found.iter().any(|(_, in_history)| in_history.is_none())
    })
}

/// Whether this vault has every value of an unknown field in the copy.
fn is_held(number: u64, there: &Field, here: Option<&Field>) -> bool {
    match (there, here) {
        (Field::Single(_, value), Some(Field::Single(_, here))) => is_same(Some(value), Some(here)),
        (Field::Single(_, value), None) => is_empty(value),
        (Field::History(there), Some(Field::History(here))) => {
            different_versions(number, there, Some(here)).is_empty()
        }
        (Field::History(there), None) => different_versions(number, there, None).is_empty(),
        (Field::Mark(there), Some(Field::Mark(here))) => compare(there, here).is_eq(),
        (Field::Items(there), Some(Field::Items(here))) => there
            .iter()
            .all(|(key, (_, value))| is_same(Some(value), here.get(key).map(|(_, value)| value))),
        (Field::Items(there), None) => there.values().all(|(_, value)| is_empty(value)),
        _ => false,
    }
}

/// A field, its website and its version, to find one among many.
type Place<'a> = (u64, &'a str, Option<Stamp>);

fn place(name: &FieldName, version: Option<Stamp>) -> Place<'_> {
    let (field, address) = match name {
        FieldName::Name => (NAME, ""),
        FieldName::Account => (ACCOUNT, ""),
        FieldName::Icon => (ICON, ""),
        FieldName::IconHue => (ICON_HUE, ""),
        FieldName::TokenExpiry => (TOKEN_EXPIRY, ""),
        FieldName::Website(address) => (WEBSITES, address.as_str()),
        FieldName::Secret(field) => (field.number(), ""),
        FieldName::UsedRecoveryCodes => (USED_RECOVERY_CODES, ""),
    };
    (field, address, version)
}

fn places(fields: &[(FieldName, Option<Stamp>)]) -> BTreeSet<Place<'_>> {
    let fields = fields.iter();
    fields
        .map(|(name, version)| place(name, *version))
        .collect()
}

/// What one pick writes, in this order. `here` is the entry of this vault, if there is one.
fn writes_of(
    pick: &Pick,
    difference: &Difference,
    there: &Entry,
    here: Option<&Entry>,
) -> Result<Vec<Write>, Error> {
    let Some(fields) = &pick.fields else {
        return Ok(match here {
            Some(here) => whole_difference(difference, there, here),
            None => whole_entry(there),
        });
    };
    let mut picked = places(fields);
    let mut writes = vec![];
    // In the order of the comparison.
    for field in &difference.fields {
        if picked.remove(&place(&field.field, field.version)) {
            writes.extend(copied(there, here, field));
        }
    }
    add_marks(&mut writes, there, here);
    if picked.is_empty() {
        Ok(writes)
    } else {
        Err(Error::NotFound)
    }
}

impl Plan<'_> {
    /// Whether one history here would get so many versions that the one that is current now is
    /// cleared.
    fn clears_current(&self) -> bool {
        // The writes of one field follow each other.
        let mut fields = self.writes.chunk_by(|a, b| a.field == b.field);
        matches!(self.here, Here::Live | Here::InTrash)
            && fields.any(|field| {
                let is_history = field.first().is_some_and(|write| is_secret(write.field));
                is_history && field.len() > REPLACED_VERSIONS
            })
    }
}

/// A list of recovery codes never comes back without what is known about them, also if that is no
/// difference of its own, as for an entry in the trash of the copy.
fn add_marks(writes: &mut Vec<Write>, there: &Entry, here: Option<&Entry>) {
    let has = |field| writes.iter().any(|write| write.field == field);
    if has(SITE_RECOVERY_CODES) && !has(USED_RECOVERY_CODES) {
        writes.extend(marks(there, here));
    }
}

/// The marks of used recovery codes that are only there.
fn marks(there: &Entry, here: Option<&Entry>) -> Vec<Write> {
    let empty = empty_entry(there.kind);
    let missing = missing_marks(there, here.unwrap_or(&empty));
    let mark = |id: &ItemKey| Write {
        address: Some(id.clone()),
        ..Write::new(USED_RECOVERY_CODES, Value::Uint(1))
    };
    missing.map(mark).collect()
}

/// What takes over the value of the copy that this difference is about.
fn copied(there: &Entry, here: Option<&Entry>, difference: &DifferentField) -> Vec<Write> {
    let single = |field| (field, None, there.single(field));
    let (field, address, value) = match &difference.field {
        FieldName::Name => single(NAME),
        FieldName::Account => single(ACCOUNT),
        FieldName::Icon => single(ICON),
        FieldName::IconHue => single(ICON_HUE),
        FieldName::TokenExpiry => single(TOKEN_EXPIRY),
        FieldName::Website(address) => {
            let address = ItemKey(Value::Text(address.to_string()));
            let value = website(there, &address);
            (WEBSITES, Some(address), value)
        }
        FieldName::UsedRecoveryCodes => return marks(there, here),
        FieldName::Secret(field) => {
            let versions = there.history(*field).map(|history| &history.versions);
            let version = versions.zip(difference.version);
            let version = version.and_then(|(versions, stamp)| versions.get(&stamp));
            (field.number(), None, version.map(|version| &version.value))
        }
    };
    vec![Write {
        field,
        address,
        // Nothing there: the field is emptied, or the website removed.
        value: value.cloned().unwrap_or_default(),
        copied: difference.version,
    }]
}

/// Everything in an entry that is here too. Afterwards each secret has the value that the copy
/// has now, or the one from here if that is empty there. If both are, it stays empty.
fn whole_difference(difference: &Difference, there: &Entry, here: &Entry) -> Vec<Write> {
    let mut writes = vec![];
    // The versions of one history follow each other, and their last one is current.
    for same in difference.fields.chunk_by(|a, b| a.field == b.field) {
        writes.extend(
            same.iter()
                .flat_map(|field| copied(there, Some(here), field)),
        );
        let last = same.last().map(|last| (&last.field, last.version));
        let Some((FieldName::Secret(field), last)) = last else {
            continue;
        };
        let theirs = there.history(*field);
        let number = field.number();
        let ours = current(number, here.history(*field));
        let ours = ours.filter(|_| current(number, theirs).is_none());
        // A stamp from here says nothing about one of the copy: both can use the same one for
        // different values.
        let (version, copied) = match (ours, theirs.and_then(History::current)) {
            (Some((_, ours)), _) => (ours, None),
            (None, Some((stamp, theirs))) if Some(*stamp) != last => (theirs, Some(*stamp)),
            _ => continue,
        };
        writes.push(Write {
            field: number,
            address: None,
            value: version.value.clone(),
            copied,
        });
    }
    add_marks(&mut writes, there, Some(here));
    writes
}

/// Everything in an entry that is not here, also what is empty or removed there.
pub(super) fn whole_entry(there: &Entry) -> Vec<Write> {
    let mut writes = vec![];
    for (field, content) in &there.fields {
        let mut add = |address: Option<&ItemKey>, value: &Value, copied: Option<&Stamp>| {
            writes.push(Write {
                field: *field,
                address: address.cloned(),
                value: value.clone(),
                copied: copied.copied(),
            });
        };
        match content {
            Field::Single(_, value) => add(None, value, None),
            Field::History(history) => {
                let versions = versions_to_keep(history).into_iter();
                versions.for_each(|(stamp, version)| add(None, &version.value, Some(stamp)));
            }
            Field::Items(items) => {
                let items = items.iter();
                items.for_each(|(address, (_, value))| add(Some(address), value, None));
            }
            // No known field of an entry is a mark.
            Field::Mark(_) => {}
        }
    }
    writes
}

/// At most 11: those that nothing replaced, and then the newest ones. More would be cleared
/// while they are written.
fn versions_to_keep(history: &History) -> BTreeMap<&Stamp, &Version> {
    let shown = history.unreplaced();
    let first = history.current().into_iter().chain(shown.into_iter().rev());
    let mut versions = BTreeMap::new();
    for (stamp, version) in first.chain(history.versions.iter().rev()) {
        if versions.len() < MOST_VERSIONS {
            versions.insert(stamp, version);
        }
    }
    versions
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Difference, DifferentField, FieldName, Here, OtherCopy, Pick};
    use crate::Locks;
    use crate::cbor::Value;
    use crate::crypto::{HashSetting, VaultKey};
    use crate::limits::{MAX_NAME_BYTES, MAX_TICK};
    use crate::testing::{A, B, C, N, at, seen};
    use crate::totp::{Algorithm, OtpSettings};
    use crate::vault::testing::{
        Machine, NOW, Other, T, World, conflict, entry, entry_of, example, history, key, name,
        open, password, passwords, place, snapshot, text, trashed, versions, with_password,
    };
    use crate::{
        Approval, ClockReport, Credential, DeviceId, Edit, Entry, EntryId, EntryType, Error, Field,
        History, HistoryField, ItemKey, KitKind, NewVault, Record, Report, Shared, Stamp, Vault,
        VaultId,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const PASSWORD: HistoryField = HistoryField::Password;
    const E: EntryId = EntryId([0xe1; 16]);

    // Helpers.

    fn string(text: &str) -> zeroize::Zeroizing<String> {
        text.to_owned().into()
    }

    fn otp(secret: &[u8], digits: u8) -> Edit {
        Edit::Otp(OtpSettings {
            secret: secret.to_vec().into(),
            algorithm: Algorithm::Sha1,
            digits,
            period: 30,
        })
    }

    fn site(address: &str, subdomains: bool) -> Edit {
        Edit::AddWebsite {
            address: string(address),
            subdomains,
        }
    }

    /// The vault as it is now, as another copy: through a file, as a client has it.
    fn copy(vault: &mut Vault) -> OtherCopy {
        let file = vault.save(&mut Machine::at(NOW)).unwrap().file;
        vault.open_copy(&file).unwrap()
    }

    /// The example with this entry alone, and the same entry in another copy of it.
    fn versus(here: Entry, there: Entry) -> (Vault, OtherCopy) {
        let mut vault = example();
        vault.shared.entries = [(E, here)].into();
        (vault, with(&[(E, there)]))
    }

    /// A copy with only these entries, through a file of the device B.
    fn with(entries: &[(EntryId, Entry)]) -> OtherCopy {
        let mut other = Other::new(B, 1);
        other.shared.entries = entries.iter().cloned().collect();
        example().open_copy(&other.file()).unwrap()
    }

    fn single(stamp: Stamp, value: &str) -> Field {
        Field::Single(stamp, text(value))
    }

    fn all(id: EntryId) -> Pick {
        Pick { id, fields: None }
    }

    fn some(id: EntryId, fields: &[&DifferentField]) -> Pick {
        let fields = fields
            .iter()
            .map(|field| (field.field.clone(), field.version));
        Pick {
            id,
            fields: Some(fields.collect()),
        }
    }

    fn field(field: FieldName) -> DifferentField {
        DifferentField {
            field,
            in_history: None,
            version: None,
        }
    }

    fn secret(field: HistoryField, version: Stamp, in_history: Option<Stamp>) -> DifferentField {
        DifferentField {
            field: FieldName::Secret(field),
            in_history,
            version: Some(version),
        }
    }

    /// The only difference.
    fn one(vault: &Vault, copy: &OtherCopy) -> Difference {
        let mut found = vault.compare(copy, Locks::default()).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        found.remove(0)
    }

    fn bring_all(vault: &mut Vault, copy: &OtherCopy) {
        let found = vault.compare(copy, Locks::default()).unwrap().into_iter();
        let picks: Vec<_> = found
            .filter(|found| found.can_take)
            .map(|found| all(found.id))
            .collect();
        vault
            .bring_back(&mut Machine::at(NOW), copy, &picks, Locks::default())
            .unwrap()
    }

    fn refused(vault: &mut Vault, copy: &OtherCopy, picks: &[Pick]) -> Error {
        let before = snapshot(vault);
        let error = vault.bring_back(&mut Machine::at(NOW), copy, picks, Locks::default());
        assert_eq!(snapshot(vault), before, "{error:?}");
        error.unwrap_err()
    }

    /// Whatever bringing back leaves must open again.
    fn assert_saves(vault: &mut Vault) {
        let env = &mut Machine::at(NOW);
        let saved = vault.save(env).unwrap();
        let place = (vault.id, vault.device);
        let key = VaultKey::from_bytes(vault.key.as_bytes()).unwrap();
        let credential = crate::Credential::Key(&key);
        let opened = Vault::unlock(env, &saved, place, credential, Default::default());
        assert_eq!(opened.unwrap().shared, vault.shared);
    }

    // Opening.

    #[test]
    fn a_file_gives_its_lock_only_for_a_password_or_kit() {
        let file = crate::vault::testing::example_saved().file;
        let key = key();
        let by_key = OtherCopy::open_lock(&file, crate::Credential::Key(&key));
        assert_eq!(by_key.err(), Some(crate::Error::WrongCredential));
        let secret = crate::vault::testing::secret();
        let credential = crate::Credential::Password {
            password: crate::vault::testing::PASSWORD,
            secret: &secret,
        };
        let lock = OtherCopy::open_lock(&file, credential).unwrap();
        assert_eq!(
            lock.key.as_bytes(),
            crate::test_tools::example_lock().as_bytes()
        );
    }

    #[test]
    fn backup_from_before_a_new_password_and_kit_opens() {
        let (mut world, mut vault, id, saved) = with_password();
        let env = &mut world.env;
        vault
            .change_password(
                env,
                Approval::for_tests(&vault),
                "brisk-magpie",
                HashSetting::LowMemory,
            )
            .unwrap();
        vault
            .new_kit(env, Approval::for_tests(&vault), KitKind::Normal)
            .unwrap();
        vault.edit(env, id, vec![password("new")]).unwrap();
        let before = snapshot(&vault);
        let copy = vault.open_copy(&saved.file).unwrap();
        assert_eq!(snapshot(&vault), before);
        assert_eq!(copy.date_ms(), Some(NOW));
        assert!(!copy.needs_newer_version());
        let found = one(&vault, &copy);
        assert_eq!((found.id, found.here), (id, Here::Live));
        let shown = copy.reveal(id, PASSWORD).unwrap();
        assert_eq!(*shown[0].value, "start");
    }

    #[test]
    fn only_a_whole_file_of_this_vault_opens_as_a_copy() {
        let vault = example();
        let open = |file: &[u8]| vault.open_copy(file).err();
        let other = Other::new(C, 7);
        assert_eq!(open(&other.file()), None);
        let another = VaultId([9; 16]);
        assert_eq!(
            open(&other.file_for(1, another, &key())),
            Some(Error::WrongPlace)
        );
        let wrong = VaultKey::from_bytes(&[7; 32]).unwrap();
        assert_eq!(
            open(&other.file_for(1, place().0, &wrong)),
            Some(Error::Damaged)
        );
        let mut damaged = other.file();
        *damaged.last_mut().unwrap() ^= 1;
        assert_eq!(open(&damaged), Some(Error::Damaged));
        assert_eq!(open(b"nothing"), Some(Error::UnknownFormat));
        assert_eq!(open(&[]), Some(Error::Damaged));
    }

    // Comparing.

    #[test]
    fn copies_with_the_same_values_do_not_differ() {
        let (mut vault, copy) = versus(
            entry_of(
                2,
                &[
                    (1, single(at(A, 5), "Mail")),
                    (2, single(at(A, 6), "")),
                    (7, history(&[(at(A, 7), "one"), (at(A, 8), "two")])),
                ],
            ),
            // Other stamps, an older value less, and nothing in the place of nothing.
            entry_of(
                2,
                &[
                    (1, single(at(B, 90), "Mail")),
                    (3, Field::Single(at(B, 91), Value::Null)),
                    (5, history(&[(at(B, 92), "")])),
                    (7, history(&[(at(B, 93), "two")])),
                    (
                        10,
                        Field::Items([(ItemKey(text("a")), (at(B, 94), Value::Null))].into()),
                    ),
                ],
            ),
        );
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        // What only this vault has is not listed.
        vault
            .shared
            .entries
            .insert(EntryId([1; 16]), entry_of(2, &[]));
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        assert_eq!(refused(&mut vault, &copy, &[all(E)]), Error::NotFound);
    }

    #[test]
    fn every_field_is_compared() {
        let (mut vault, copy) = versus(
            entry_of(
                3,
                &[
                    (1, single(at(A, 5), "Mail")),
                    (9, Field::Single(at(A, 6), Value::Uint(9))),
                ],
            ),
            entry_of(
                3,
                &[
                    (1, single(at(B, 1), "Post")),
                    (2, single(at(B, 2), "me")),
                    (3, single(at(B, 3), "star")),
                    (4, Field::Single(at(B, 4), Value::Uint(0))),
                    (5, history(&[(at(B, 5), "a note")])),
                    (8, history(&[(at(B, 6), "abc")])),
                    (9, Field::Single(at(B, 7), Value::Uint(8))),
                ],
            ),
        );
        let found = one(&vault, &copy);
        assert_eq!(*found.there.name, "Post");
        assert!(found.can_take);
        let expected = [
            field(FieldName::Name),
            field(FieldName::Account),
            field(FieldName::Icon),
            field(FieldName::IconHue),
            secret(HistoryField::Notes, at(B, 5), None),
            secret(HistoryField::Token, at(B, 6), None),
            field(FieldName::TokenExpiry),
        ];
        assert_eq!(found.fields, expected);

        bring_all(&mut vault, &copy);
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        let list = vault.list();
        let brought = &list[0];
        assert_eq!((brought.name.as_str(), brought.icon_hue), ("Post", Some(0)));
        assert_eq!(brought.token_expiry, Some(8));
        assert_eq!(
            versions(&vault, E, HistoryField::Token),
            [("abc".into(), false)]
        );
        assert_saves(&mut vault);
    }

    /// A copy of the device can have used the same stamp.
    #[test]
    fn same_stamp_with_another_value_is_a_difference() {
        for (number, name) in [(1, FieldName::Name), (7, FieldName::Secret(PASSWORD))] {
            let field = |value| match number {
                1 => single(at(A, 5), value),
                _ => history(&[(at(A, 5), value)]),
            };
            let there = entry_of(2, &[(number, field("theirs"))]);
            let (mut vault, copy) = versus(entry_of(2, &[(number, field("ours"))]), there);
            let found = one(&vault, &copy);
            assert_eq!(found.fields.len(), 1);
            assert_eq!(found.fields[0].field, name);
            bring_all(&mut vault, &copy);
            assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        }
    }

    #[test]
    fn code_with_other_settings_is_a_difference() {
        let env = &mut Machine::at(NOW + 1000);
        let (mut vault, mut other) = (example(), example());
        let id = entry();
        let same = b"12345678901234567890";
        other.edit(env, id, vec![otp(same, 6)]).unwrap();
        assert_eq!(
            vault.compare(&copy(&mut other), Locks::default()).unwrap(),
            []
        );
        other.edit(env, id, vec![otp(same, 8)]).unwrap();
        let copy = copy(&mut other);
        assert_eq!(one(&vault, &copy).fields.len(), 1);
        bring_all(&mut vault, &copy);
        assert_eq!(vault.code(env, id), other.code(env, id));
    }

    #[test]
    fn value_that_is_an_earlier_version_here_says_so() {
        let (mut world, mut vault, id, saved) = with_password();
        let copy = vault.open_copy(&saved.file).unwrap();
        let old = vault.reveal(id, PASSWORD).unwrap()[0].stamp;
        vault.edit(&world.env, id, vec![password("new")]).unwrap();
        let found = one(&vault, &copy);
        assert_eq!(found.fields, [secret(PASSWORD, old, Some(old))]);

        world.env.now += 1000;
        let pick = some(id, &[&found.fields[0]]);
        assert_eq!(
            vault.bring_back(&mut world.env, &copy, &[pick], Locks::default()),
            Ok(())
        );
        let shown = ["start", "new", "start"].map(|value| (value.to_owned(), false));
        assert_eq!(versions(&vault, id, PASSWORD), shown);
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        assert!(vault.needs_saving());
    }

    /// "No value" cannot be written there, and nothing is lost without it.
    #[test]
    fn empty_name_and_secrets_in_the_copy_are_not_listed() {
        let here = entry_of(
            2,
            &[
                (1, single(at(A, 5), "Mail")),
                (2, single(at(A, 6), "me")),
                (5, history(&[(at(A, 7), "a note")])),
                (7, history(&[(at(A, 8), "one")])),
            ],
        );
        let there = entry_of(
            2,
            &[
                (1, Field::Single(at(B, 5), Value::Null)),
                (5, history(&[(at(B, 6), "older"), (at(B, 7), "")])),
            ],
        );
        let (mut vault, copy) = versus(here, there);
        // An account can be empty, so that is a difference.
        let found = one(&vault, &copy);
        assert_eq!(found.fields, [field(FieldName::Account)]);
        bring_all(&mut vault, &copy);
        assert_eq!(vault.list()[0].account, None);
        assert_eq!(*vault.list()[0].name, "Mail");
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
    }

    #[test]
    fn websites_differ_one_by_one() {
        let env = &mut Machine::at(NOW + 1000);
        let (mut vault, mut other) = (example(), example());
        let (both, ours, theirs) = (
            "https://a.example",
            "https://b.example",
            "https://c.example",
        );
        let id = entry();
        vault
            .edit(env, id, vec![site(both, false), site(ours, true)])
            .unwrap();
        other
            .edit(env, id, vec![site(both, true), site(theirs, false)])
            .unwrap();
        let copy = copy(&mut other);
        let found = one(&vault, &copy);
        let named = [both, ours, theirs].map(|address| field(FieldName::Website(string(address))));
        assert_eq!(found.fields, named);
        assert!(!format!("{found:?}").contains("example"));

        // One alone, and then the others: the one that the copy does not have goes.
        let pick = some(id, &[&found.fields[2]]);
        vault
            .bring_back(env, &copy, &[pick], Locks::default())
            .unwrap();
        assert_eq!(one(&vault, &copy).fields, named[..2]);
        assert_eq!(vault.list()[0].websites.len(), 3);
        bring_all(&mut vault, &copy);
        assert_eq!(vault.list()[0].websites, other.list()[0].websites);
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
    }

    // What is here of an entry.

    /// In the copy, the entry is live.
    #[test]
    fn entry_is_found_where_it_is_here() {
        let env = &mut Machine::at(NOW + 1000);
        let (_, mut vault, id, saved) = with_password();
        let copy = vault.open_copy(&saved.file).unwrap();
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);

        // Also without another value.
        vault.trash(env, id).unwrap();
        let found = one(&vault, &copy);
        assert_eq!((found.here, found.can_take), (Here::InTrash, true));
        assert_eq!(found.fields, []);
        let picks = [all(id), some(id, &[])];
        for pick in picks {
            let mut vault = open(env, &vault.save(&mut Machine::at(NOW)).unwrap()).unwrap();
            assert_eq!(
                vault.bring_back(env, &copy, &[pick], Locks::default()),
                Ok(())
            );
            assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
            assert_eq!(vault.list()[1].in_trash, None);
        }

        vault.erase(env, id).unwrap();
        let found = one(&vault, &copy);
        assert_eq!((found.id, found.here), (id, Here::Erased));
        assert_eq!((&found.fields[..], found.can_take), (&[][..], true));
        vault
            .bring_back(env, &copy, &[all(id)], Locks::default())
            .unwrap();
        assert_eq!(passwords(&vault, id), ["start"]);
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        assert_saves(&mut vault);

        // And again.
        vault.edit(env, id, vec![password("new")]).unwrap();
        assert_eq!(one(&vault, &copy).here, Here::Live);
        vault.trash(env, id).unwrap();
        vault.erase(env, id).unwrap();
        assert_eq!(one(&vault, &copy).here, Here::Erased);
        bring_all(&mut vault, &copy);
        assert_eq!(passwords(&vault, id), ["start"]);
        assert_saves(&mut vault);
    }

    #[test]
    fn entry_that_this_vault_never_had_is_missing() {
        let there = entry_of(
            2,
            &[
                (1, single(at(B, 5), "Mail")),
                (2, Field::Single(at(B, 6), Value::Null)),
                (7, history(&[(at(B, 7), "one"), (at(C, 8), "two")])),
                (
                    10,
                    Field::Items([(ItemKey(text("a")), (at(B, 9), Value::Uint(1)))].into()),
                ),
            ],
        );
        for there in [there.clone(), trashed(there)] {
            let copy = with(&[(E, there)]);
            let mut vault = example();
            let found = one(&vault, &copy);
            assert_eq!((found.id, found.here), (E, Here::Missing));
            // It comes back live, with its earlier version, under stamps of this device.
            bring_all(&mut vault, &copy);
            let shown = ["two", "one"].map(|value| (value.to_owned(), false));
            assert_eq!(versions(&vault, E, PASSWORD), shown);
            let brought = vault.shared.entries[&E].clone();
            assert_eq!(brought.trash, None);
            let mut stamps = brought.fields.values().flat_map(Field::stamps);
            assert!(stamps.all(|stamp| stamp.device == vault.device));
            assert_eq!(
                brought.included,
                seen(&[at(vault.device, vault.notes.last_tick)])
            );
            assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
            assert_saves(&mut vault);
        }
    }

    /// The user put it there. If it is here too, this vault has a say, except for its secrets.
    #[test]
    fn entry_in_the_trash_of_the_copy_is_listed_if_it_is_gone_here() {
        let known = history(&[(at(B, 3), "known"), (at(A, 7), "ours")]);
        let here = entry_of(2, &[(1, single(at(A, 5), "old")), (7, known)]);
        let there = [
            (1, single(at(B, 9), "new")),
            (2, single(at(B, 9), "me")),
            (7, history(&[(at(B, 3), "known")])),
            (99, single(at(B, 9), "unknown")),
        ];
        for here in [here.clone(), trashed(here)] {
            let (mut vault, copy) = versus(here, trashed(entry_of(2, &there)));
            assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
            vault.shared.entries.clear();
            assert_eq!(one(&vault, &copy).here, Here::Missing);
            assert!(one(&vault, &copy).there.in_trash.is_some());
            vault.shared.erased.insert(E, seen(&[at(A, 5)]));
            assert_eq!(one(&vault, &copy).here, Here::Erased);
        }
    }

    /// For example by a removed device: it changed the password, and then trashed the entry.
    #[test]
    fn secret_that_only_the_trash_of_the_copy_has_is_listed_alone() {
        let here = [
            (1, single(at(A, 5), "ours")),
            (5, history(&[(at(A, 5), "earlier"), (at(A, 6), "notes")])),
            (7, history(&[(at(A, 5), "start")])),
        ];
        let there = [
            (1, single(at(B, 9), "theirs")),
            (2, single(at(B, 9), "me")),
            (5, history(&[(at(A, 5), "earlier")])),
            (7, history(&[(at(A, 5), "start"), (at(B, 8), "changed")])),
        ];
        let here = entry_of(2, &here);
        let there = trashed(entry_of(2, &there));
        for (ours, is_in_trash) in [(here.clone(), false), (trashed(here), true)] {
            let (mut vault, copy) = versus(ours, there.clone());
            let found = one(&vault, &copy);
            assert!(found.there.in_trash.is_some() && found.can_take);
            let place = if is_in_trash {
                Here::InTrash
            } else {
                Here::Live
            };
            assert_eq!(found.here, place);
            assert_eq!(found.fields, [secret(PASSWORD, at(B, 8), None)]);
            let other = some(E, &[&field(FieldName::Name)]);
            assert_eq!(refused(&mut vault, &copy, &[other]), Error::NotFound);

            bring_all(&mut vault, &copy);
            let entry = &vault.list()[0];
            assert_eq!((&**entry.name, &entry.account), ("ours", &None));
            assert_eq!(entry.in_trash, None);
            let shown = ["changed", "start"].map(|value| (value.to_owned(), false));
            assert_eq!(versions(&vault, E, PASSWORD), shown);
            assert_eq!(versions(&vault, E, HistoryField::Notes)[0].0, "notes");
            assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        }

        // It can only be shown if a later version wrote something in it.
        let mut newer = there;
        newer.fields.insert(99, single(at(B, 9), "unknown"));
        let (vault, copy) = versus(entry_of(2, &[]), newer);
        assert!(!one(&vault, &copy).can_take);
    }

    #[test]
    fn losing_value_in_the_trash_of_the_copy_is_offered() {
        let there = conflict(&[(at(B, 3), "loser"), (at(C, 4), "known")]);
        let there = trashed(entry_of(2, &[(7, there)]));
        // The value in use there is the one here, or an earlier one. That is listed too, because
        // the whole entry brings it into use again.
        let ours = [(at(A, 1), "known"), (at(A, 2), "ours")];
        let known = secret(PASSWORD, at(C, 4), Some(at(A, 1)));
        let loser = secret(PASSWORD, at(B, 3), None);
        for (ours, listed) in [
            (&ours[..1], &[loser.clone()][..]),
            (&ours, &[loser.clone(), known]),
        ] {
            let (mut vault, copy) = versus(entry_of(2, &[(7, history(ours))]), there.clone());
            let found = one(&vault, &copy);
            assert_eq!(found.fields, listed);
            assert_eq!(found.there.conflicts, [PASSWORD]);
            bring_all(&mut vault, &copy);
            let shown = versions(&vault, E, PASSWORD);
            assert_eq!([&*shown[0].0, &*shown[1].0], ["known", "loser"]);
            assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        }
    }

    // Open conflicts and earlier versions in the copy.

    /// For example in the old vault of a removed device: nobody else has "loser".
    #[test]
    fn losing_value_of_a_conflict_in_the_copy_is_offered() {
        let current = (at(B, 9), "both");
        let there = [(at(B, 3), "loser"), (at(C, 4), "known"), current];
        let here = history(&[(at(A, 1), "known"), (at(A, 2), "both")]);
        let (vault, copy) = versus(
            entry_of(2, &[(7, here)]),
            entry_of(2, &[(7, conflict(&there))]),
        );
        let found = one(&vault, &copy);
        // The other one is an earlier version here.
        assert_eq!(found.fields, [secret(PASSWORD, at(B, 3), None)]);
        assert_eq!(found.there.conflicts, [PASSWORD]);

        // Picked alone, it is what the user wants now.
        let env = &mut Machine::at(NOW);
        let mut picked = open(env, &{ vault }.save(&mut Machine::at(NOW)).unwrap()).unwrap();
        let mut whole = open(env, &picked.save(&mut Machine::at(NOW)).unwrap()).unwrap();
        let pick = some(E, &[&found.fields[0]]);
        picked
            .bring_back(env, &copy, &[pick], Locks::default())
            .unwrap();
        assert_eq!(versions(&picked, E, PASSWORD)[0].0, "loser");
        // With the whole entry, the value that is current there is current here.
        bring_all(&mut whole, &copy);
        let shown = ["both", "loser", "both", "known"].map(|value| (value.to_owned(), false));
        assert_eq!(versions(&whole, E, PASSWORD), shown);
        assert_eq!(whole.compare(&copy, Locks::default()).unwrap(), []);
    }

    /// The current value of the copy is current here too, and is written once more after the
    /// losing one. The user has seen it in the copy: it is no conflict with a later edit.
    #[test]
    fn value_that_is_written_once_more_counts_as_seen() {
        let there = conflict(&[(at(C, 3), "loser"), (at(B, 9), "both")]);
        let (mut vault, copy) = versus(
            entry_of(2, &[(7, history(&[(at(A, 2), "both")]))]),
            entry_of(2, &[(7, there)]),
        );
        bring_all(&mut vault, &copy);
        let edit = vec![password("new")];
        vault.edit(&Machine::at(NOW + 1), E, edit).unwrap();
        vault.shared = vault.shared.merge(&copy.shared);
        let shown = versions(&vault, E, PASSWORD);
        assert_eq!(shown[0].0, "new");
        assert!(shown.iter().all(|(_, open)| !open), "{shown:?}");
    }

    #[test]
    fn losing_value_does_not_take_the_place_of_ours_if_the_copy_is_empty_now() {
        let there = conflict(&[(at(B, 3), "loser"), (at(C, 4), "")]);
        let (mut vault, copy) = versus(
            entry_of(2, &[(7, history(&[(at(A, 5), "ours")]))]),
            entry_of(2, &[(7, there)]),
        );
        let found = one(&vault, &copy);
        assert_eq!(found.fields, [secret(PASSWORD, at(B, 3), None)]);
        bring_all(&mut vault, &copy);
        assert_eq!(versions(&vault, E, PASSWORD)[0].0, "ours");
        assert_eq!(passwords(&vault, E), ["loser", "ours"]);
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);

        // Nothing is in use on both sides, and so it stays.
        for here in [&[(7, history(&[(at(A, 5), "")]))][..], &[]] {
            let there = conflict(&[(at(B, 3), "loser"), (at(C, 4), "")]);
            let (mut vault, copy) = versus(entry_of(2, here), entry_of(2, &[(7, there)]));
            bring_all(&mut vault, &copy);
            let shown = versions(&vault, E, PASSWORD);
            assert_eq!(shown[0], (String::new(), false));
            assert_eq!(shown[1], ("loser".to_owned(), false));
            assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        }
    }

    /// Two copies of a device can use the same stamp for two values.
    #[test]
    fn losing_value_with_the_stamp_of_ours_does_not_take_its_place() {
        let there = conflict(&[(at(B, 80), "loser"), (at(C, 90), "")]);
        let (mut vault, copy) = versus(
            entry_of(2, &[(7, history(&[(at(B, 80), "ours")]))]),
            entry_of(2, &[(7, there)]),
        );
        bring_all(&mut vault, &copy);
        let shown = ["ours", "loser", "ours"].map(|value| (value.to_owned(), false));
        assert_eq!(versions(&vault, E, PASSWORD), shown);
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        assert_saves(&mut vault);
    }

    /// This many versions that nothing replaced, each with a value of its own.
    fn open_versions(count: u64, name: &str) -> Field {
        let versions = (1..=count).map(|tick| {
            let version = crate::Version {
                value: text(&format!("{name}{tick}")),
                seen: seen(&[]),
            };
            (at(B, tick), version)
        });
        Field::History(History {
            cleared: seen(&[]),
            versions: versions.collect(),
        })
    }

    /// With one version more, the value in use here would be cleared for good.
    #[test]
    fn value_that_was_in_use_here_is_never_cleared() {
        let here = || {
            entry_of(
                2,
                &[(7, history(&[(at(A, 1), "older"), (at(A, 50), "mine")]))],
            )
        };
        for count in [9, 10, 11, 12] {
            let there = entry_of(2, &[(7, open_versions(count, "v"))]);
            let (mut vault, copy) = versus(here(), there);
            let found = one(&vault, &copy);
            let fields: Vec<_> = found.fields.iter().collect();
            for pick in [all(E), some(E, &fields)] {
                if count > 10 {
                    assert_eq!(refused(&mut vault, &copy, &[pick]), Error::TooLarge);
                }
            }
            // Fewer of them can be taken.
            let pick = some(E, &fields[fields.len().saturating_sub(10)..]);
            vault
                .bring_back(&mut Machine::at(NOW), &copy, &[pick], Locks::default())
                .unwrap();
            let shown = versions(&vault, E, PASSWORD);
            assert_eq!(shown[0].0, format!("v{count}"));
            assert!(shown.iter().any(|(value, _)| value == "mine"), "{count}");
        }
    }

    /// Somebody with the vault key can forge such a copy. This test has no clock: it takes
    /// minutes if one list is searched for every item of another one.
    #[test]
    fn copy_with_very_many_versions_and_websites_is_compared_quickly() {
        let entry = |name: &str| {
            let sites = (0..30_000).map(|site| {
                let address = ItemKey(text(&format!("https://{name}{site}.example")));
                (address, (at(B, 9), Value::Uint(0)))
            });
            let fields = [
                (7, open_versions(30_000, name)),
                (10, Field::Items(sites.collect())),
                (11, open_versions(30_000, name)),
            ];
            entry_of(2, &fields)
        };
        let (vault, copy) = versus(entry("a"), entry("b"));
        assert_eq!(one(&vault, &copy).fields.len(), 90_000);

        // Without what cannot be taken, to pick all but the versions.
        let known = |name| {
            let mut entry = entry(name);
            entry.fields.remove(&11);
            entry
        };
        let (mut vault, copy) = versus(known("a"), known("b"));
        let found = one(&vault, &copy);
        let sites = found.fields.iter().filter(|field| field.version.is_none());
        let pick = some(E, &sites.collect::<Vec<_>>());
        vault
            .bring_back(&mut Machine::at(NOW), &copy, &[pick], Locks::default())
            .unwrap();
        assert_eq!(one(&vault, &copy).fields.len(), 30_000);
    }

    /// The same value twice is one difference.
    #[test]
    fn several_versions_of_the_copy_are_written_in_their_order() {
        let there = [
            (at(B, 3), "x"),
            (at(C, 4), "x"),
            (at(N, 5), "y"),
            (at(B, 9), "z"),
        ];
        let (mut vault, copy) = versus(
            entry_of(2, &[(7, history(&[(at(A, 1), "ours")]))]),
            entry_of(2, &[(7, conflict(&there))]),
        );
        let found = one(&vault, &copy);
        let expected = [at(C, 4), at(N, 5), at(B, 9)].map(|stamp| secret(PASSWORD, stamp, None));
        assert_eq!(found.fields, expected);
        let fields: Vec<_> = found.fields.iter().rev().collect();
        let twice = [some(E, &[fields[0], fields[0]])];
        assert_eq!(refused(&mut vault, &copy, &twice), Error::InvalidValue);
        let picks = [some(E, &fields)];
        vault
            .bring_back(&mut Machine::at(NOW), &copy, &picks, Locks::default())
            .unwrap();
        let shown = ["z", "y", "x", "ours"].map(|value| (value.to_owned(), false));
        assert_eq!(versions(&vault, E, PASSWORD), shown);
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
    }

    /// Of more than 11 versions the oldest replaced ones stay behind, never one that is open.
    #[test]
    fn entry_comes_with_its_open_versions_and_the_newest() {
        let old: Vec<_> = (2..=16)
            .map(|tick| (at(B, tick), tick.to_string()))
            .collect();
        let old: Vec<_> = old
            .iter()
            .map(|(stamp, value)| (*stamp, value.as_str()))
            .collect();
        let Field::History(mut versions_there) = history(&[]) else {
            panic!("another kind");
        };
        // All of them, as after a merge.
        for (stamp, value) in &old {
            let version = crate::Version {
                value: text(value),
                seen: seen(&[at(B, stamp.tick - 1)]),
            };
            versions_there.versions.insert(*stamp, version);
        }
        let there = Field::History(versions_there).join(&history(&[(at(A, 1), "open")]));
        let copy = with(&[(E, entry_of(2, &[(7, there)]))]);
        let mut vault = example();
        bring_all(&mut vault, &copy);
        let shown = versions(&vault, E, PASSWORD);
        let shown: Vec<_> = shown.iter().map(|(value, _)| value.as_str()).collect();
        let expected = [
            "16", "15", "14", "13", "12", "11", "10", "9", "8", "7", "open",
        ];
        assert_eq!(shown, expected);
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
    }

    // What this version does not understand.

    #[test]
    fn what_a_later_version_wrote_is_shown_and_not_taken() {
        let known = |value| (1, single(at(A, 5), value));
        let unknown = |stamp, value| (11, single(stamp, value));
        let plain = entry_of(2, &[known("a")]);
        let other_name = entry_of(2, &[known("b")]);
        let ours = entry_of(2, &[known("a"), unknown(at(A, 6), "u")]);
        let same = entry_of(2, &[known("a"), unknown(at(B, 9), "u")]);
        let theirs = entry_of(2, &[known("a"), unknown(at(B, 9), "v")]);
        let kind = |entry: &Entry| Entry {
            kind: 9,
            ..entry.clone()
        };
        // Here, in the copy, and how many fields differ if it is listed.
        let cases = [
            (&ours, &same, None),
            (&ours, &plain, None),
            (&ours, &theirs, Some(0)),
            (&plain, &theirs, Some(0)),
            (&ours, &other_name, Some(1)),
            (&kind(&plain), &kind(&plain), None),
            (&kind(&plain), &kind(&other_name), Some(1)),
            (&plain, &kind(&plain), Some(0)),
        ];
        for (number, (here, there, expected)) in cases.into_iter().enumerate() {
            let (mut vault, copy) = versus(here.clone(), there.clone());
            let found = vault.compare(&copy, Locks::default()).unwrap();
            let fields = found.first().map(|found| found.fields.len());
            assert_eq!(fields, expected, "{number}");
            if let Some(found) = found.first() {
                assert!(!found.can_take, "{number}");
                let error = refused(&mut vault, &copy, &[all(E)]);
                assert_eq!(error, Error::NotAllowedForType, "{number}");
            }
        }
        for there in [kind(&plain), theirs] {
            let copy = with(&[(E, there)]);
            let mut vault = example();
            let found = one(&vault, &copy);
            assert_eq!((found.here, found.can_take), (Here::Missing, false));
            let error = refused(&mut vault, &copy, &[all(E)]);
            assert_eq!(error, Error::NotAllowedForType);
        }
    }

    /// Every kind of field, with something in it that is not here, and without.
    #[test]
    fn unknown_fields_are_compared_by_value() {
        let items = |stamp, value| Field::Items([(ItemKey(text("k")), (stamp, value))].into());
        let pairs = [
            (
                single(at(A, 5), "x"),
                single(at(B, 9), "x"),
                single(at(A, 5), "y"),
            ),
            (
                history(&[(at(A, 5), "x")]),
                history(&[(at(B, 9), "x")]),
                conflict(&[(at(B, 3), "y"), (at(B, 9), "x")]),
            ),
            (
                Field::Mark(text("x")),
                Field::Mark(text("x")),
                Field::Mark(text("y")),
            ),
            (
                items(at(A, 5), text("x")),
                items(at(B, 9), text("x")),
                items(at(A, 5), text("y")),
            ),
            (
                single(at(A, 5), "x"),
                single(at(A, 5), ""),
                Field::Mark(text("x")),
            ),
        ];
        for (number, (here, same, other)) in pairs.into_iter().enumerate() {
            let entry = |field: &Field| entry_of(2, &[(11, field.clone())]);
            let (vault, copy) = versus(entry(&here), entry(&same));
            // Something here that is empty there counts too, as for known fields.
            let expected = usize::from(number == 4);
            assert_eq!(
                vault.compare(&copy, Locks::default()).unwrap().len(),
                expected,
                "{number}"
            );
            let (vault, copy) = versus(entry(&here), entry(&other));
            assert_eq!(
                vault.compare(&copy, Locks::default()).unwrap().len(),
                1,
                "{number}"
            );
            let (vault, copy) = versus(entry_of(2, &[]), entry(&other));
            assert_eq!(
                vault.compare(&copy, Locks::default()).unwrap().len(),
                1,
                "{number}"
            );
        }
        let empty = [
            single(at(A, 5), ""),
            history(&[]),
            items(at(A, 5), Value::Null),
        ];
        for field in empty {
            let (vault, copy) = versus(entry_of(2, &[]), entry_of(2, &[(11, field)]));
            assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        }
    }

    #[test]
    fn copy_that_needs_a_newer_version_is_only_shown() {
        let mut vault = example();
        let mut other = Other::new(B, 1);
        let there = entry_of(2, &[(7, history(&[(at(B, 5), "one")]))]);
        other.shared.entries.insert(E, there);
        let copy = vault
            .open_copy(&other.file_for(2, place().0, &key()))
            .unwrap();
        assert!(copy.needs_newer_version());
        let found = one(&vault, &copy);
        assert_eq!((found.here, found.can_take), (Here::Missing, false));
        assert_eq!(*copy.reveal(E, PASSWORD).unwrap()[0].value, "one");
        let error = refused(&mut vault, &copy, &[all(E)]);
        assert_eq!(error, Error::NotAllowedForType);
    }

    /// Only a forged file has these.
    #[test]
    fn fields_of_another_type_are_shown_and_not_taken() {
        let there = entry_of(2, &[(8, history(&[(at(B, 5), "token")]))]);
        let (vault, copy) = versus(entry_of(2, &[]), there);
        let found = one(&vault, &copy);
        assert_eq!(found.fields, [secret(HistoryField::Token, at(B, 5), None)]);
        assert!(!found.can_take);
        // Such a field here is no reason to refuse the rest.
        let token = entry_of(3, &[(1, single(at(B, 5), "Mail"))]);
        let site = Field::Items([(ItemKey(text("a")), (at(A, 5), Value::Uint(0)))].into());
        let (vault, copy) = versus(entry_of(3, &[(10, site)]), token);
        let found = one(&vault, &copy);
        assert_eq!(
            (found.fields, found.can_take),
            (vec![field(FieldName::Name)], true)
        );
    }

    // Refusing.

    /// In the order of the checks. Each time a good pick comes first, and nothing is written.
    #[test]
    fn picks_are_refused_together() {
        let other = EntryId([0xe2; 16]);
        let gone = EntryId([0xe3; 16]);
        let there = |name| entry_of(2, &[(1, single(at(B, 5), name))]);
        let newer = entry_of(2, &[(11, single(at(B, 5), "u"))]);
        let new = EntryId([0xe4; 16]);
        let copy = with(&[(E, there("a")), (other, newer), (new, there("b"))]);
        let mut vault = example();
        vault
            .shared
            .entries
            .insert(E, entry_of(2, &[(1, single(at(A, 5), "z"))]));
        let name = field(FieldName::Name);
        let good = some(E, &[&name]);
        let cases: &[(&[Pick], Error)] = &[
            (&[good.clone(), all(gone), all(other)], Error::NotFound),
            (&[good.clone(), all(other)], Error::NotAllowedForType),
            (&[good.clone(), some(new, &[&name])], Error::NotFound),
            (&[good.clone(), good.clone()], Error::InvalidValue),
            (&[good.clone(), some(new, &[])], Error::InvalidValue),
            (&[some(E, &[&name, &name])], Error::InvalidValue),
            (
                &[some(E, &[&name, &name]), some(new, &[&name])],
                Error::NotFound,
            ),
            (&[some(E, &[])], Error::InvalidValue),
            (&[], Error::InvalidValue),
            (
                &[some(E, &[&name, &field(FieldName::Account)])],
                Error::NotFound,
            ),
            (
                &[some(E, &[&secret(PASSWORD, at(B, 5), None)])],
                Error::NotFound,
            ),
        ];
        for (picks, error) in cases {
            assert_eq!(refused(&mut vault, &copy, picks), *error, "{picks:?}");
        }
        assert_eq!(
            vault.bring_back(&mut Machine::at(NOW), &copy, &[good], Locks::default()),
            Ok(())
        );
    }

    /// What does not differ any more since the user saw it is not written.
    #[test]
    fn stale_picks_are_refused() {
        let (world, mut vault, id, saved) = with_password();
        let copy = vault.open_copy(&saved.file).unwrap();
        vault.edit(&world.env, id, vec![password("new")]).unwrap();
        let found = one(&vault, &copy);
        vault
            .edit(&world.env, id, vec![name("Mail"), password("start")])
            .unwrap();
        let pick = some(id, &[&found.fields[0]]);
        assert_eq!(refused(&mut vault, &copy, &[pick]), Error::NotFound);
        assert_eq!(refused(&mut vault, &copy, &[all(id)]), Error::NotFound);
    }

    #[test]
    fn vault_that_takes_no_edits_can_still_be_compared() {
        let (mut world, mut laptop) = World::new();
        let mut phone = world.join();
        world.sync(&mut laptop);
        let device = phone.device;
        world.remove(&mut laptop, device);
        world.upload(&mut laptop);
        let old = copy(&mut laptop);
        let saved = phone.save(&mut world.env).unwrap();
        world.learn_removal(&mut phone, &saved);
        phone.shared.entries.clear();
        assert_eq!(one(&phone, &old).here, Here::Missing);
        assert_eq!(refused(&mut phone, &old, &[all(entry())]), Error::ReadOnly);

        let file = Other::new(B, 1).file_for(2, place().0, &key());
        let saved = crate::vault::testing::saved(file);
        let mut newer = super::super::testing::open_as(&Machine::at(NOW), &saved, B).unwrap();
        newer.shared.entries.clear();
        assert_eq!(vault_error(&mut newer, &old), Error::ReadOnly);
    }

    fn vault_error(vault: &mut Vault, copy: &OtherCopy) -> Error {
        refused(vault, copy, &[all(entry())])
    }

    /// Somebody started fresh keys while the phone was offline. The old vault has used up its
    /// ticks, and its stamps say nothing in the new one.
    #[test]
    fn values_come_from_a_vault_with_other_keys() {
        let (mut world, mut old, id, _) = with_password();
        let env = &mut world.env;
        let new = NewVault {
            password: "brisk-magpie",
            setting: HashSetting::LowMemory,
            vault_name: "New",
            device_name: "Laptop",
            kit: None,
        };
        let (mut vault, _) = Vault::create(env, &new, ClockReport::default()).unwrap();
        let copied = old
            .copy_to(env, &mut vault, None, true, true, Locks::default())
            .unwrap();
        assert!(copied.entries.iter().all(|(from, to)| from == to));
        assert_eq!(vault.compare(&old.as_copy(), Locks::default()).unwrap(), []);

        vault.edit(env, id, vec![password("laptop")]).unwrap();
        old.edit(env, id, vec![password("phone")]).unwrap();
        let late = old
            .add_entry(env, EntryType::Password, vec![password("late")])
            .unwrap();
        let history = old.shared.entries.get_mut(&id).unwrap();
        let Some(Field::History(history)) = history.fields.get_mut(&7) else {
            panic!("no password");
        };
        let last = at(old.device, MAX_TICK);
        history.write(last, text("last")).unwrap();

        let copy = old.as_copy();
        let found = vault.compare(&copy, Locks::default()).unwrap();
        let here = |id| found.iter().find(|found| found.id == id).unwrap().here;
        assert_eq!((here(late), here(id)), (Here::Missing, Here::Live));
        let before = vault.notes.last_tick;
        bring_all(&mut vault, &copy);
        assert!(
            vault.notes.last_tick < before + T,
            "its ticks were taken over"
        );
        assert_eq!(versions(&vault, id, PASSWORD)[0].0, "last");
        assert_eq!(passwords(&vault, id), ["laptop", "last", "start"]);
        assert_eq!(passwords(&vault, late), ["late"]);
        let device = vault.device;
        for entry in vault.shared.entries.values() {
            let mut lists = entry.included.0.keys();
            assert!(lists.all(|author| *author == device));
            for field in entry.fields.values() {
                let Field::History(history) = field else {
                    continue;
                };
                let mut seen = history
                    .versions
                    .values()
                    .flat_map(|version| version.seen.0.keys());
                assert!(
                    seen.all(|author| *author == device),
                    "stamps of the old vault"
                );
            }
        }
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        vault.save(&mut world.env).unwrap();
    }

    /// The ticks of the copy count, and one too few is enough to refuse all of it.
    #[test]
    fn nothing_is_written_without_enough_ticks() {
        let there = |tick| {
            let password = history(&[(at(B, tick), "one")]);
            with(&[(E, entry_of(2, &[(1, single(at(B, 5), "a")), (7, password)]))])
        };
        let mut vault = example();
        let error = refused(&mut vault, &there(MAX_TICK - 1), &[all(E)]);
        assert_eq!(error, Error::ClockExhausted);
        bring_all(&mut vault, &there(MAX_TICK - 2));
        assert_eq!(vault.notes.last_tick, MAX_TICK);
    }

    /// Somebody writes the id of this vault into a file with another key, and the greatest tick.
    #[test]
    fn ticks_of_a_file_with_another_key_do_not_count() {
        let mut other = Other::new(B, 1);
        let password = history(&[(at(B, MAX_TICK), "one")]);
        other.shared.entries = [(E, entry_of(2, &[(7, password)]))].into();
        let other_key = VaultKey::from_bytes(&[9; 32]).unwrap();
        let file = other.file_for(1, place().0, &other_key);
        let copy = OtherCopy::open(&file, Credential::Key(&other_key)).unwrap();
        let mut vault = example();
        bring_all(&mut vault, &copy);
        assert_eq!(passwords(&vault, E), ["one"]);
        assert!(vault.notes.last_tick < MAX_TICK >> 1);
    }

    /// The user did not type them, so the limits for typing do not count.
    #[test]
    fn long_values_and_many_websites_come_back() {
        let long = "x".repeat(MAX_NAME_BYTES + 1);
        let sites = (0..101).map(|site| {
            let address = ItemKey(text(&format!("https://{site:03}.example")));
            (address, (at(B, 9), Value::Uint(0)))
        });
        let there = [
            (1, single(at(B, 5), &long)),
            (10, Field::Items(sites.collect())),
        ];
        let (mut vault, copy) = versus(entry_of(2, &[]), entry_of(2, &there));
        bring_all(&mut vault, &copy);
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), []);
        assert_eq!(vault.list()[0].websites.len(), 101);
    }

    /// Two copies that each fit into a file, but not together.
    #[test]
    fn nothing_is_written_if_no_file_could_hold_it() {
        let note = "x".repeat(9 * 1024 * 1024);
        let note = |tick| entry_of(2, &[(5, history(&[(at(B, tick), &note)]))]);
        let copy = with(&[(E, note(5)), (EntryId([0xe2; 16]), entry_of(2, &[]))]);
        let mut vault = example();
        vault.shared.entries.insert(EntryId([1; 16]), note(6));
        let picks = [all(E), all(EntryId([0xe2; 16]))];
        assert_eq!(refused(&mut vault, &copy, &picks), Error::TooLarge);
        // Without the large one there is room.
        assert!(
            vault
                .bring_back(&mut Machine::at(NOW), &copy, &picks[1..], Locks::default())
                .is_ok()
        );
    }

    // Other devices.

    /// Two devices that know the same entry.
    fn laptop_and_phone() -> (World, Vault, Vault, EntryId) {
        let (mut world, laptop, id, _) = with_password();
        let phone = world.join();
        (world, laptop, phone, id)
    }

    /// The clock of the phone is ahead.
    #[test]
    fn last_edit_wins_after_bringing_back_from_a_device_that_is_ahead() {
        let (mut world, mut laptop, mut phone, id) = laptop_and_phone();
        let ahead = Machine::at(NOW + 40_000_000);
        let edits = vec![name("phone"), password("phone")];
        phone.edit(&ahead, id, edits).unwrap();
        let copy = copy(&mut phone);
        assert_eq!(one(&laptop, &copy).fields.len(), 2);

        bring_all(&mut laptop, &copy);
        let edits = vec![name("last"), password("last")];
        laptop.edit(&world.env, id, edits).unwrap();
        world.upload(&mut phone);
        world.sync(&mut laptop);
        world.sync(&mut phone);
        assert_eq!(laptop.shared, phone.shared);
        for vault in [&laptop, &phone] {
            let list = vault.list();
            let entry = list.iter().find(|entry| entry.id == id).unwrap();
            assert_eq!(
                (entry.name.as_str(), &entry.conflicts[..]),
                ("last", &[][..])
            );
            assert_eq!(versions(vault, id, PASSWORD)[0].0, "last");
        }
    }

    /// Only the version that came back counts as seen. A later one is still a conflict.
    #[test]
    fn later_edit_of_the_other_device_is_a_conflict() {
        let (mut world, mut laptop, mut phone, id) = laptop_and_phone();
        phone.edit(&world.env, id, vec![password("phone")]).unwrap();
        let copy = copy(&mut phone);
        world.env.now += 1000;
        phone.edit(&world.env, id, vec![password("later")]).unwrap();
        bring_all(&mut laptop, &copy);
        world.upload(&mut phone);
        world.sync(&mut laptop);
        let shown = versions(&laptop, id, PASSWORD);
        let open: Vec<_> = shown.iter().filter(|(_, open)| *open).collect();
        assert_eq!(open.len(), 2, "{shown:?}");
        assert!(open.iter().any(|(value, _)| value == "later"));
    }

    /// Edits of the other device in other fields were not picked, so an erasure here must not
    /// cover them.
    #[test]
    fn what_was_not_picked_is_not_counted_as_seen() {
        let (mut world, mut laptop, mut phone, id) = laptop_and_phone();
        let edits = vec![Edit::Notes(string("only here")), password("phone")];
        phone.edit(&world.env, id, edits).unwrap();
        let copy = copy(&mut phone);
        let found = one(&laptop, &copy);
        let pick = some(id, &[&found.fields[1]]);
        assert_eq!(found.fields[1].field, FieldName::Secret(PASSWORD));
        laptop
            .bring_back(&mut world.env, &copy, &[pick], Locks::default())
            .unwrap();
        laptop.trash(&world.env, id).unwrap();
        laptop.erase(&world.env, id).unwrap();
        world.upload(&mut phone);
        let reports = world.sync(&mut laptop);
        assert_eq!(reports, [Report::EntryCameBack(id)]);
        let notes = versions(&laptop, id, HistoryField::Notes);
        assert_eq!(notes, [("only here".to_owned(), false)]);
    }

    /// The phone still has the entry that the laptop erased, or has erased it too.
    #[test]
    fn brought_back_entry_stays_when_others_know_the_erased_one() {
        for phone_erases in [false, true] {
            let (mut world, mut laptop, mut phone, id) = laptop_and_phone();
            let copy = copy(&mut laptop);
            laptop.trash(&world.env, id).unwrap();
            laptop.erase(&world.env, id).unwrap();
            if phone_erases {
                phone.trash(&world.env, id).unwrap();
                phone.erase(&world.env, id).unwrap();
                world.upload(&mut phone);
            }
            bring_all(&mut laptop, &copy);
            world.sync(&mut laptop);
            world.sync(&mut phone);
            world.sync(&mut laptop);
            assert_eq!(laptop.shared, phone.shared);
            assert_eq!(laptop.list().len(), 2);
            assert_eq!(passwords(&phone, id), ["start"]);
        }
    }

    /// Nothing is written then, and the erased list covers what has no edit.
    #[test]
    fn entry_without_values_can_come_back() {
        let (mut world, mut laptop, mut phone, _) = laptop_and_phone();
        let id = laptop
            .add_entry(&mut world.env, EntryType::Password, vec![])
            .unwrap();
        world.sync(&mut laptop);
        world.sync(&mut phone);
        let copy = copy(&mut laptop);
        for vault in [&mut laptop, &mut phone] {
            vault.trash(&world.env, id).unwrap();
            vault.erase(&world.env, id).unwrap();
        }
        world.upload(&mut phone);
        bring_all(&mut laptop, &copy);
        world.sync(&mut laptop);
        world.sync(&mut phone);
        assert_eq!(laptop.shared, phone.shared);
        assert!(phone.list().iter().any(|entry| entry.id == id));
    }

    /// The device was removed, joined as a new one, and brings what only its old vault has.
    #[test]
    fn values_come_back_from_the_old_vault_of_a_removed_device() {
        let (mut world, mut laptop, mut phone, id) = laptop_and_phone();
        let late = phone
            .add_entry(&mut world.env, EntryType::Password, vec![password("late")])
            .unwrap();
        phone.edit(&world.env, id, vec![password("phone")]).unwrap();
        let old = phone.save(&mut world.env).unwrap();
        world.sync(&mut laptop);
        let device = phone.device;
        world.remove(&mut laptop, device);
        world.env.now += 1000;
        laptop
            .edit(&world.env, id, vec![password("laptop")])
            .unwrap();
        world.upload(&mut laptop);

        let mut new = world.join();
        let copy = new.open_copy(&old.file).unwrap();
        let found = new.compare(&copy, Locks::default()).unwrap();
        let here = |id| found.iter().find(|found| found.id == id).unwrap().here;
        assert_eq!((here(late), here(id)), (Here::Missing, Here::Live));
        bring_all(&mut new, &copy);
        world.sync(&mut new);
        world.sync(&mut laptop);
        assert_eq!(laptop.shared, new.shared);
        assert_eq!(passwords(&laptop, late), ["late"]);
        assert_eq!(versions(&laptop, id, PASSWORD)[0].0, "phone");
        assert_eq!(passwords(&laptop, id), ["laptop", "phone", "start"]);
        // The lists and devices of the old vault are not taken.
        assert!(new.shared.is_removed(device));
        assert_eq!(new.compare(&copy, Locks::default()).unwrap(), []);
    }

    /// "offline" is the oldest version here. Taking two versions writes twice, and nobody could
    /// see it in between.
    #[test]
    fn bringing_back_several_versions_keeps_what_nothing_had_replaced() {
        let chain: Vec<_> = (3..=13).map(|tick| (at(A, tick), "here")).collect();
        let field = history(&chain).join(&history(&[(at(B, 2), "offline")]));
        let here = entry_of(2, &[(7, field)]);
        let there = |id, first: &'static str, second| {
            let field = conflict(&[(at(A, 22), first), (at(B, 23), second)]);
            (id, entry_of(2, &[(7, field)]))
        };
        let of_another_vault = VaultId([9; 16]);
        for vault_id in [place().0, of_another_vault] {
            let mut vault = example();
            vault.shared.entries = [(E, here.clone())].into();
            let mut copy = with(&[there(E, "red", "blue")]);
            copy.vault = super::VaultHash::of(vault_id, &vault.key);
            bring_all(&mut vault, &copy);
            let found = passwords(&vault, E);
            assert_eq!(found, ["blue", "here", "offline", "red"]);
        }
    }

    #[test]
    fn nothing_but_values_is_taken_from_the_copy() {
        let mut other = Other::new(B, 1);
        other.shared = Shared {
            settings: [(1, single(at(B, 50), "Other name"))].into(),
            devices: [(N.0.to_vec(), Record::new())].into(),
            entries: [(E, trashed(entry_of(2, &[(1, single(at(B, 60), "Mail"))])))].into(),
            erased: [(entry(), seen(&[at(B, 70)]))].into(),
            unknown: BTreeMap::new(),
        };
        other
            .notes
            .known
            .insert(DeviceId([3; 8]), vec![Other::new(C, 5).known()]);
        let mut vault = example();
        let before = vault.shared.clone();
        let (slots, known) = (vault.slots.clone(), vault.notes.known.clone());
        let copy = vault.open_copy(&other.file()).unwrap();
        bring_all(&mut vault, &copy);
        vault.shared.entries.remove(&E).unwrap();
        assert_eq!(vault.shared, before);
        assert_eq!((vault.slots, vault.notes.known), (slots, known));
    }
}
