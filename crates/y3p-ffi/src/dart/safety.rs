//! Earlier copies, comparing, backups that are only read, two states of one vault, and damaged files.

use y3p_client::{Before, CopyId, Fate, OpenState, Picked, Typed, Whose};
use y3p_core::{Algorithm, EntrySummary, FieldName, Here, HistoryField, RevealedVersion};

use super::MOST_NAMES;
use super::entries::Kind;
use super::keys::with_kit;
use crate::Problem;
use crate::state::{self, Source, entry_id, vault_id, write_id};

/// What is here of the vault of a backup.
pub enum BackupPlace {
    /// It can be restored.
    New,
    /// It can only be compared with the vault.
    Here,
    /// The user can put the vault back first.
    Removed,
}

pub struct BackupOf {
    pub vault: String,
    pub place: BackupPlace,
}

/// `Damaged` or `UnknownFormat` if it is no backup.
pub fn backup_of(backup: Vec<u8>) -> Result<BackupOf, Problem> {
    let (vault, whose) = state::whose(&backup)?;
    Ok(BackupOf {
        vault: write_id(&vault.0),
        place: match whose {
            Whose::New => BackupPlace::New,
            Whose::Here => BackupPlace::Here,
            Whose::Removed => BackupPlace::Removed,
        },
    })
}

/// A backup of a later version, open only to be read. `entries`, `code` and `entry_values` read it too.
pub struct Reading {
    pub vault: String,
    pub name: String,
}

pub fn reading() -> Result<Option<Reading>, Problem> {
    state::reading(|vault| Reading {
        vault: write_id(&vault.id().0),
        name: vault.name().to_string(),
    })
}

pub fn close_reading() {
    state::close_reading();
}

pub enum CopyReason {
    Restore,
    Damage,
}

pub struct EarlierCopy {
    pub id: i64,
    pub saved_ms: i64,
    /// Nothing for an ordinary save
    pub before: Option<CopyReason>,
}

/// From the newest to the oldest.
pub fn earlier_copies(vault: String) -> Result<Vec<EarlierCopy>, Problem> {
    let mut all = state::copies(vault_id(&vault)?)?;
    all.sort_by_key(|copy| std::cmp::Reverse((copy.saved_at_ms, copy.id)));
    let copy = |copy: y3p_client::EarlierCopy| EarlierCopy {
        id: copy.id.0,
        saved_ms: copy.saved_at_ms.cast_signed(),
        before: copy.before.map(|before| match before {
            Before::Restore => CopyReason::Restore,
            Before::Damage => CopyReason::Damage,
        }),
    };
    Ok(all.into_iter().map(copy).collect())
}

/// `NotConfirmed` as long as an old password or kit needs it.
pub fn delete_copy(vault: String, copy: i64) -> Result<(), Problem> {
    state::drop_copy(vault_id(&vault)?, CopyId(copy))
}

/// What the vault is compared with. Only one at a time.
pub struct Comparison {
    /// When it was saved, if that is known
    pub at_ms: Option<i64>,
    pub needs_newer_version: bool,
    /// It can have something that is not in the list.
    pub has_unknown: bool,
    pub differences: Vec<Difference>,
}

pub enum Place {
    Live,
    InTrash,
    Erased,
    Missing,
}

/// An entry that the copy has and the vault does not have, or not so.
pub struct Difference {
    pub entry: String,
    pub kind: Kind,
    /// As it is here now, or there if it is not here
    pub name: String,
    pub account: Option<String>,
    pub is_locked: bool,
    pub here: Place,
    /// Since when it is in the trash of the copy
    pub trashed_ms: Option<i64>,
    pub can_take: bool,
    /// It cannot, because a secret in it does not open. Otherwise a later version made it.
    pub is_damaged: bool,
    /// It was changed on two devices in the copy.
    pub has_conflict: bool,
    pub fields: Vec<DifferentField>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Name,
    Account,
    Icon,
    Colour,
    ExpiryDate,
    Website,
    Notes,
    SetupKey,
    Password,
    Token,
    Passkey,
    RecoveryCodes,
    UsedRecoveryCodes,
}

pub struct DifferentField {
    pub field: FieldKind,
    /// From 1, if there are several of this kind
    pub number: Option<i64>,
    /// What can be shown at once. Nothing for no value, and for a secret: see [`reveal_difference`].
    pub here: Option<PlainValue>,
    pub there: Option<PlainValue>,
    /// The value of the copy is an earlier version here.
    pub in_history: bool,
}

pub struct PlainValue {
    pub text: String,
    /// The hue of a colour, or the days since 1970 of a date
    pub number: Option<i64>,
    /// Only for a website
    pub with_subdomains: bool,
}

fn field_kind(field: &FieldName) -> FieldKind {
    match field {
        FieldName::Name => FieldKind::Name,
        FieldName::Account => FieldKind::Account,
        FieldName::Icon => FieldKind::Icon,
        FieldName::IconHue => FieldKind::Colour,
        FieldName::TokenExpiry => FieldKind::ExpiryDate,
        FieldName::Website(_) => FieldKind::Website,
        FieldName::UsedRecoveryCodes => FieldKind::UsedRecoveryCodes,
        FieldName::Secret(HistoryField::Notes) => FieldKind::Notes,
        FieldName::Secret(HistoryField::Otp) => FieldKind::SetupKey,
        FieldName::Secret(HistoryField::Password) => FieldKind::Password,
        FieldName::Secret(HistoryField::Token) => FieldKind::Token,
        FieldName::Secret(HistoryField::SitePasskey) => FieldKind::Passkey,
        FieldName::Secret(HistoryField::SiteRecoveryCodes) => FieldKind::RecoveryCodes,
    }
}

fn plain(entry: &EntrySummary, field: &FieldName) -> Option<PlainValue> {
    let value = |text: &str| PlainValue {
        text: text.to_owned(),
        number: None,
        with_subdomains: false,
    };
    let text = |text: &str| (!text.is_empty()).then(|| value(text));
    let number = |number| PlainValue {
        number: Some(number),
        ..value("")
    };
    match field {
        FieldName::Name => text(&entry.name),
        FieldName::Account => text(entry.account.as_deref()?),
        FieldName::Icon => text(entry.icon.as_deref()?),
        FieldName::IconHue => entry.icon_hue.map(|hue| number(hue.into())),
        FieldName::TokenExpiry => i64::try_from(entry.token_expiry?).ok().map(number),
        FieldName::Website(address) => {
            let mut websites = entry.websites.iter();
            let (address, subdomains) = websites.find(|(found, _)| **found == **address)?;
            Some(PlainValue {
                with_subdomains: *subdomains,
                ..value(address.trim_start_matches("https://"))
            })
        }
        // Nobody ever sees the key itself.
        FieldName::Secret(HistoryField::SitePasskey) => {
            text(&entry.site_passkey.as_ref()?.user_name)
        }
        FieldName::Secret(_) | FieldName::UsedRecoveryCodes => None,
    }
}

fn difference(
    difference: &y3p_core::Difference,
    now: Option<&EntrySummary>,
    needs_newer_version: bool,
) -> Difference {
    let there = &difference.there;
    let shown = now.unwrap_or(there);
    let fields = difference.fields.iter().enumerate();
    let number = |place: usize, kind: FieldKind| {
        let same = { fields.clone() }.filter(|(_, other)| field_kind(&other.field) == kind);
        let before = same.clone().filter(|(other, _)| *other <= place).count();
        (same.count() > 1).then(|| i64::try_from(before).unwrap_or(0))
    };
    let field = |(place, different): (usize, &y3p_core::DifferentField)| {
        let field = field_kind(&different.field);
        DifferentField {
            field,
            number: number(place, field),
            here: now.and_then(|now| plain(now, &different.field)),
            there: plain(there, &different.field),
            in_history: different.in_history.is_some(),
        }
    };
    let is_usual =
        |entry: &EntrySummary| (1..=3).contains(&entry.kind) && !entry.has_unknown_fields;
    Difference {
        entry: write_id(&difference.id.0),
        kind: Kind::of(shown.kind),
        name: shown.name.to_string(),
        account: shown.account.as_deref().cloned(),
        is_locked: shown.locked,
        here: match difference.here {
            Here::Live => Place::Live,
            Here::InTrash => Place::InTrash,
            Here::Erased => Place::Erased,
            Here::Missing => Place::Missing,
        },
        trashed_ms: there.in_trash.map(u64::cast_signed),
        can_take: difference.can_take && !needs_newer_version,
        is_damaged: !difference.can_take
            && !needs_newer_version
            && is_usual(there)
            && now.is_none_or(|now| is_usual(now) && now.kind == there.kind),
        has_conflict: !there.conflicts.is_empty(),
        fields: fields.clone().map(field).collect(),
    }
}

/// `Locked` if an entry has the extra lock: then once more with the password.
pub fn compare_copy(
    vault: String,
    copy: i64,
    password: Option<String>,
) -> Result<Comparison, Problem> {
    compare(&vault, &Source::Copy(CopyId(copy)), password.as_deref())
}

/// The same with a backup of this vault.
pub fn compare_backup(
    vault: String,
    backup: Vec<u8>,
    password: Option<String>,
) -> Result<Comparison, Problem> {
    compare(&vault, &Source::Backup(&backup), password.as_deref())
}

fn compare(
    vault: &str,
    source: &Source<'_>,
    password: Option<&str>,
) -> Result<Comparison, Problem> {
    let id = vault_id(vault)?;
    state::compare(id, source, password)?;
    let now = state::read(id, |vault, _| Ok(vault.list()))?;
    state::with_compared(|_, compared| {
        let copy = compared.copy();
        let needs_newer_version = copy.needs_newer_version();
        let differences = compared.differences().iter();
        let differences = differences.map(|found| {
            let now = now.iter().find(|entry| entry.id == found.id);
            difference(found, now, needs_newer_version)
        });
        Ok(Comparison {
            at_ms: copy.date_ms().map(u64::cast_signed),
            needs_newer_version,
            has_unknown: copy.has_unknown_outside_entries(),
            differences: differences.collect(),
        })
    })
}

/// A secret of a difference, for who wants to see it. `field`: its place in the list.
pub struct Revealed {
    /// Empty if there is none
    pub text: String,
    /// Of a setup key
    pub settings: Option<CodeSettings>,
}

pub struct CodeSettings {
    pub algorithm: String,
    pub digits: i64,
    pub seconds: i64,
}

pub fn reveal_difference(entry: String, field: i64, there: bool) -> Result<Revealed, Problem> {
    let entry = entry_id(&entry)?;
    let field = usize::try_from(field).map_err(|_| Problem::NotFound)?;
    let found = state::with_compared(|client, compared| {
        Ok(if there {
            Some(compared.there(entry, field)?)
        } else {
            client.here(compared, entry, field)?
        })
    })?;
    let settings = |version: &RevealedVersion| {
        let (algorithm, digits, period) = version.otp?;
        Some(CodeSettings {
            algorithm: match algorithm {
                Algorithm::Sha1 => "SHA-1",
                Algorithm::Sha256 => "SHA-256",
                Algorithm::Sha512 => "SHA-512",
            }
            .to_owned(),
            digits: digits.into(),
            seconds: period.into(),
        })
    };
    Ok(Revealed {
        settings: found.as_ref().and_then(settings),
        text: found.map_or_else(String::new, |version| version.value.to_string()),
    })
}

pub struct Pick {
    pub entry: String,
    /// The places of its fields, or nothing for the whole entry
    pub fields: Option<Vec<i64>>,
}

/// `Changed` if the vault was changed since the comparison: then compare again. Gives how many earlier copies
/// still have a secret without the extra lock.
pub fn bring_back(picks: Vec<Pick>) -> Result<i64, Problem> {
    let pick = |pick: &Pick| {
        let place = |place: &i64| usize::try_from(*place).map_err(|_| Problem::NotFound);
        let fields = pick.fields.as_ref();
        let fields = fields.map(|fields| fields.iter().map(place).collect::<Result<_, _>>());
        Ok(Picked {
            entry: entry_id(&pick.entry)?,
            fields: fields.transpose()?,
        })
    };
    let picks: Vec<_> = picks.iter().map(pick).collect::<Result<_, Problem>>()?;
    Ok(i64::try_from(state::bring_back(&picks)?).unwrap_or(i64::MAX))
}

pub fn close_comparison() {
    state::close_comparison();
}

/// The two states of a vault, after the user has opened them.
pub struct States {
    /// Nothing if it cannot be read
    pub here: Option<StateView>,
    pub copy: Option<StateView>,
}

pub struct StateView {
    pub codes: i64,
    pub passwords: i64,
    pub tokens: i64,
    /// The names of some entries that the other state does not have, or not so
    pub only_here: Vec<String>,
    /// How many there are
    pub only_here_count: i64,
}

fn view(state: &OpenState) -> StateView {
    let list = state.new.vault.list();
    let count = |kind| {
        let of_kind =
            { list.iter() }.filter(|entry| entry.kind == kind && entry.in_trash.is_none());
        i64::try_from(of_kind.count()).unwrap_or(0)
    };
    let names = state.only_here.iter().take(MOST_NAMES);
    StateView {
        codes: count(1),
        passwords: count(2),
        tokens: count(3),
        only_here: names.map(|name| name.to_string()).collect(),
        only_here_count: i64::try_from(state.only_here.len()).unwrap_or(0),
    }
}

/// Opens both with the password or the kit of one of them. They are open until the next lock.
pub fn open_states(vault: String, kit: Option<String>, password: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    match kit {
        Some(kit) => with_kit(&kit, &password, |typed| state::open_both(id, typed)),
        None => state::open_both(id, Typed::Password(&password)),
    }
}

/// Nothing while they are locked.
pub fn states(vault: String) -> Result<Option<States>, Problem> {
    state::with_both(vault_id(&vault)?, |both| States {
        here: both.here.as_ref().map(view),
        copy: both.copy.as_ref().map(view),
    })
}

/// Goes on with the second copy, or with what the database has. The other one becomes an earlier copy.
pub fn take_state(vault: String, takes_copy: bool) -> Result<(), Problem> {
    state::take_state(vault_id(&vault)?, takes_copy)
}

/// What is left if the database is damaged or gone.
pub struct Damage {
    /// Otherwise there can have been more vaults.
    pub is_list_whole: bool,
    pub vaults: Vec<DamagedVault>,
}

pub struct DamagedVault {
    pub number: Option<i64>,
    pub name: Option<String>,
    /// From when the state is that is left. Nothing if none is.
    pub saved_ms: Option<i64>,
    /// Something newer is lost.
    pub lacks_last: bool,
    /// An old password or kit that still opened it will not any more.
    pub loses_old_access: bool,
}

/// `HasDatabase` if nothing is wrong any more.
pub fn damage() -> Result<Damage, Problem> {
    let found = state::damage()?;
    let vault = |vault: y3p_client::DamagedVault| {
        let (saved, lacks_last) = match vault.fate {
            Fate::Kept { saved_at_ms } => (Some(saved_at_ms), false),
            Fate::LacksLast { saved_at_ms } => (Some(saved_at_ms), true),
            Fate::Lost => (None, false),
        };
        DamagedVault {
            number: vault.number,
            name: vault.name,
            saved_ms: saved.map(u64::cast_signed),
            lacks_last,
            loses_old_access: vault.loses_old_access,
        }
    };
    Ok(Damage {
        is_list_whole: found.is_list_whole,
        vaults: found.vaults.into_iter().map(vault).collect(),
    })
}

/// Puts the damaged file aside and makes a new one. Deletes nothing.
pub fn replace_database() -> Result<(), Problem> {
    state::replace_database()
}

/// A file that was put aside.
pub struct DamagedFile {
    /// It was the second copy.
    pub is_copy: bool,
    pub number: u32,
    pub bytes: i64,
    pub changed_ms: i64,
}

pub fn damaged_files() -> Result<Vec<DamagedFile>, Problem> {
    let all = state::damaged_files()?.into_iter();
    let file = |file: y3p_client::DamagedFile| DamagedFile {
        is_copy: file.is_copy,
        number: file.number,
        bytes: i64::try_from(file.bytes).unwrap_or(i64::MAX),
        changed_ms: file.changed_at_ms.cast_signed(),
    };
    Ok(all.map(file).collect())
}

/// For good.
pub fn delete_damaged_file(is_copy: bool, number: u32) -> Result<(), Problem> {
    state::delete_damaged_file(is_copy, number)
}

/// The user types the new password or kit. After that, the old one opens nothing on this device.
pub fn confirm_access(vault: String, kit: Option<String>, password: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    match kit {
        Some(kit) => with_kit(&kit, &password, |typed| state::confirm_access(id, typed)),
        None => state::confirm_access(id, Typed::Password(&password)),
    }
}
