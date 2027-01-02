//! The entries of an open vault, and the forms that change them.

use flutter_rust_bridge::frb;
use y3p_client::{Form, Start, Values, saved_secret};
use y3p_core::{Algorithm, EntryType, Env};
use zeroize::Zeroizing;

use crate::Problem;
use crate::state::{self, draft_id, entry_id, read_id, vault_id, write_id};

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
    /// The name of a symbol, or what stands in its place. Nothing: the first letter of the name
    pub icon: Option<String>,
    /// 0 to 359. Nothing: grey
    pub hue: Option<u16>,
    /// The last day of a token, counted since 1970
    pub expires_on: Option<i64>,
    pub websites: Vec<Website>,
    pub has_code: bool,
    pub has_password: bool,
    pub has_recovery_codes: bool,
    pub has_conflicts: bool,
    pub partly_locked: bool,
    pub changed_ms: Option<i64>,
    /// The name of the device that changed it last
    pub changed_on: Option<String>,
    pub in_trash: bool,
    /// Its secrets have the extra lock.
    pub is_locked: bool,
    pub site_passkey: Option<SitePasskey>,
}

pub struct SitePasskey {
    pub rp_id: String,
    pub user_name: String,
    pub display_name: String,
    pub created_ms: i64,
    pub is_unknown: bool,
}

pub struct Code {
    pub digits: String,
    /// When the next one comes, in milliseconds since 1970.
    pub end_ms: i64,
    /// In seconds.
    pub period: u16,
}

pub fn entries(vault: String) -> Result<Vec<Entry>, Problem> {
    let (list, devices) = state::read(vault_id(&vault)?, |vault, _| {
        Ok((vault.list(), vault.devices()))
    })?;
    let name_of = |id| {
        let device = devices.iter().find(|device| device.id == id)?;
        Some(device.name.to_string()).filter(|name| !name.is_empty())
    };
    let entry = |entry: &y3p_core::EntrySummary| Entry {
        id: write_id(&entry.id.0),
        kind: Kind::of(entry.kind),
        name: entry.name.to_string(),
        account: entry.account.as_deref().cloned(),
        icon: entry.icon.as_deref().cloned(),
        hue: entry.icon_hue,
        expires_on: entry.token_expiry.map(u64::cast_signed),
        websites: entry.websites.iter().map(Website::of).collect(),
        has_code: entry.has_code,
        has_password: entry.has_password,
        has_recovery_codes: entry.has_recovery_codes,
        has_conflicts: !entry.conflicts.is_empty(),
        partly_locked: entry.partly_locked,
        changed_ms: entry.last_change.map(|(at, _)| at.cast_signed()),
        changed_on: entry.last_change.and_then(|(_, device)| name_of(device)),
        in_trash: entry.in_trash.is_some(),
        is_locked: entry.locked,
        site_passkey: entry.site_passkey.as_ref().map(|info| SitePasskey {
            rp_id: info.rp_id.clone(),
            user_name: info.user_name.to_string(),
            display_name: info.display_name.to_string(),
            created_ms: info.created_ms.cast_signed(),
            is_unknown: info.algorithm != 1,
        }),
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

/// What a form holds: `y3p_client::Values`. Nothing in a secret: nobody has touched it, and it stays.
pub struct EntryValues {
    pub name: String,
    pub account: String,
    /// The setup key, the password or the token
    pub secret: Option<String>,
    pub hash: Hash,
    pub digits: u8,
    pub period: u16,
    pub websites: Vec<Website>,
    pub expires_on: Option<i64>,
    pub icon: Option<String>,
    pub hue: Option<u16>,
    pub notes: Option<String>,
    /// Those of the website, one per line
    pub recovery_codes: Option<String>,
}

pub struct Website {
    /// Such as `https://example.com`
    pub address: String,
    pub subdomains: bool,
}

impl Website {
    fn of((address, subdomains): &(Zeroizing<String>, bool)) -> Self {
        Self {
            address: address.to_string(),
            subdomains: *subdomains,
        }
    }
}

/// See `y3p_client::Form`.
pub struct EntryForm {
    pub kind: Kind,
    /// Nothing for a new one
    pub entry: Option<String>,
    pub values: EntryValues,
    /// For `keep_form`, as it is. What the form began with, without secrets
    pub start: Vec<u8>,
}

impl EntryValues {
    fn of(values: Values) -> Self {
        let text = |text: Option<Zeroizing<String>>| text.as_deref().cloned();
        Self {
            name: values.name.to_string(),
            account: values.account.to_string(),
            secret: text(values.secret),
            hash: match values.algorithm {
                Algorithm::Sha1 => Hash::Sha1,
                Algorithm::Sha256 => Hash::Sha256,
                Algorithm::Sha512 => Hash::Sha512,
            },
            digits: values.digits,
            period: values.period,
            websites: values.websites.iter().map(Website::of).collect(),
            expires_on: values.expires_on.map(u64::cast_signed),
            icon: text(values.icon),
            hue: values.hue,
            notes: text(values.notes),
            recovery_codes: text(values.recovery_codes),
        }
    }

    fn into_values(self) -> Values {
        let websites = self.websites.into_iter();
        let websites = websites.map(|website| (website.address.into(), website.subdomains));
        Values {
            name: self.name.into(),
            account: self.account.into(),
            secret: self.secret.map(Into::into),
            algorithm: match self.hash {
                Hash::Sha1 => Algorithm::Sha1,
                Hash::Sha256 => Algorithm::Sha256,
                Hash::Sha512 => Algorithm::Sha512,
            },
            digits: self.digits,
            period: self.period,
            websites: websites.collect(),
            expires_on: self.expires_on.map(i64::cast_unsigned),
            icon: self.icon.map(Into::into),
            hue: self.hue,
            notes: self.notes.map(Into::into),
            recovery_codes: self.recovery_codes.map(Into::into),
        }
    }
}

impl EntryForm {
    fn of(form: Form) -> Result<Self, Problem> {
        Ok(Self {
            kind: kind_of(form.kind),
            entry: form.entry.map(|id| write_id(&id.0)),
            start: form.start.write()?,
            values: EntryValues::of(form.values),
        })
    }

    fn into_form(self) -> Result<Form, Problem> {
        Ok(Form {
            kind: match self.kind {
                Kind::Code => EntryType::Code,
                Kind::Password => EntryType::Password,
                Kind::Token => EntryType::Token,
                Kind::Unknown => return Err(Problem::NeedsNewerVersion),
            },
            entry: self.entry.as_deref().map(entry_id).transpose()?,
            start: Start::read(&self.start)?,
            values: self.values.into_values(),
        })
    }
}

fn kind_of(kind: EntryType) -> Kind {
    match kind {
        EntryType::Code => Kind::Code,
        EntryType::Password => Kind::Password,
        EntryType::Token => Kind::Token,
    }
}

pub fn new_form(kind: Kind) -> Result<EntryForm, Problem> {
    EntryForm::of(Form::new(match kind {
        Kind::Password => EntryType::Password,
        Kind::Token => EntryType::Token,
        Kind::Code | Kind::Unknown => EntryType::Code,
    }))
}

/// For an entry that exists. Without its secrets
pub fn entry_form(vault: String, entry: String) -> Result<EntryForm, Problem> {
    let entry = entry_id(&entry)?;
    EntryForm::of(state::read(vault_id(&vault)?, |vault, _| {
        Form::of(vault, entry)
    })?)
}

/// See `y3p_client::LinkProblem`.
pub enum LinkProblem {
    NoLink,
    RecoveryKit,
    Export,
    Unsupported,
}

/// For a new entry with what a setup link says. Whoever scanned it keeps the form before they show it.
pub fn link_form(link: String) -> Result<EntryForm, LinkProblem> {
    let form = y3p_client::read_setup_link(&link).map_err(|problem| match problem {
        y3p_client::LinkProblem::NoLink => LinkProblem::NoLink,
        y3p_client::LinkProblem::RecoveryKit => LinkProblem::RecoveryKit,
        y3p_client::LinkProblem::Export => LinkProblem::Export,
        y3p_client::LinkProblem::Unsupported => LinkProblem::Unsupported,
    })?;
    EntryForm::of(form).map_err(|_| LinkProblem::NoLink)
}

/// The colour that a new entry gets from its name
#[frb(sync)]
pub fn hue_of(name: String) -> u16 {
    y3p_client::hue_of(&name)
}

/// A field of a form
pub enum FormField {
    Name,
    Account,
    Secret,
    Hash,
    Digits,
    Period,
    Websites,
    ExpiresOn,
    Icon,
    Hue,
    Notes,
    RecoveryCodes,
}

impl FormField {
    fn of(field: y3p_client::FormField) -> Self {
        use y3p_client::FormField;
        match field {
            FormField::Name => Self::Name,
            FormField::Account => Self::Account,
            FormField::Secret => Self::Secret,
            FormField::Algorithm => Self::Hash,
            FormField::Digits => Self::Digits,
            FormField::Period => Self::Period,
            FormField::Websites => Self::Websites,
            FormField::ExpiresOn => Self::ExpiresOn,
            FormField::Icon => Self::Icon,
            FormField::Hue => Self::Hue,
            FormField::Notes => Self::Notes,
            FormField::RecoveryCodes => Self::RecoveryCodes,
        }
    }
}

/// A secret of an entry, once the user wants to see it. Empty if there is none
pub fn entry_secret(vault: String, entry: String, what: FormField) -> Result<String, Problem> {
    let entry = entry_id(&entry)?;
    let field = match what {
        FormField::Secret => y3p_client::FormField::Secret,
        FormField::Notes => y3p_client::FormField::Notes,
        FormField::RecoveryCodes => y3p_client::FormField::RecoveryCodes,
        _ => return Err(Problem::NotAllowedForType),
    };
    let secret = state::read(vault_id(&vault)?, |vault, _| {
        saved_secret(vault, entry, field)
    })?;
    Ok(secret.to_string())
}

/// For signing in to a website without the second step
pub struct RecoveryCode {
    pub id: String,
    pub text: String,
    pub used: bool,
}

pub fn recovery_codes(vault: String, entry: String) -> Result<Vec<RecoveryCode>, Problem> {
    let entry = entry_id(&entry)?;
    let codes = state::read(vault_id(&vault)?, |vault, _| {
        y3p_client::recovery_codes(vault, entry)
    })?;
    let code = |code: &y3p_core::SiteRecoveryCode| RecoveryCode {
        id: write_id(&code.id),
        text: code.text.to_string(),
        used: code.used,
    };
    Ok(codes.iter().map(code).collect())
}

/// `NotFound` if somebody changed the codes meanwhile.
pub fn mark_recovery_code(
    vault: String,
    entry: String,
    code: String,
    used: bool,
) -> Result<(), Problem> {
    let (entry, code) = (entry_id(&entry)?, read_id(&code)?);
    state::change(vault_id(&vault)?, None, |vault, env| {
        y3p_client::mark_recovery_code(vault, env, entry, code, used)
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

/// A form that is not saved
pub struct Draft {
    pub id: String,
    pub saved_ms: i64,
    /// Nothing if nobody can read it
    pub kind: Option<Kind>,
    pub name: String,
    pub is_new: bool,
}

/// The newest first
pub fn drafts(vault: String) -> Result<Vec<Draft>, Problem> {
    let id = vault_id(&vault)?;
    let all = state::with_drafts(|client| Ok(client.form_drafts(id)?))?;
    let draft = |draft: &y3p_client::FormDraft| {
        let form = draft.form.as_ref();
        Draft {
            id: write_id(&draft.id.0),
            saved_ms: draft.saved_at_ms.cast_signed(),
            kind: form.map(|form| kind_of(form.kind)),
            name: form.map_or_else(String::new, |form| form.values.name.to_string()),
            is_new: form.is_some_and(|form| form.entry.is_none()),
        }
    };
    Ok(all.iter().map(draft).collect())
}

pub struct DraftForm {
    pub form: EntryForm,
    /// A password was copied from it, and whether that is the one in it now
    pub has_copied: bool,
    pub is_copied: bool,
}

pub fn draft_form(vault: String, draft: String) -> Result<DraftForm, Problem> {
    let (id, draft) = (vault_id(&vault)?, draft_id(&draft)?);
    let (form, copied) = state::with_drafts(|client| Ok(client.form_draft(id, draft)?))?;
    Ok(DraftForm {
        has_copied: !copied.is_empty(),
        is_copied: copied
            .last()
            .is_some_and(|last| form.values.secret.as_ref() == Some(last)),
        form: EntryForm::of(form)?,
    })
}

/// Keeps what is in a form, and gives the id of its draft. Before anything is shown that was made or scanned, and
/// before the form is saved. `NoDraft` once it is saved or dropped.
pub fn keep_form(vault: String, draft: Option<String>, form: EntryForm) -> Result<String, Problem> {
    let id = vault_id(&vault)?;
    let draft = draft.as_deref().map(draft_id).transpose()?;
    let form = form.into_form()?;
    let draft = state::with_drafts(|client| Ok(client.keep_form(id, draft, &form)?))?;
    Ok(write_id(&draft.0))
}

/// The form goes on in another open vault. Gives the id of its draft there.
pub fn move_draft(vault: String, draft: String, to: String) -> Result<String, Problem> {
    let (id, draft, to) = (vault_id(&vault)?, draft_id(&draft)?, vault_id(&to)?);
    let moved = state::with_drafts(|client| Ok(client.move_draft(id, draft, to)?))?;
    Ok(write_id(&moved.0))
}

pub fn drop_draft(vault: String, draft: String) -> Result<(), Problem> {
    let (id, draft) = (vault_id(&vault)?, draft_id(&draft)?);
    state::with_drafts(|client| Ok(client.drop_draft(id, draft)?))
}

/// What the user chose after `InTrash` or `Erased`
pub enum IfGone {
    Restore,
    SaveAsNew,
}

/// Only after `Saved`, something has changed.
pub enum Outcome {
    Saved,
    /// Also elsewhere: then the user chooses.
    Changed,
    InTrash,
    Erased,
    NoSecret,
    NoSetupKey,
}

pub struct FormAnswer {
    pub outcome: Outcome,
    /// What was changed twice
    pub fields: Vec<FormField>,
    /// The entry as it is now, without secrets
    pub theirs: Option<EntryValues>,
    /// To save next, once `theirs` are in it where the user wants that: see `y3p_client::FormAnswer`.
    pub form: Option<EntryForm>,
}

/// Saves what is in a draft, which goes in the same step. `NoDraft` if this was saved already.
pub fn save_form(
    vault: String,
    draft: String,
    gone: Option<IfGone>,
) -> Result<FormAnswer, Problem> {
    let gone = gone.map(|gone| match gone {
        IfGone::Restore => y3p_client::IfGone::Restore,
        IfGone::SaveAsNew => y3p_client::IfGone::SaveAsNew,
    });
    let answer = |outcome| FormAnswer {
        outcome,
        fields: Vec::new(),
        theirs: None,
        form: None,
    };
    let v_id = vault_id(&vault)?;
    let d_id = draft_id(&draft)?;
    let edited_secret = state::with_drafts(|client| {
        let Ok((form, _)) = client.form_draft(v_id, d_id) else {
            return Ok(None);
        };
        Ok(form
            .entry
            .filter(|_| form.values.secret.as_ref().is_some_and(|s| !s.is_empty())))
    })
    .ok()
    .flatten();
    Ok(match state::save_form(v_id, d_id, gone)? {
        y3p_client::FormAnswer::Saved(_) => {
            if let Some(entry) = edited_secret {
                super::fresh::auto_tick(v_id, entry);
            }
            answer(Outcome::Saved)
        }
        y3p_client::FormAnswer::ChangedElsewhere {
            fields,
            theirs,
            form,
        } => FormAnswer {
            outcome: Outcome::Changed,
            fields: fields.into_iter().map(FormField::of).collect(),
            theirs: Some(EntryValues::of(*theirs)),
            form: Some(EntryForm::of(*form)?),
        },
        y3p_client::FormAnswer::Gone { in_trash: true } => answer(Outcome::InTrash),
        y3p_client::FormAnswer::Gone { in_trash: false } => answer(Outcome::Erased),
        y3p_client::FormAnswer::NoSecret => answer(Outcome::NoSecret),
        y3p_client::FormAnswer::NoSetupKey => answer(Outcome::NoSetupKey),
    })
}

#[derive(Clone, Copy)]
pub enum VersionField {
    Password,
    Token,
    Otp,
    Notes,
    RecoveryCodes,
}

impl VersionField {
    fn history(self) -> y3p_core::HistoryField {
        use y3p_core::HistoryField;
        match self {
            Self::Password => HistoryField::Password,
            Self::Token => HistoryField::Token,
            Self::Otp => HistoryField::Otp,
            Self::Notes => HistoryField::Notes,
            Self::RecoveryCodes => HistoryField::SiteRecoveryCodes,
        }
    }
}

pub struct Version {
    pub id: String,
    pub date_ms: i64,
    pub current: bool,
    pub conflicting: bool,
    pub locked: bool,
    pub unreadable: bool,
}

fn version_id(version: &y3p_core::RevealedVersion) -> String {
    let stamp = version.stamp;
    format!("{}-{}", stamp.tick, u64::from_be_bytes(stamp.device.0))
}

/// The list never carries the secrets.
pub fn versions(
    vault: String,
    entry: String,
    field: VersionField,
) -> Result<Vec<Version>, Problem> {
    let entry = entry_id(&entry)?;
    let all = state::read(vault_id(&vault)?, |vault, _| {
        vault.reveal(entry, field.history())
    })?;
    Ok(all
        .iter()
        .map(|version| Version {
            id: version_id(version),
            date_ms: (version.stamp.tick >> 16).cast_signed(),
            current: version.current,
            conflicting: version.conflicting,
            locked: version.locked,
            unreadable: version.unreadable,
        })
        .collect())
}

pub struct VersionValue {
    pub text: String,
    pub hash: Option<Hash>,
    pub digits: Option<u8>,
    pub period: Option<u16>,
}

pub fn version_value(
    vault: String,
    entry: String,
    field: VersionField,
    version: String,
    password: Option<String>,
) -> Result<VersionValue, Problem> {
    let (id, entry) = (vault_id(&vault)?, entry_id(&entry)?);
    let key = password
        .map(|password| state::entry_key(id, entry, &password))
        .transpose()?;
    let all = state::read(id, |vault, _| match key {
        Some(key) => vault.reveal_locked(&key, field.history()),
        None => vault.reveal(entry, field.history()),
    })?;
    let found = all
        .iter()
        .find(|item| version_id(item) == version)
        .ok_or(Problem::NotFound)?;
    if found.locked {
        return Err(Problem::Locked);
    }
    if found.unreadable {
        return Err(Problem::Damaged);
    }
    Ok(VersionValue {
        text: found.value.to_string(),
        hash: found.otp.map(|(hash, _, _)| match hash {
            Algorithm::Sha1 => Hash::Sha1,
            Algorithm::Sha256 => Hash::Sha256,
            Algorithm::Sha512 => Hash::Sha512,
        }),
        digits: found.otp.map(|(_, digits, _)| digits),
        period: found.otp.map(|(_, _, period)| period),
    })
}

/// Refuse a stale choice, especially before clearing earlier versions.
pub fn change_versions(
    vault: String,
    entry: String,
    field: VersionField,
    seen: Vec<String>,
    pick: Option<String>,
) -> Result<(), Problem> {
    let entry = entry_id(&entry)?;
    let field = field.history();
    state::change(vault_id(&vault)?, None, |vault, env| {
        let all = vault.reveal(entry, field)?;
        if all.iter().map(version_id).ne(seen) {
            return Err(y3p_core::Error::NotFound);
        }
        if let Some(pick) = pick {
            let chosen = all
                .iter()
                .find(|item| version_id(item) == pick)
                .ok_or(y3p_core::Error::NotFound)?;
            vault.choose_version(env, entry, field, chosen.stamp)
        } else {
            vault.clear_history(env, entry, field)
        }
    })
}

pub struct Moved {
    pub trashed: bool,
    pub conflicts: bool,
}

pub fn move_entry(vault: String, entry: String, to: String) -> Result<Moved, Problem> {
    let (trashed, conflicts) =
        state::move_entry(vault_id(&vault)?, entry_id(&entry)?, vault_id(&to)?)?;
    Ok(Moved { trashed, conflicts })
}

#[frb(sync)]
pub fn website_address(text: String) -> Option<String> {
    y3p_client::website_address(&text)
}

#[frb(sync)]
pub fn can_cover_subdomains(address: String) -> bool {
    y3p_client::can_cover_subdomains(&address)
}
