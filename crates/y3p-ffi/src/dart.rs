//! What the screens ask for. A generator reads this file and writes the Dart side of it.

use flutter_rust_bridge::frb;
use y3p_client::{Form, System, suggest_password, suggest_words};
use y3p_core::{Algorithm, EntryType, Env, KitKind, draw_kit, read_kit, write_kit};
use zeroize::Zeroizing;

pub use crate::Problem;
use crate::frb_generated::StreamSink;
use crate::state::{self, draft_id, entry_id, vault_id, write_id};

pub struct VaultState {
    pub id: String,
    pub is_open: bool,
}

/// What an entry is for.
pub enum Kind {
    Code,
    Password,
    Token,
    /// Of a later version
    Unknown,
}

/// An entry in the list. It has no secrets.
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub account: Option<String>,
    /// Without `https://`
    pub websites: Vec<String>,
    pub has_code: bool,
    pub has_password: bool,
    pub in_trash: bool,
    /// Its secrets have the extra lock.
    pub is_locked: bool,
}

pub struct Code {
    pub digits: String,
    /// When the next one comes, in milliseconds since 1970.
    pub end_ms: i64,
    /// In seconds.
    pub period: u16,
}

/// `folder` is where the database is. Comes before everything else, and may come again. What is wrong
/// with the database, [`vaults`] says.
pub fn start(folder: String) -> Result<(), Problem> {
    state::start(&folder)
}

/// Says each time that something was locked, opened or saved, here or by Kotlin.
#[frb(stream_dart_await)]
pub fn watch(changes: StreamSink<()>) {
    state::watch(std::sync::Arc::new(move || changes.add(()).is_ok()));
}

pub fn vaults() -> Result<Vec<VaultState>, Problem> {
    let vault = |(id, is_open): (y3p_core::VaultId, bool)| VaultState {
        id: write_id(&id.0),
        is_open,
    };
    Ok(state::vaults()?.into_iter().map(vault).collect())
}

/// Takes about a second.
pub fn unlock(vault: String, password: String) -> Result<(), Problem> {
    state::unlock(vault_id(&vault)?, &password)
}

pub fn lock() {
    state::lock();
}

pub enum PasswordStrength {
    /// Too short to be used.
    Refused,
    /// The user has to insist on it.
    Weak,
    Fine,
}

/// Of a new master password.
pub fn password_strength(password: String) -> PasswordStrength {
    match y3p_client::strength(&password) {
        y3p_client::Strength::Refused => PasswordStrength::Refused,
        y3p_client::Strength::Weak => PasswordStrength::Weak,
        y3p_client::Strength::Fine => PasswordStrength::Fine,
    }
}

/// 5 random words for a master password.
pub fn random_words() -> Result<String, Problem> {
    Ok(suggest_words(&mut System)?.to_string())
}

/// A password for a website.
pub fn random_password() -> Result<String, Problem> {
    Ok(suggest_password(&mut System)?.to_string())
}

/// Makes a vault, saves it and leaves it open. It has no kit yet. Gives its id, and takes about a second.
pub fn create(name: String, device_name: String, password: String) -> Result<String, Problem> {
    Ok(write_id(&state::create(&name, &device_name, &password)?.0))
}

/// A recovery kit. Nobody can show it again.
pub struct NewKit {
    pub id: String,
    pub is_strict: bool,
    /// 6 groups of 5 symbols, joined by `-`
    pub code: String,
    /// The same as a QR code, row by row. 1 is dark.
    pub squares: Vec<u8>,
    /// The squares on each side
    pub size: i64,
}

/// A new kit in place of the old one. Takes about a second.
pub fn make_kit(vault: String, password: String, is_strict: bool) -> Result<NewKit, Problem> {
    let kind = if is_strict {
        KitKind::Strict
    } else {
        KitKind::Normal
    };
    let new = state::make_kit(vault_id(&vault)?, &password, kind)?;
    let grid = draw_kit(&new.kit)?;
    Ok(NewKit {
        id: new.id.to_string(),
        is_strict,
        code: write_kit(&new.kit).to_string(),
        squares: grid.dark.iter().map(|dark| u8::from(*dark)).collect(),
        size: i64::try_from(grid.size).unwrap_or(0),
    })
}

/// The user has this kit.
pub fn confirm_kit(vault: String, kit: String) -> Result<(), Problem> {
    state::confirm_kit(vault_id(&vault)?, &kit)
}

/// How far a vault can come back if this device is gone.
pub struct Safety {
    pub vault_name: String,
    /// The id of the kit that works now
    pub kit: Option<String>,
    pub is_strict: bool,
    /// The user has said that they have it.
    pub has_kit: bool,
    /// When the last backup was written that this kit opens
    pub backup_ms: Option<i64>,
    /// How many entries or changes are not in it. `None` if nobody knows.
    pub missing: Option<i64>,
}

pub fn safety(vault: String) -> Result<Safety, Problem> {
    let id = vault_id(&vault)?;
    let name = state::read(id, |vault, _| Ok(vault.name()))?;
    let now = state::safety(id)?;
    let missing = now.backup.as_ref().and_then(|last| last.missing.as_ref());
    let missing = missing.map(|missing| missing.important.len().saturating_add(missing.others));
    Ok(Safety {
        vault_name: name.to_string(),
        is_strict: matches!(&now.kit, Some(kit) if kit.kind == KitKind::Strict),
        kit: now.kit.map(|kit| kit.id.to_string()),
        has_kit: now.has_kit,
        backup_ms: now.backup.map(|last| last.written_at_ms.cast_signed()),
        missing: missing.and_then(|missing| i64::try_from(missing).ok()),
    })
}

/// Begins a backup, once the user has chosen where. Gives the file to write.
pub fn start_backup(vault: String) -> Result<Vec<u8>, Problem> {
    state::start_backup(vault_id(&vault)?)
}

/// `read`: what the place of the backup gives now. Only then does it count.
pub fn finish_backup(vault: String, read: Vec<u8>) -> Result<(), Problem> {
    state::finish_backup(vault_id(&vault)?, &read)
}

/// What the user has to hear. Each is given once. See `y3p_client::Notes`.
pub struct Notes {
    pub second_copy_failed: bool,
    pub second_copy_damaged: bool,
    pub deleted_copies: i64,
    pub old_access_left: bool,
}

pub fn take_notes() -> Result<Notes, Problem> {
    let notes = state::take_notes()?;
    Ok(Notes {
        second_copy_failed: notes.second_copy_failed,
        second_copy_damaged: notes.second_copy_damaged,
        deleted_copies: i64::try_from(notes.deleted_copies).unwrap_or(i64::MAX),
        old_access_left: notes.old_access_left,
    })
}

pub struct Restored {
    pub vault: String,
    /// The devices that were removed, and count again. The user has to hear of it.
    pub came_back: Vec<String>,
}

/// `kit`: the code of the kit. `password` counts only for a strict one.
pub fn restore(
    backup: Vec<u8>,
    kit: String,
    password: String,
    device_name: String,
) -> Result<Restored, Problem> {
    let restored = state::restore(&backup, &read_kit(&kit)?, &password, &device_name)?;
    Ok(Restored {
        vault: write_id(&restored.vault.0),
        came_back: restored
            .came_back
            .iter()
            .map(|name| name.to_string())
            .collect(),
    })
}

pub fn entries(vault: String) -> Result<Vec<Entry>, Problem> {
    let list = state::read(vault_id(&vault)?, |vault, _| Ok(vault.list()))?;
    let entry = |entry: &y3p_core::EntrySummary| Entry {
        id: write_id(&entry.id.0),
        kind: match entry.kind {
            1 => Kind::Code,
            2 => Kind::Password,
            3 => Kind::Token,
            _ => Kind::Unknown,
        },
        name: entry.name.to_string(),
        account: entry.account.as_deref().cloned(),
        websites: entry
            .websites
            .iter()
            .map(|(address, _)| address.trim_start_matches("https://").to_owned())
            .collect(),
        has_code: entry.has_code,
        has_password: entry.has_password,
        in_trash: entry.in_trash.is_some(),
        is_locked: entry.locked,
    };
    Ok(list.iter().map(entry).collect())
}

/// The one-time code of now.
pub fn code(vault: String, entry: String) -> Result<Code, Problem> {
    let entry = entry_id(&entry)?;
    let (now, code) = state::read(vault_id(&vault)?, |vault, env| {
        // First: if a second begins in between, the end is too early and not too late.
        Ok((env.now_ms(), vault.code(env, entry)?))
    })?;
    let second = now.checked_div(1000).unwrap_or(0);
    let end = second.saturating_add(u64::from(code.valid_seconds));
    Ok(Code {
        digits: code.code.to_string(),
        end_ms: end.saturating_mul(1000).cast_signed(),
        period: code.period,
    })
}

pub enum Hash {
    Sha1,
    Sha256,
    Sha512,
}

/// What a form holds: `y3p_client::Form`.
pub struct EntryValues {
    pub kind: Kind,
    pub name: String,
    pub account: String,
    /// The setup key, the password or the token
    pub secret: String,
    pub hash: Hash,
    pub digits: u8,
    pub period: u16,
    pub websites: Vec<Website>,
    pub notes: String,
}

pub struct Website {
    /// Such as `https://example.com`
    pub address: String,
    pub subdomains: bool,
}

impl EntryValues {
    fn from_form(form: Form) -> Self {
        let website = |(address, subdomains): &(Zeroizing<String>, bool)| Website {
            address: address.to_string(),
            subdomains: *subdomains,
        };
        Self {
            kind: match form.kind {
                EntryType::Code => Kind::Code,
                EntryType::Password => Kind::Password,
                EntryType::Token => Kind::Token,
            },
            name: form.name.to_string(),
            account: form.account.to_string(),
            secret: form.secret.to_string(),
            hash: match form.algorithm {
                Algorithm::Sha1 => Hash::Sha1,
                Algorithm::Sha256 => Hash::Sha256,
                Algorithm::Sha512 => Hash::Sha512,
            },
            digits: form.digits,
            period: form.period,
            websites: form.websites.iter().map(website).collect(),
            notes: form.notes.to_string(),
        }
    }

    fn into_form(self) -> Result<Form, Problem> {
        let websites = self.websites.into_iter();
        Ok(Form {
            kind: match self.kind {
                Kind::Code => EntryType::Code,
                Kind::Password => EntryType::Password,
                Kind::Token => EntryType::Token,
                Kind::Unknown => return Err(Problem::NeedsNewerVersion),
            },
            name: self.name.into(),
            account: self.account.into(),
            secret: self.secret.into(),
            algorithm: match self.hash {
                Hash::Sha1 => Algorithm::Sha1,
                Hash::Sha256 => Algorithm::Sha256,
                Hash::Sha512 => Algorithm::Sha512,
            },
            digits: self.digits,
            period: self.period,
            websites: websites
                .map(|website| (website.address.into(), website.subdomains))
                .collect(),
            notes: self.notes.into(),
        })
    }
}

/// An entry with its secrets. Only once the user wants to see or change it.
pub fn entry_values(vault: String, entry: String) -> Result<EntryValues, Problem> {
    let entry = entry_id(&entry)?;
    let form = state::read(vault_id(&vault)?, |vault, _| Form::of(vault, entry))?;
    Ok(EntryValues::from_form(form))
}

/// Saves a form: as a new entry without `entry`. `before` is what the form began with. The draft goes in
/// the same step: `NoDraft` if this was saved already.
pub fn save_entry(
    vault: String,
    entry: Option<String>,
    draft: Option<String>,
    before: EntryValues,
    now: EntryValues,
) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    let entry = entry.as_deref().map(entry_id).transpose()?;
    let draft = draft.as_deref().map(draft_id).transpose()?;
    let now = now.into_form()?;
    let edits = now.edits_since(&before.into_form()?)?;
    state::change(id, draft, |vault, env| match entry {
        Some(_) if edits.is_empty() => Ok(()),
        Some(entry) => vault.edit(env, entry, edits),
        None => vault.add_entry(env, now.kind, edits).map(|_| ()),
    })
}

pub fn trash_entry(vault: String, entry: String) -> Result<(), Problem> {
    let entry = entry_id(&entry)?;
    state::change(vault_id(&vault)?, None, |vault, env| {
        vault.trash(env, entry)
    })
}

/// Takes it out of the trash.
pub fn put_back_entry(vault: String, entry: String) -> Result<(), Problem> {
    let entry = entry_id(&entry)?;
    state::change(vault_id(&vault)?, None, |vault, env| {
        vault.restore(env, entry)
    })
}

/// For good.
pub fn erase_entry(vault: String, entry: String) -> Result<(), Problem> {
    let entry = entry_id(&entry)?;
    state::change(vault_id(&vault)?, None, |vault, env| {
        vault.erase(env, entry)
    })
}

pub struct Draft {
    pub id: String,
    /// What the screens wrote. `None` if nobody can read it.
    pub contents: Option<String>,
}

pub fn drafts(vault: String) -> Result<Vec<Draft>, Problem> {
    let id = vault_id(&vault)?;
    let all = state::with_drafts(|client| Ok(client.drafts(id)?))?;
    let draft = |draft: &y3p_client::Draft| Draft {
        id: write_id(&draft.id.0),
        contents: draft
            .contents
            .as_ref()
            .and_then(|contents| std::str::from_utf8(contents).ok())
            .map(str::to_owned),
    };
    Ok(all.iter().map(draft).collect())
}

/// Keeps what is in a form. Before anything is shown that was made or scanned. Gives its id.
pub fn add_draft(vault: String, contents: String) -> Result<String, Problem> {
    let id = vault_id(&vault)?;
    let draft = state::with_drafts(|client| Ok(client.add_draft(id, contents.as_bytes())?))?;
    Ok(write_id(&draft.0))
}

/// `NoDraft` once the form is saved or dropped.
pub fn save_draft(vault: String, draft: String, contents: String) -> Result<(), Problem> {
    let (id, draft) = (vault_id(&vault)?, draft_id(&draft)?);
    state::with_drafts(|client| Ok(client.save_draft(id, draft, contents.as_bytes())?))
}

pub fn drop_draft(vault: String, draft: String) -> Result<(), Problem> {
    let (id, draft) = (vault_id(&vault)?, draft_id(&draft)?);
    state::with_drafts(|client| Ok(client.drop_draft(id, draft)?))
}
