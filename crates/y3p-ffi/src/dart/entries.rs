//! The entries of an open vault, and the forms that change them.

use y3p_client::Form;
use y3p_core::{Algorithm, EntryType, Env};
use zeroize::Zeroizing;

use crate::Problem;
use crate::state::{self, draft_id, entry_id, vault_id, write_id};

/// What an entry is for.
pub enum Kind {
    Code,
    Password,
    Token,
    /// Of a later version
    Unknown,
}

impl Kind {
    pub(super) fn of(number: u64) -> Self {
        match number {
            1 => Self::Code,
            2 => Self::Password,
            3 => Self::Token,
            _ => Self::Unknown,
        }
    }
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

pub fn entries(vault: String) -> Result<Vec<Entry>, Problem> {
    let list = state::read(vault_id(&vault)?, |vault, _| Ok(vault.list()))?;
    let entry = |entry: &y3p_core::EntrySummary| Entry {
        id: write_id(&entry.id.0),
        kind: Kind::of(entry.kind),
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
