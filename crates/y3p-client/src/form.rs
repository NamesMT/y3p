//! The forms for entries: what they begin with, their drafts, and saving them, by the rules of
//! `locals/app/src/vault/forms.ts`.

use y3p_core::cbor::{Value, decode, encode};
use y3p_core::{
    Algorithm, DeviceId, Edit, EntryId, EntrySummary, EntryType, Env, Error as CoreError,
    HistoryField, OtpSettings, Stamp, Vault, VaultId, read_setup_key,
};
use zeroize::Zeroizing;

use crate::recovery_codes::{codes_of, recovery_codes, tidy};
use crate::{Client, DraftId, Error};

#[cfg(test)]
mod tests;

type Text = Zeroizing<String>;

/// The values of an entry as text. A secret is `None` as long as nobody has touched it in the form: then the
/// saved one stays.
#[derive(Clone, PartialEq, Eq)]
pub struct Values {
    pub name: Text,
    pub account: Text,
    /// The setup key, the password or the token
    pub secret: Option<Text>,
    /// Of a code
    pub algorithm: Algorithm,
    pub digits: u8,
    pub period: u16,
    /// Each address, and whether its subdomains count too.
    pub websites: Vec<(Text, bool)>,
    /// Of a token, in days since 1970
    pub expires_on: Option<u64>,
    /// The name of a symbol, or a letter or two. `None` is the first letter of the name.
    pub icon: Option<Text>,
    /// 0 to 359. `None` is grey.
    pub hue: Option<u16>,
    pub notes: Option<Text>,
    /// Those of the website, one per line
    pub recovery_codes: Option<Text>,
}

/// A form for an entry, or for a new one.
#[derive(Clone, PartialEq, Eq)]
pub struct Form {
    pub kind: EntryType,
    pub entry: Option<EntryId>,
    pub values: Values,
    pub start: Start,
}

/// An entry as it was when its form was opened. Of its secrets, it only says which version was in use.
#[derive(Clone, PartialEq, Eq)]
pub struct Start {
    values: Values,
    seen: [Option<Stamp>; 3],
}

/// A field of a form, as the user chooses between two values of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormField {
    Name,
    Account,
    Secret,
    Algorithm,
    Digits,
    Period,
    Websites,
    ExpiresOn,
    Icon,
    Hue,
    Notes,
    RecoveryCodes,
}

/// What [`Client::save_form`] did. Only for `Saved`, something has changed, and the draft is gone.
pub enum FormAnswer {
    Saved(EntryId),
    /// These fields were changed in the form and elsewhere, so the user has to choose.
    ChangedElsewhere {
        fields: Vec<FormField>,
        /// As they are saved now. Without secrets: see [`saved_secret`]
        theirs: Box<Values>,
        /// The form with all values of the user, and what else was changed meanwhile. It can be saved once those
        /// that the user does not want are replaced by `theirs`: a secret by `None`.
        form: Box<Form>,
    },
    /// The entry was put in the trash or erased. The user can save it again with [`IfGone`].
    Gone {
        in_trash: bool,
    },
    NoSecret,
    NoSetupKey,
}

/// What the user chose after [`FormAnswer::Gone`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IfGone {
    Restore,
    SaveAsNew,
}

/// A form that is not saved.
pub struct FormDraft {
    pub id: DraftId,
    /// In milliseconds since 1970
    pub saved_at_ms: u64,
    /// `None` if it cannot be read. It stays, until the user drops it.
    pub form: Option<Form>,
    /// Passwords that were copied from it, the last one at the end. A website may have any of them.
    pub copied: Vec<Text>,
}

/// How many versions of a password the core keeps beside the one in use
const MOST_COPIED: usize = 10;

const SECRETS: [FormField; 3] = [
    FormField::Secret,
    FormField::Notes,
    FormField::RecoveryCodes,
];

const ALL: [FormField; 12] = [
    FormField::Name,
    FormField::Account,
    FormField::Secret,
    FormField::Algorithm,
    FormField::Digits,
    FormField::Period,
    FormField::Websites,
    FormField::ExpiresOn,
    FormField::Icon,
    FormField::Hue,
    FormField::Notes,
    FormField::RecoveryCodes,
];

impl FormField {
    fn history(self, kind: EntryType) -> HistoryField {
        match (self, kind) {
            (Self::Notes, _) => HistoryField::Notes,
            (Self::RecoveryCodes, _) => HistoryField::SiteRecoveryCodes,
            (_, EntryType::Code) => HistoryField::Otp,
            (_, EntryType::Password) => HistoryField::Password,
            (_, EntryType::Token) => HistoryField::Token,
        }
    }

    /// A secret that is not known is the same as no other one.
    fn is_same(self, one: &Values, other: &Values) -> bool {
        match self {
            Self::Name => one.name == other.name,
            Self::Account => one.account == other.account,
            Self::Algorithm => one.algorithm == other.algorithm,
            Self::Digits => one.digits == other.digits,
            Self::Period => one.period == other.period,
            Self::Websites => {
                // In any order
                let mut websites = one.websites.iter();
                one.websites.len() == other.websites.len()
                    && websites.all(|website| other.websites.contains(website))
            }
            Self::ExpiresOn => one.expires_on == other.expires_on,
            Self::Icon => one.icon == other.icon,
            Self::Hue => one.hue == other.hue,
            Self::Secret | Self::Notes | Self::RecoveryCodes => {
                let secret = self.secret(one);
                secret.is_some() && secret == self.secret(other)
            }
        }
    }

    fn secret(self, values: &Values) -> Option<&Text> {
        match self {
            Self::Secret => values.secret.as_ref(),
            Self::Notes => values.notes.as_ref(),
            Self::RecoveryCodes => values.recovery_codes.as_ref(),
            _ => None,
        }
    }

    fn take(self, to: &mut Values, from: &Values) {
        match self {
            Self::Name => to.name.clone_from(&from.name),
            Self::Account => to.account.clone_from(&from.account),
            Self::Secret => to.secret.clone_from(&from.secret),
            Self::Algorithm => to.algorithm = from.algorithm,
            Self::Digits => to.digits = from.digits,
            Self::Period => to.period = from.period,
            Self::Websites => to.websites.clone_from(&from.websites),
            Self::ExpiresOn => to.expires_on = from.expires_on,
            Self::Icon => to.icon.clone_from(&from.icon),
            Self::Hue => to.hue = from.hue,
            Self::Notes => to.notes.clone_from(&from.notes),
            Self::RecoveryCodes => to.recovery_codes.clone_from(&from.recovery_codes),
        }
    }
}

impl Values {
    fn new() -> Self {
        Self {
            name: Text::default(),
            account: Text::default(),
            secret: None,
            algorithm: Algorithm::Sha1,
            digits: 6,
            period: 30,
            websites: Vec::new(),
            expires_on: None,
            icon: None,
            hue: None,
            notes: None,
            recovery_codes: None,
        }
    }

    /// What is different from `then`. Without a value, the user has not touched a secret.
    fn changed_since<'a>(&'a self, then: &'a Self) -> impl Iterator<Item = FormField> + 'a {
        ALL.into_iter().filter(|field| {
            let is_touched = !SECRETS.contains(field) || field.secret(self).is_some();
            is_touched && !field.is_same(self, then)
        })
    }
}

impl Form {
    /// For a new entry.
    pub fn new(kind: EntryType) -> Self {
        Self {
            kind,
            entry: None,
            values: Values::new(),
            start: Start {
                values: Values::new(),
                seen: [None; 3],
            },
        }
    }

    /// For an entry as it is now. Without its secrets.
    ///
    /// # Errors
    ///
    /// `NotFound` if it is gone or in the trash, `Locked` if it has the extra lock, and
    /// `NeedsNewerVersion` if it is of a later type.
    pub fn of(vault: &Vault, id: EntryId) -> Result<Self, CoreError> {
        let entry = find(vault, id).filter(|entry| entry.in_trash.is_none());
        Self::read(vault, &entry.ok_or(CoreError::NotFound)?)
    }

    fn read(vault: &Vault, entry: &EntrySummary) -> Result<Self, CoreError> {
        let kind = kind_of(entry)?;
        let mut values = all_values(vault, entry)?;
        let mut seen = [None; 3];
        for (field, seen) in SECRETS.iter().zip(&mut seen) {
            let versions = vault.reveal(entry.id, field.history(kind))?;
            let current = versions.iter().find(|version| version.current);
            *seen = current.map(|version| version.stamp);
            field.take(&mut values, &Values::new());
        }
        Ok(Self {
            kind,
            entry: Some(entry.id),
            values: values.clone(),
            start: Start { values, seen },
        })
    }

    /// With the secrets from the start that the vault still has.
    fn then(&self, vault: &Vault) -> Result<Values, CoreError> {
        let mut then = self.start.values.clone();
        let Some(id) = self.entry.filter(|id| find(vault, *id).is_some()) else {
            return Ok(then);
        };
        for (field, seen) in SECRETS.iter().zip(self.start.seen) {
            let versions = vault.reveal(id, field.history(self.kind))?;
            let value = match seen {
                None => Some(Text::default()),
                Some(stamp) => versions
                    .into_iter()
                    .find(|version| version.stamp == stamp)
                    .map(|version| version.value),
            };
            match field {
                FormField::Secret => then.secret = value,
                FormField::Notes => then.notes = value,
                _ => then.recovery_codes = value,
            }
        }
        Ok(then)
    }

    /// Without the spaces around names, and without secrets that are as they were: one that is erased later does
    /// not stay in a draft.
    fn tidied(&self, vault: &Vault) -> Result<Self, CoreError> {
        let then = self.then(vault)?;
        let mut form = self.clone();
        let values = &mut form.values;
        for (text, was) in [
            (&mut values.name, &then.name),
            (&mut values.account, &then.account),
        ] {
            if text != was && text.trim().len() < text.len() {
                *text = text.trim().to_owned().into();
            }
        }
        if values.secret.as_ref().is_some_and(|text| text.is_empty()) {
            values.secret = None;
        }
        if let Some(codes) = &mut values.recovery_codes {
            *codes = tidy(codes);
        }
        for field in SECRETS {
            if self.entry.is_some() && field.is_same(values, &then) {
                field.take(values, &Values::new());
            }
        }
        Ok(form)
    }

    /// As it goes on later: what the user has not changed is as it is saved now.
    fn again(mut self, vault: &Vault) -> Result<Self, CoreError> {
        let Some(id) = self.entry else {
            return Ok(self);
        };
        let now = match Self::of(vault, id) {
            Ok(now) => now,
            // The user hears of it when they save it.
            Err(CoreError::NotFound) => return Ok(self),
            Err(error) => return Err(error),
        };
        let changed: Vec<_> = self.values.changed_since(&self.start.values).collect();
        for field in ALL.into_iter().filter(|field| !changed.contains(field)) {
            field.take(&mut self.values, &now.values);
            field.take(&mut self.start.values, &now.start.values);
            if let Some(at) = SECRETS.iter().position(|secret| *secret == field)
                && let (Some(seen), Some(now)) =
                    (self.start.seen.get_mut(at), now.start.seen.get(at))
            {
                *seen = *now;
            }
        }
        Ok(self)
    }
}

fn find(vault: &Vault, id: EntryId) -> Option<EntrySummary> {
    vault.list().into_iter().find(|entry| entry.id == id)
}

fn kind_of(entry: &EntrySummary) -> Result<EntryType, CoreError> {
    match entry.kind {
        1 => Ok(EntryType::Code),
        2 => Ok(EntryType::Password),
        3 => Ok(EntryType::Token),
        _ => Err(CoreError::NeedsNewerVersion),
    }
}

/// Also of one in the trash, with its secrets. An empty one is not there.
fn all_values(vault: &Vault, entry: &EntrySummary) -> Result<Values, CoreError> {
    let kind = kind_of(entry)?;
    if entry.locked || !entry.sealed.is_empty() {
        return Err(CoreError::Locked);
    }
    let current = |field: FormField| {
        let versions = vault.reveal(entry.id, field.history(kind))?;
        Ok(versions.into_iter().find(|version| version.current))
    };
    let secret = current(FormField::Secret)?;
    let otp = secret.as_ref().and_then(|secret| secret.otp);
    let (algorithm, digits, period) = otp.unwrap_or((Algorithm::Sha1, 6, 30));
    let text = |version: Option<y3p_core::RevealedVersion>| {
        Some(version.map(|version| version.value).unwrap_or_default())
    };
    Ok(Values {
        name: entry.name.clone(),
        account: entry.account.clone().unwrap_or_default(),
        secret: text(secret),
        algorithm,
        digits,
        period,
        websites: entry.websites.clone(),
        expires_on: entry.token_expiry,
        icon: entry.icon.clone(),
        hue: entry.icon_hue,
        notes: text(current(FormField::Notes)?),
        recovery_codes: text(current(FormField::RecoveryCodes)?),
    })
}

/// The secret, the notes or the recovery codes of an entry. Empty if there are none.
///
/// # Errors
///
/// Those of [`Form::of`].
pub fn saved_secret(vault: &Vault, id: EntryId, field: FormField) -> Result<Text, CoreError> {
    let entry = find(vault, id).filter(|entry| entry.in_trash.is_none());
    let values = all_values(vault, &entry.ok_or(CoreError::NotFound)?)?;
    Ok(field.secret(&values).cloned().unwrap_or_default())
}

/// The colour that a new entry gets from its name: one of the seven of `locals/ui/src/entry/colour.ts`.
pub fn hue_of(name: &str) -> u16 {
    const HUES: [u16; 7] = [261, 185, 145, 87, 42, 15, 306];
    let add = |sum: u64, char: char| {
        let sum = sum.saturating_mul(31).saturating_add(u64::from(char));
        sum.checked_rem(1_000_003).unwrap_or(0)
    };
    let sum = name.trim().to_lowercase().chars().fold(0, add);
    let place = usize::try_from(sum).unwrap_or(0);
    let mut hues = HUES.into_iter().cycle().skip(place.rem_euclid(HUES.len()));
    hues.next().unwrap_or(0)
}

// Saving.

/// Every answer but `Saved` comes before the first change.
fn save(
    vault: &mut Vault,
    env: &mut impl Env,
    form: &Form,
    copied: &[Text],
    gone: Option<IfGone>,
) -> Result<FormAnswer, CoreError> {
    let old = form.entry.and_then(|id| find(vault, id));
    let in_trash = old.as_ref().is_some_and(|old| old.in_trash.is_some());
    let is_gone = form.entry.is_some() && (old.is_none() || in_trash);
    let is_new = form.entry.is_none() || is_gone && gone == Some(IfGone::SaveAsNew);
    if is_gone && !is_new && !(in_trash && gone == Some(IfGone::Restore)) {
        return Ok(FormAnswer::Gone { in_trash });
    }

    let then = form.then(vault)?;
    let mine = &form.values;
    let changed: Vec<_> = mine.changed_since(&then).collect();
    let saved = old.as_ref().map(|old| all_values(vault, old)).transpose()?;
    if let (Some(old), Some(now), false) = (&old, &saved, is_new) {
        let is_both = |field: &FormField| !field.is_same(now, &then) && !field.is_same(now, mine);
        let both: Vec<_> = changed.iter().copied().filter(is_both).collect();
        if !both.is_empty() {
            let mut form = Form::read(vault, old)?;
            let theirs = Box::new(form.values.clone());
            for field in changed {
                field.take(&mut form.values, mine);
            }
            return Ok(FormAnswer::ChangedElsewhere {
                fields: both,
                theirs,
                form: Box::new(form),
            });
        }
    }

    // An erased secret does not come back: then there is only what is in the form.
    let mut wanted = saved.clone().unwrap_or_else(|| form.start.values.clone());
    for field in changed {
        field.take(&mut wanted, mine);
    }
    let secret = wanted.secret.as_ref();
    if is_new && secret.is_none_or(|text| text.trim().is_empty()) {
        return Ok(FormAnswer::NoSecret);
    }
    let codes = match &old {
        Some(old) => recovery_codes(vault, old.id)?,
        None => Vec::new(),
    };
    let now = saved.filter(|_| !is_new).unwrap_or_else(Values::new);

    // A website may have one of the copied passwords, so each becomes a version before the one that stays in use.
    let is_other = |password: &&Text| Some(*password) != secret;
    let others: Vec<_> = copied.iter().filter(is_other).collect();
    let room = others.len().saturating_sub(MOST_COPIED.saturating_sub(1));
    let others = others.into_iter().skip(room).cloned().map(Edit::Password);
    let mut steps: Vec<_> = others.map(|edit| vec![edit]).collect();
    let Some(mut edits) = edits(env, form.kind, &now, &wanted, codes)? else {
        return Ok(FormAnswer::NoSetupKey);
    };
    if let (false, true, Some(secret)) = (steps.is_empty(), wanted.secret == now.secret, secret) {
        edits.push(Edit::Password(secret.clone()));
    }
    if !edits.is_empty() {
        steps.push(edits);
    }

    let mut steps = steps.into_iter();
    let id = match old {
        Some(old) if !is_new => {
            if in_trash {
                vault.restore(env, old.id)?;
            }
            old.id
        }
        _ => vault.add_entry(env, form.kind, steps.next().unwrap_or_default())?,
    };
    for edits in steps {
        vault.edit(env, id, edits)?;
    }
    Ok(FormAnswer::Saved(id))
}

/// What makes `now` into `wanted`. `None` if that has no setup key.
fn edits(
    env: &mut impl Env,
    kind: EntryType,
    now: &Values,
    wanted: &Values,
    codes: Vec<y3p_core::SiteRecoveryCode>,
) -> Result<Option<Vec<Edit>>, CoreError> {
    let mut edits = Vec::new();
    let text = |field: FormField, of: &Values| field.secret(of).cloned().unwrap_or_default();
    let is_new = |field: FormField| text(field, now) != text(field, wanted);
    let secret = text(FormField::Secret, wanted);
    let otp = |values: &Values| (values.algorithm, values.digits, values.period);
    match kind {
        EntryType::Code if is_new(FormField::Secret) || otp(now) != otp(wanted) => {
            let Ok(secret) = read_setup_key(&secret) else {
                return Ok(None);
            };
            edits.push(Edit::Otp(OtpSettings {
                secret,
                algorithm: wanted.algorithm,
                digits: wanted.digits,
                period: wanted.period,
            }));
        }
        EntryType::Password if is_new(FormField::Secret) => edits.push(Edit::Password(secret)),
        EntryType::Token if is_new(FormField::Secret) => edits.push(Edit::Token(secret)),
        _ => {}
    }
    if now.name != wanted.name {
        edits.push(Edit::Name(wanted.name.clone()));
    }
    if now.account != wanted.account {
        let account = Some(wanted.account.clone()).filter(|account| !account.is_empty());
        edits.push(Edit::Account(account));
    }
    if now.icon != wanted.icon {
        edits.push(Edit::Icon(wanted.icon.clone()));
    }
    if now.hue != wanted.hue {
        edits.push(Edit::IconHue(wanted.hue));
    }
    if now.expires_on != wanted.expires_on {
        edits.push(Edit::TokenExpiry(wanted.expires_on));
    }
    if is_new(FormField::Notes) {
        edits.push(Edit::Notes(text(FormField::Notes, wanted)));
    }
    if is_new(FormField::RecoveryCodes) {
        let codes = codes_of(env, &text(FormField::RecoveryCodes, wanted), codes)?;
        edits.push(Edit::SiteRecoveryCodes(codes));
    }
    for (address, _) in &now.websites {
        if !wanted.websites.iter().any(|(kept, _)| kept == address) {
            edits.push(Edit::RemoveWebsite(address.clone()));
        }
    }
    for website in &wanted.websites {
        if !now.websites.contains(website) {
            edits.push(Edit::AddWebsite {
                address: website.0.clone(),
                subdomains: website.1,
            });
        }
    }
    Ok(Some(edits))
}

impl<E: Env> Client<E> {
    /// Keeps what is in a form, in place of what the draft had. Without one, in a new one. The app does this before
    /// it shows something that was generated or scanned, and before it saves the form.
    ///
    /// # Errors
    ///
    /// `NoDraft` once the form is saved or dropped, `NotOpen`, and those of the core and the database.
    pub fn keep_form(
        &mut self,
        id: VaultId,
        draft: Option<DraftId>,
        form: &Form,
    ) -> Result<DraftId, Error> {
        let form = form.tidied(self.open_vault(id)?.0)?;
        match draft {
            Some(draft) => {
                let (_, copied) = self.raw_draft(id, draft)?;
                self.save_draft(id, draft, &write_draft(&form, &copied)?)?;
                Ok(draft)
            }
            None => self.add_draft(id, &write_draft(&form, &[])?),
        }
    }

    /// Those that are not saved, the newest first.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the database.
    pub fn form_drafts(&self, id: VaultId) -> Result<Vec<FormDraft>, Error> {
        let drafts = self.drafts(id)?.into_iter().map(|draft| {
            let read = draft.contents.as_ref().and_then(|bytes| read_draft(bytes));
            let (form, copied) =
                read.map_or((None, Vec::new()), |(form, copied)| (Some(form), copied));
            FormDraft {
                id: draft.id,
                saved_at_ms: draft.saved_at_ms,
                form,
                copied,
            }
        });
        Ok(drafts.collect())
    }

    /// Goes on with a draft. Also gives the passwords that were copied from it. What the user has changed is still compared with its value from then, and everything
    /// else is as it is saved now.
    ///
    /// # Errors
    ///
    /// `NoDraft` if it is gone or cannot be read, `Locked` if the entry got the extra lock, `NotOpen`, and those of
    /// the database.
    pub fn form_draft(&mut self, id: VaultId, draft: DraftId) -> Result<(Form, Vec<Text>), Error> {
        let (form, copied) = self.raw_draft(id, draft)?;
        Ok((self.read(id, |vault, _| form.again(vault))?, copied))
    }

    fn raw_draft(&self, id: VaultId, draft: DraftId) -> Result<(Form, Vec<Text>), Error> {
        let drafts = self.form_drafts(id)?;
        let found = drafts.into_iter().find(|found| found.id == draft);
        let found = found.ok_or(Error::NoDraft)?;
        Ok((found.form.ok_or(Error::NoDraft)?, found.copied))
    }

    /// The form of a draft goes on in another open vault, as a new entry there.
    ///
    /// # Errors
    ///
    /// Those of [`Client::keep_form`], for both vaults. The draft is always in one of them.
    pub fn move_draft(
        &mut self,
        id: VaultId,
        draft: DraftId,
        to: VaultId,
    ) -> Result<DraftId, Error> {
        let (form, copied) = self.raw_draft(id, draft)?;
        if form.entry.is_some() {
            return Err(CoreError::NotAllowedForType.into());
        }
        let moved = self.add_draft(to, &write_draft(&form, &copied)?)?;
        self.drop_draft(id, draft)?;
        Ok(moved)
    }

    /// The password in a draft, for the clipboard. It is noted there first: from then on, a website may have it, so
    /// it becomes an earlier version if the user saves another one.
    ///
    /// # Errors
    ///
    /// `NoDraft` if the draft is gone or has no password, and those of [`Client::keep_form`].
    pub fn copy_from_draft(&mut self, id: VaultId, draft: DraftId) -> Result<Text, Error> {
        let (form, mut copied) = self.raw_draft(id, draft)?;
        let password = form.values.secret.clone().ok_or(Error::NoDraft)?;
        copied.retain(|other| *other != password);
        copied.push(password.clone());
        copied.drain(..copied.len().saturating_sub(MOST_COPIED));
        self.save_draft(id, draft, &write_draft(&form, &copied)?)?;
        Ok(password)
    }

    /// Saves what is in a draft. The draft goes in the same step.
    ///
    /// # Errors
    ///
    /// `NoDraft` if it was saved already, and those of [`Client::change`].
    pub fn save_form(
        &mut self,
        id: VaultId,
        draft: DraftId,
        gone: Option<IfGone>,
    ) -> Result<FormAnswer, Error> {
        let (form, copied) = self.raw_draft(id, draft)?;
        let mut answer = None;
        let saved = self.change(id, Some(draft), |vault, env| {
            match save(vault, env, &form, &copied, gone)? {
                saved @ FormAnswer::Saved(_) => Ok(saved),
                other => {
                    answer = Some(other);
                    // So that the draft stays.
                    Err(CoreError::InvalidValue)
                }
            }
        });
        answer.map_or(saved, Ok)
    }
}

// Drafts, as CBOR. They are sealed by `Client::save_draft`.

fn write_draft(form: &Form, copied: &[Text]) -> Result<Zeroizing<Vec<u8>>, Error> {
    let kind = match form.kind {
        EntryType::Code => 1,
        EntryType::Password => 2,
        EntryType::Token => 3,
    };
    Ok(encode(&Value::Array(vec![
        Value::Uint(kind),
        form.entry
            .map_or(Value::Null, |id| Value::Bytes(id.0.to_vec())),
        write_values(&form.values),
        form.start.to_value(),
        Value::Array(copied.iter().map(text_value).collect()),
    ]))?)
}

fn read_draft(bytes: &[u8]) -> Option<(Form, Vec<Text>)> {
    let mut parts = decode(bytes).ok()?.into_array()?.into_iter();
    let kind = match number(&parts.next()?)? {
        1 => EntryType::Code,
        2 => EntryType::Password,
        3 => EntryType::Token,
        _ => return None,
    };
    let entry = optional(parts.next()?, |value| {
        Some(EntryId(value.into_bytes()?.as_slice().try_into().ok()?))
    })?;
    let form = Form {
        kind,
        entry,
        values: read_values(parts.next()?)?,
        start: Start::from_value(parts.next()?)?,
    };
    let copied = parts.next()?.into_array()?.into_iter();
    Some((form, copied.map(Value::into_text).collect::<Option<_>>()?))
}

impl Start {
    /// For the form, which gives it back as it is. It has no secret.
    ///
    /// # Errors
    ///
    /// Those of the core.
    pub fn write(&self) -> Result<Vec<u8>, CoreError> {
        Ok(encode(&self.to_value())?.to_vec())
    }

    /// # Errors
    ///
    /// `InvalidContents` if [`Start::write`] did not write it.
    pub fn read(bytes: &[u8]) -> Result<Self, CoreError> {
        Self::from_value(decode(bytes)?).ok_or(CoreError::InvalidContents)
    }

    fn to_value(&self) -> Value {
        let stamp = |stamp: &Option<Stamp>| {
            stamp.map_or(Value::Null, |Stamp { tick, device }| {
                Value::Array(vec![Value::Uint(tick), Value::Bytes(device.0.to_vec())])
            })
        };
        Value::Array(vec![
            write_values(&self.values),
            Value::Array(self.seen.iter().map(stamp).collect()),
        ])
    }

    fn from_value(value: Value) -> Option<Self> {
        let mut parts = value.into_array()?.into_iter();
        let values = read_values(parts.next()?)?;
        let stamp = |value: Value| {
            let mut parts = value.into_array()?.into_iter();
            let tick = number(&parts.next()?)?;
            let device = parts.next()?.into_bytes()?.as_slice().try_into().ok()?;
            Some(Stamp {
                tick,
                device: DeviceId(device),
            })
        };
        let seen = parts.next()?.into_array()?.into_iter();
        let seen: Vec<_> = seen
            .map(|value| optional(value, stamp))
            .collect::<Option<_>>()?;
        Some(Self {
            values,
            seen: seen.try_into().ok()?,
        })
    }
}

fn write_values(values: &Values) -> Value {
    let optional = |text: &Option<Text>| text.as_ref().map_or(Value::Null, text_value);
    let website = |(address, subdomains): &(Text, bool)| {
        Value::Array(vec![text_value(address), Value::Bool(*subdomains)])
    };
    let algorithm = match values.algorithm {
        Algorithm::Sha1 => 1,
        Algorithm::Sha256 => 2,
        Algorithm::Sha512 => 3,
    };
    Value::Array(vec![
        text_value(&values.name),
        text_value(&values.account),
        optional(&values.secret),
        Value::Uint(algorithm),
        Value::Uint(values.digits.into()),
        Value::Uint(values.period.into()),
        Value::Array(values.websites.iter().map(website).collect()),
        values.expires_on.map_or(Value::Null, Value::Uint),
        optional(&values.icon),
        values
            .hue
            .map_or(Value::Null, |hue| Value::Uint(hue.into())),
        optional(&values.notes),
        optional(&values.recovery_codes),
    ])
}

fn read_values(value: Value) -> Option<Values> {
    let mut parts = value.into_array()?.into_iter();
    let mut next = || parts.next();
    let website = |value: Value| {
        let mut parts = value.into_array()?.into_iter();
        Some((
            parts.next()?.into_text()?,
            parts.next()? == Value::Bool(true),
        ))
    };
    Some(Values {
        name: next()?.into_text()?,
        account: next()?.into_text()?,
        secret: optional(next()?, Value::into_text)?,
        algorithm: match number(&next()?)? {
            1 => Algorithm::Sha1,
            2 => Algorithm::Sha256,
            3 => Algorithm::Sha512,
            _ => return None,
        },
        digits: number(&next()?)?.try_into().ok()?,
        period: number(&next()?)?.try_into().ok()?,
        websites: next()?
            .into_array()?
            .into_iter()
            .map(website)
            .collect::<Option<_>>()?,
        expires_on: optional(next()?, |value| number(&value))?,
        icon: optional(next()?, Value::into_text)?,
        hue: optional(next()?, |value| number(&value)?.try_into().ok())?,
        notes: optional(next()?, Value::into_text)?,
        recovery_codes: optional(next()?, Value::into_text)?,
    })
}

fn text_value(text: &Text) -> Value {
    Value::Text(text.to_string())
}

fn number(value: &Value) -> Option<u64> {
    match value {
        Value::Uint(number) => Some(*number),
        _ => None,
    }
}

/// `None` if it is there and wrong.
#[allow(clippy::option_option, reason = "the outer one is for `?`")]
fn optional<T>(value: Value, read: impl FnOnce(Value) -> Option<T>) -> Option<Option<T>> {
    if value == Value::Null {
        Some(None)
    } else {
        read(value).map(Some)
    }
}
