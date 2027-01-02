//! What a form for an entry holds, and which edits it makes.

use y3p_core::{
    Algorithm, Edit, EntryId, EntryType, Error, HistoryField, OtpSettings, Vault, read_setup_key,
};
use zeroize::Zeroizing;

/// The values of an entry as text. What an entry has beside them stays as it is.
#[derive(Clone, PartialEq, Eq)]
pub struct Form {
    pub kind: EntryType,
    pub name: Zeroizing<String>,
    pub account: Zeroizing<String>,
    /// The setup key, the password or the token. Empty if there is none.
    pub secret: Zeroizing<String>,
    /// Of a code
    pub algorithm: Algorithm,
    pub digits: u8,
    pub period: u16,
    /// Each address, and whether its subdomains count too.
    pub websites: Vec<(Zeroizing<String>, bool)>,
    pub notes: Zeroizing<String>,
}

impl Form {
    /// For a new entry.
    pub fn new(kind: EntryType) -> Self {
        Self {
            kind,
            name: Zeroizing::default(),
            account: Zeroizing::default(),
            secret: Zeroizing::default(),
            algorithm: Algorithm::Sha1,
            digits: 6,
            period: 30,
            websites: Vec::new(),
            notes: Zeroizing::default(),
        }
    }

    /// An entry as it is now, with its secrets.
    ///
    /// # Errors
    ///
    /// `NotFound` if it is gone or in the trash, `Locked` if it has the extra lock, and
    /// `NeedsNewerVersion` if it is of a later type.
    pub fn of(vault: &Vault, id: EntryId) -> Result<Self, Error> {
        let list = vault.list();
        let entry = list.iter().find(|entry| entry.id == id);
        let entry = entry
            .filter(|entry| entry.in_trash.is_none())
            .ok_or(Error::NotFound)?;
        if entry.locked || !entry.sealed.is_empty() {
            return Err(Error::Locked);
        }
        let (kind, field) = match entry.kind {
            1 => (EntryType::Code, HistoryField::Otp),
            2 => (EntryType::Password, HistoryField::Password),
            3 => (EntryType::Token, HistoryField::Token),
            _ => return Err(Error::NeedsNewerVersion),
        };
        let current = |field| {
            let versions = vault.reveal(id, field)?;
            Ok(versions.into_iter().find(|version| version.current))
        };
        let mut form = Self {
            name: entry.name.clone(),
            account: entry.account.clone().unwrap_or_default(),
            websites: entry.websites.clone(),
            ..Self::new(kind)
        };
        if let Some(secret) = current(field)? {
            form.secret = secret.value;
            if let Some((algorithm, digits, period)) = secret.otp {
                (form.algorithm, form.digits, form.period) = (algorithm, digits, period);
            }
        }
        if let Some(notes) = current(HistoryField::Notes)? {
            form.notes = notes.value;
        }
        Ok(form)
    }

    /// What makes `before` into this: only what the user has changed, so that a change of another
    /// device meanwhile stays.
    ///
    /// # Errors
    ///
    /// What is wrong with the setup key. Everything else, the vault checks.
    pub fn edits_since(&self, before: &Self) -> Result<Vec<Edit>, Error> {
        let mut edits = Vec::new();
        if self.name != before.name {
            edits.push(Edit::Name(self.name.clone()));
        }
        if self.account != before.account {
            let account = Some(self.account.clone()).filter(|account| !account.is_empty());
            edits.push(Edit::Account(account));
        }
        let otp = |form: &Self| (form.algorithm, form.digits, form.period);
        let is_new_secret = self.secret != before.secret;
        match self.kind {
            EntryType::Code if is_new_secret || otp(self) != otp(before) => {
                edits.push(Edit::Otp(OtpSettings {
                    secret: read_setup_key(&self.secret)?,
                    algorithm: self.algorithm,
                    digits: self.digits,
                    period: self.period,
                }));
            }
            EntryType::Password if is_new_secret => {
                edits.push(Edit::Password(self.secret.clone()));
            }
            EntryType::Token if is_new_secret => edits.push(Edit::Token(self.secret.clone())),
            _ => {}
        }
        for (address, subdomains) in &self.websites {
            if !before.websites.contains(&(address.clone(), *subdomains)) {
                edits.push(Edit::AddWebsite {
                    address: address.clone(),
                    subdomains: *subdomains,
                });
            }
        }
        for (address, _) in &before.websites {
            if !self.websites.iter().any(|(now, _)| now == address) {
                edits.push(Edit::RemoveWebsite(address.clone()));
            }
        }
        if self.notes != before.notes {
            edits.push(Edit::Notes(self.notes.clone()));
        }
        Ok(edits)
    }
}
