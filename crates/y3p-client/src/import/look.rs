//! What a vault says about entries that were read, before anything is saved: `lookFor` and `review` of
//! `locals/app/src/import`.

use y3p_core::limits::MAX_IMPORTED_BYTES;
use y3p_core::{
    Already, Edit, EntryId, EntrySummary, EntryType, Env, Error, HistoryField, NewEntry,
    RevealedVersion, SiteRecoveryCode, Vault,
};
use y3p_import::{Lack, Reason};
use zeroize::Zeroizing;

use super::entry::{Entry, HasPasskey};
use super::{Import, Place};

type Text = Zeroizing<String>;

/// One row of the list. Nothing in it is a secret.
pub struct Row {
    /// Its place in the list. It can change with another part of an export.
    pub index: usize,
    /// Empty if it has none
    pub name: Text,
    pub account: Option<Text>,
    /// `None` if it is refused
    pub kind: Option<EntryType>,
    pub passkey: Option<HasPasskey>,
    pub already: Here,
    pub is_chosen: bool,
    /// In their written form
    pub websites: Vec<Text>,
    /// Websites that a vault cannot take
    pub left_out: Vec<Text>,
    /// How many of its earlier versions a vault does not keep
    pub lost_versions: usize,
    pub lacks: Vec<Lack>,
    pub was_in_trash: bool,
    pub was_archived: bool,
}

/// Whether it is there already.
#[derive(Debug, PartialEq, Eq)]
pub enum Here {
    No,
    /// In the vault, as the entry with this name
    Same {
        name: Text,
        in_trash: bool,
        differs: Vec<Detail>,
    },
    /// The vault has one with this name, but another secret.
    SameName,
    /// In this import, as the entry with this name
    Repeated {
        name: Text,
        differs: Vec<Detail>,
    },
    Refused(Why),
}

/// What an entry that was read has, and the one that it is the same as does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Account,
    Notes,
    Websites,
    Expiry,
    RecoveryCodes,
    Earlier,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Reason(Reason),
    /// It may need another password than the one that opened the file.
    OtherPassword,
    /// The text file of authenticator.cc cannot say that a key is hexadecimal, but its JSON can.
    SecretInText,
}

impl Import {
    /// The list as the vault is now. `ReadOnly` if it takes no entries.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::look_for`].
    pub fn rows(&mut self, vault: &Vault) -> Result<Vec<Row>, Error> {
        let is_unsure = std::mem::take(&mut self.is_unsure);
        let why: Vec<_> = self.refused().map(|refused| self.why(refused)).collect();
        let new: Vec<NewEntry> = self.entries().map(|entry| entry.new.clone()).collect();
        let list = vault.list();
        let found = vault.look_for(&new)?;
        let mut looked = found.into_iter();
        let mut why = why.into_iter();
        let mut rows = Vec::new();
        for (index, place) in self.places_mut().enumerate() {
            rows.push(match place {
                Place::Refused(refused) => Row::refused(
                    index,
                    refused.name.clone().unwrap_or_default(),
                    why.next().unwrap_or(Why::Reason(refused.reason)),
                ),
                Place::Entry(entry) => {
                    let found = looked.next().unwrap_or(Already::No);
                    let already = look(vault, &list, entry, found, &new)?;
                    entry.is_proposed = !entry.was_in_trash
                        && !entry.was_archived
                        && matches!(already, Here::No | Here::SameName);
                    let is_here = matches!(already, Here::Same { .. });
                    // What was saved must not be added again.
                    if matches!(already, Here::Refused(_)) || (is_unsure && is_here) {
                        entry.choice = None;
                    }
                    Row::of(index, entry, already)
                }
            });
        }
        Ok(rows)
    }

    /// Takes the entry that this row is the same as out of the trash. `NotFound` if there is none.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::restore`].
    pub fn restore(&self, index: usize, vault: &mut Vault, env: &impl Env) -> Result<(), Error> {
        let Some(Place::Entry(entry)) = self.places().nth(index) else {
            return Err(Error::NotFound);
        };
        match vault.look_for(std::slice::from_ref(&entry.new))?.first() {
            Some(Already::Same(id)) => vault.restore(env, *id),
            _ => Err(Error::NotFound),
        }
    }

    /// Adds all chosen entries, or none. Gives how many. After it is saved, [`Import::finish`] comes.
    ///
    /// # Errors
    ///
    /// `TooLarge` if the vault has no room for them, and those of [`Vault::add_entries`].
    pub fn add(&self, vault: &mut Vault, env: &mut impl Env) -> Result<usize, Error> {
        let chosen = self.entries().filter(|entry| entry.is_chosen());
        let (mut first, mut later) = (Vec::new(), Vec::new());
        for entry in chosen {
            let mut steps = entry.steps().into_iter();
            first.push(NewEntry {
                kind: entry.new.kind,
                edits: steps.next().unwrap_or_default(),
            });
            later.push(steps);
        }
        let ids = vault.add_entries(env, first)?;
        for (id, steps) in ids.iter().zip(later) {
            for edits in steps {
                vault.edit(env, *id, edits)?;
            }
        }
        // The core checks this too, but only for `add_entries`: with more, the vault could not be synced.
        let list = vault.list();
        let size = list.iter().map(|entry| entry.size);
        if size.fold(0, usize::saturating_add) > MAX_IMPORTED_BYTES {
            return Err(Error::TooLarge);
        }
        Ok(ids.len())
    }
}

impl Row {
    fn of(index: usize, entry: &Entry, already: Here) -> Self {
        let values = Values::of(&entry.new);
        Self {
            index,
            name: values.name,
            account: values.account,
            kind: (!matches!(already, Here::Refused(_))).then_some(entry.new.kind),
            passkey: entry.passkey,
            already,
            is_chosen: entry.is_chosen(),
            websites: values.websites,
            left_out: entry.left_out.clone(),
            lost_versions: entry.lost_versions,
            lacks: entry.lacks.clone(),
            was_in_trash: entry.was_in_trash,
            was_archived: entry.was_archived,
        }
    }

    fn refused(index: usize, name: Text, why: Why) -> Self {
        Self {
            index,
            name,
            account: None,
            kind: None,
            passkey: None,
            already: Here::Refused(why),
            is_chosen: false,
            websites: Vec::new(),
            left_out: Vec::new(),
            lost_versions: 0,
            lacks: Vec::new(),
            was_in_trash: false,
            was_archived: false,
        }
    }
}

fn look(
    vault: &Vault,
    list: &[EntrySummary],
    entry: &Entry,
    found: Already,
    all: &[NewEntry],
) -> Result<Here, Error> {
    Ok(match found {
        Already::No => Here::No,
        Already::SameName(_) => Here::SameName,
        Already::Invalid(error) => Here::Refused(Why::Reason(match error {
            Error::TooLarge => Reason::TooLong,
            _ => Reason::Unreadable,
        })),
        Already::Repeated(first) => {
            let first = all.get(first).ok_or(Error::NotFound)?;
            let first = Values::of(first);
            let mut differs = differences(&Values::of(&entry.new), &first);
            // Not compared: two of one file with versions of their own are rare.
            if !entry.earlier.is_empty() {
                differs.push(Detail::Earlier);
            }
            Here::Repeated {
                name: first.name,
                differs,
            }
        }
        Already::Same(id) => {
            let held = list.iter().find(|held| held.id == id);
            let held = held.ok_or(Error::NotFound)?;
            let values = Values {
                name: held.name.clone(),
                account: held.account.clone(),
                notes: in_use(vault, id, HistoryField::Notes)?.map(|version| version.value),
                websites: held
                    .websites
                    .iter()
                    .map(|(address, _)| address.clone())
                    .collect(),
                expiry: held.token_expiry,
                recovery_codes: in_use(vault, id, HistoryField::SiteRecoveryCodes)?
                    .and_then(|version| version.recovery_codes)
                    .unwrap_or_default(),
            };
            let mut differs = differences(&Values::of(&entry.new), &values);
            if lacks_earlier(vault, id, &entry.earlier)? {
                differs.push(Detail::Earlier);
            }
            Here::Same {
                name: values.name,
                in_trash: held.in_trash.is_some(),
                differs,
            }
        }
    })
}

/// Not if it has the extra lock: nobody gave its key, so the list says that it differs.
fn in_use(
    vault: &Vault,
    id: EntryId,
    field: HistoryField,
) -> Result<Option<RevealedVersion>, Error> {
    let mut versions = vault.reveal(id, field)?.into_iter();
    Ok(versions.find(|version| version.current && !version.locked))
}

/// What a list compares
struct Values {
    name: Text,
    account: Option<Text>,
    notes: Option<Text>,
    websites: Vec<Text>,
    expiry: Option<u64>,
    recovery_codes: Vec<SiteRecoveryCode>,
}

impl Values {
    fn of(entry: &NewEntry) -> Self {
        let mut values = Self {
            name: Text::default(),
            account: None,
            notes: None,
            websites: Vec::new(),
            expiry: None,
            recovery_codes: Vec::new(),
        };
        for edit in &entry.edits {
            match edit {
                Edit::Name(name) => values.name = name.clone(),
                Edit::Account(account) => values.account.clone_from(account),
                Edit::Notes(notes) => values.notes = Some(notes.clone()),
                Edit::TokenExpiry(day) => values.expiry = *day,
                Edit::SiteRecoveryCodes(codes) => values.recovery_codes.clone_from(codes),
                Edit::AddWebsite { address, .. } => values.websites.push(address.clone()),
                _ => {}
            }
        }
        values
    }
}

/// What would stay behind if only the other one is kept. The list says the name in any case.
fn differences(entry: &Values, other: &Values) -> Vec<Detail> {
    let websites = entry.websites.iter();
    [
        (
            entry.account.is_some() && entry.account != other.account,
            Detail::Account,
        ),
        (
            entry.notes.is_some() && entry.notes != other.notes,
            Detail::Notes,
        ),
        (
            websites
                .into_iter()
                .any(|one| !other.websites.contains(one)),
            Detail::Websites,
        ),
        (
            entry.expiry.is_some() && entry.expiry != other.expiry,
            Detail::Expiry,
        ),
        (
            lacks_codes(&other.recovery_codes, &entry.recovery_codes),
            Detail::RecoveryCodes,
        ),
    ]
    .into_iter()
    .filter_map(|(differs, what)| differs.then_some(what))
    .collect()
}

/// Whether one of these, or a mark of one, would be lost.
fn lacks_codes(held: &[SiteRecoveryCode], codes: &[SiteRecoveryCode]) -> bool {
    let mut pairs = held.iter().zip(codes);
    !codes.is_empty()
        && (held.len() != codes.len()
            || pairs.any(|(held, code)| held.text != code.text || (code.used && !held.used)))
}

/// Whether the vault lacks one that the file has, or nobody can tell without a key. An empty one is no loss.
fn lacks_earlier(vault: &Vault, id: EntryId, earlier: &[Edit]) -> Result<bool, Error> {
    for edit in earlier {
        let held = |field| vault.reveal(id, field);
        let has_text = |field, text: &Text| {
            let held = held(field)?;
            let is_same = |held: &RevealedVersion| !held.locked && held.value == *text;
            Ok(text.is_empty() || held.iter().any(is_same))
        };
        let is_here: Result<bool, Error> = match edit {
            Edit::Password(text) => has_text(HistoryField::Password, text),
            Edit::Token(text) => has_text(HistoryField::Token, text),
            Edit::Notes(text) => has_text(HistoryField::Notes, text),
            Edit::Otp(otp) => {
                let settings = (otp.algorithm, otp.digits, otp.period);
                let secret = super::entry::base32(&otp.secret);
                let held = held(HistoryField::Otp)?;
                let mut same = held.iter().filter(|held| held.otp == Some(settings));
                Ok(same.any(|held| held.value == secret))
            }
            Edit::SiteRecoveryCodes(codes) => {
                let held = held(HistoryField::SiteRecoveryCodes)?;
                let mut held = held.iter().map(|held| held.recovery_codes.as_deref());
                let has_all = |held: Option<&[_]>| !lacks_codes(held.unwrap_or_default(), codes);
                Ok(codes.is_empty() || held.any(has_all))
            }
            _ => Ok(true),
        };
        if !is_here? {
            return Ok(true);
        }
    }
    Ok(false)
}
