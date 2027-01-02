//! An entry that was read, as the core takes it. The same as `toNewEntry` of `packages/import`, and the steps
//! of `locals/app/src/import/add.ts`.

use y3p_core::{
    Algorithm, Edit, EntryType, Env, Error, NewEntry, OtpSettings, SitePasskey, SiteRecoveryCode,
};
use y3p_import::{Earlier, EntryKind, Extra, Item, Lack, Passkey, RecoveryCode, Secret};
use zeroize::Zeroizing;

use crate::Form;
use crate::website::website_address;

type Text = Zeroizing<String>;

/// Whether a login has the passkey of a website.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HasPasskey {
    Only,
    WithPassword,
}

pub(super) struct Entry {
    pub new: NewEntry,
    /// Versions that are not in use, the oldest first for each field
    pub earlier: Vec<Edit>,
    pub passkey: Option<HasPasskey>,
    /// Websites that a vault cannot take, as they are in the file
    pub left_out: Vec<Text>,
    pub was_in_trash: bool,
    pub was_archived: bool,
    pub lost_versions: usize,
    pub lacks: Vec<Lack>,
    /// What the last look at the vault says, and then what the user wants
    pub is_proposed: bool,
    pub choice: Option<bool>,
}

impl Entry {
    pub fn is_chosen(&self) -> bool {
        self.choice.unwrap_or(self.is_proposed)
    }

    /// An entry takes one value of a field at a time. So the oldest come first, and what is in use at the end.
    pub fn steps(&self) -> Vec<Vec<Edit>> {
        let NewEntry { kind: _, edits } = &self.new;
        let mut steps = vec![edits.clone()];
        let mut done = Vec::new();
        for field in self.earlier.iter().map(field_of) {
            if done.contains(&field) {
                continue;
            }
            done.push(field);
            let is_same = |edit: &&Edit| field_of(edit) == field;
            let mut versions: Vec<_> = self.earlier.iter().filter(is_same).cloned().collect();
            let now = edits.iter().find(is_same).cloned();
            // An empty text is a version too. A code cannot be empty.
            versions.extend(now.or_else(|| emptied(field)));
            if let Some(first) = steps.first_mut() {
                first.retain(|edit| field_of(edit) != field);
            }
            for (at, version) in versions.into_iter().enumerate() {
                match steps.get_mut(at) {
                    Some(step) => step.push(version),
                    None => steps.push(vec![version]),
                }
            }
        }
        steps
    }
}

/// The fields that can have earlier versions
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Otp,
    Password,
    Token,
    Notes,
    RecoveryCodes,
    Other,
}

fn field_of(edit: &Edit) -> Field {
    match edit {
        Edit::Otp(_) => Field::Otp,
        Edit::Password(_) => Field::Password,
        Edit::Token(_) => Field::Token,
        Edit::Notes(_) => Field::Notes,
        Edit::SiteRecoveryCodes(_) => Field::RecoveryCodes,
        _ => Field::Other,
    }
}

fn emptied(field: Field) -> Option<Edit> {
    match field {
        Field::Password => Some(Edit::Password(Text::default())),
        Field::Token => Some(Edit::Token(Text::default())),
        Field::Notes => Some(Edit::Notes(Text::default())),
        Field::RecoveryCodes => Some(Edit::SiteRecoveryCodes(Vec::new())),
        Field::Otp | Field::Other => None,
    }
}

/// With the colour that a new entry gets from its name, unless the file says which one it has.
pub(super) fn prepare(env: &mut impl Env, item: Item) -> Result<Entry, Error> {
    let Item {
        name,
        account,
        notes,
        websites,
        secret,
        extra,
    } = item;
    let has_password = matches!(secret, Secret::Password(_));
    let kind = match secret.kind() {
        EntryKind::Code => EntryType::Code,
        EntryKind::Password => EntryType::Password,
        EntryKind::Token => EntryType::Token,
    };
    let Extra {
        passkey,
        recovery_codes,
        subdomains,
        look,
        expires_on,
        in_trash,
        archived,
        earlier,
        left_out: lost_versions,
        lacks,
    } = extra.unwrap_or_default();

    let hue = match look {
        None => (!name.trim().is_empty()).then(|| hue_of(&name)),
        Some(ref look) => look.icon_hue,
    };
    let mut edits = vec![Edit::Name(name)];
    edits.extend(edit_of(secret));
    let has_passkey = passkey.as_ref().map(|_| {
        if has_password {
            HasPasskey::WithPassword
        } else {
            HasPasskey::Only
        }
    });
    edits.extend(passkey.map(site_passkey));
    if !recovery_codes.is_empty() {
        edits.push(codes_of(env, recovery_codes)?);
    }
    edits.extend(account.map(|account| Edit::Account(Some(account))));
    edits.extend(notes.map(Edit::Notes));
    edits.extend(
        look.and_then(|look| look.icon)
            .map(|icon| Edit::Icon(Some(icon))),
    );
    edits.extend(hue.map(|hue| Edit::IconHue(Some(hue))));
    edits.extend(expires_on.map(|day| Edit::TokenExpiry(Some(day.into()))));
    let (addresses, left_out) = addresses(websites, &subdomains);
    edits.extend(addresses);

    let mut versions = Vec::new();
    // They are newest first.
    for version in earlier.into_iter().rev() {
        versions.extend(match version {
            Earlier::Notes(notes) => Some(Edit::Notes(notes)),
            Earlier::Secret(secret) => edit_of(secret),
            Earlier::RecoveryCodes(codes) => Some(codes_of(env, codes)?),
        });
    }
    Ok(Entry {
        new: NewEntry { kind, edits },
        earlier: versions,
        passkey: has_passkey,
        left_out,
        was_in_trash: in_trash,
        was_archived: archived,
        lost_versions,
        lacks,
        is_proposed: false,
        choice: None,
    })
}

/// The colour that a new entry gets from its name: `hueOf` of `locals/ui`.
fn hue_of(name: &str) -> u16 {
    const HUES: [u16; 7] = [261, 185, 145, 87, 42, 15, 306];
    let name = Zeroizing::new(name.trim().to_lowercase());
    let sum = name.chars().fold(0_u32, |sum, char| {
        let sum = sum.wrapping_mul(31).wrapping_add(char.into());
        sum.checked_rem(1_000_003).unwrap_or(0)
    });
    let at = usize::try_from(sum).unwrap_or(0).checked_rem(HUES.len());
    at.and_then(|at| HUES.get(at)).copied().unwrap_or(0)
}

/// The core refuses an entry that has the same address twice, or one that is too long.
fn addresses(websites: Vec<Text>, subdomains: &[bool]) -> (Vec<Edit>, Vec<Text>) {
    let (mut addresses, mut left_out): (Vec<(String, bool)>, _) = (Vec::new(), Vec::new());
    for (at, website) in websites.into_iter().enumerate() {
        let with_subdomains = subdomains.get(at).copied().unwrap_or(false);
        match website_address(&website) {
            Some(address) if address.len() <= y3p_core::limits::MAX_ADDRESS_BYTES => {
                match addresses.iter_mut().find(|(one, _)| *one == address) {
                    Some((_, subdomains)) => *subdomains |= with_subdomains,
                    None => addresses.push((address, with_subdomains)),
                }
            }
            _ => left_out.push(website),
        }
    }
    let edit = |(address, subdomains): (String, bool)| Edit::AddWebsite {
        address: address.into(),
        subdomains,
    };
    (addresses.into_iter().map(edit).collect(), left_out)
}

fn edit_of(secret: Secret) -> Option<Edit> {
    match secret {
        Secret::Otp(otp) => Some(Edit::Otp(OtpSettings {
            secret: otp.secret,
            algorithm: algorithm(otp.algorithm),
            digits: otp.digits,
            period: otp.period,
        })),
        Secret::Password(password) => Some(Edit::Password(password)),
        Secret::Token(token) => Some(Edit::Token(token)),
        Secret::Missing(_) => None,
    }
}

fn algorithm(algorithm: y3p_import::Algorithm) -> Algorithm {
    match algorithm {
        y3p_import::Algorithm::Sha1 => Algorithm::Sha1,
        y3p_import::Algorithm::Sha256 => Algorithm::Sha256,
        y3p_import::Algorithm::Sha512 => Algorithm::Sha512,
    }
}

fn site_passkey(key: Passkey) -> Edit {
    Edit::SitePasskey(SitePasskey {
        credential_id: key.credential_id.to_vec(),
        // ES256
        algorithm: 1,
        private_key: key.private_key,
        prf_secret: key.prf_secret,
        counts_by_time: key.counts_by_time,
        rp_id: key.rp_id.to_string(),
        user_handle: key.user_handle.to_vec(),
        user_name: key.user_name,
        display_name: key.display_name,
        created_ms: key.created_ms,
    })
}

/// The file has no ids.
fn codes_of(env: &mut impl Env, codes: Vec<RecoveryCode>) -> Result<Edit, Error> {
    let codes = codes.into_iter().map(|RecoveryCode { text, used }| {
        let mut id = [0; 16];
        env.fill_random(&mut id)?;
        Ok(SiteRecoveryCode { id, text, used })
    });
    codes.collect::<Result<_, _>>().map(Edit::SiteRecoveryCodes)
}

/// What a form can show of one scanned code. Nothing if that would leave something out without a word.
pub(super) fn form_of(item: &Item) -> Option<Form> {
    let Item {
        name,
        account,
        notes: None,
        websites,
        secret: Secret::Otp(otp),
        extra: None,
    } = item
    else {
        return None;
    };
    let (addresses, left_out) = addresses(websites.clone(), &[]);
    if !left_out.is_empty() {
        return None;
    }
    let websites = addresses.into_iter().filter_map(|edit| match edit {
        Edit::AddWebsite {
            address,
            subdomains,
        } => Some((address, subdomains)),
        _ => None,
    });
    let mut form = Form::new(EntryType::Code);
    form.values.name = name.clone();
    form.values.account = account.clone().unwrap_or_default();
    form.values.secret = Some(base32(&otp.secret));
    form.values.algorithm = algorithm(otp.algorithm);
    form.values.digits = otp.digits;
    form.values.period = otp.period;
    form.values.websites = websites.collect();
    Some(form)
}

/// As a setup key is written, which is what a form holds.
pub(super) fn base32(bytes: &[u8]) -> Text {
    const LETTERS: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut text = Zeroizing::new(String::with_capacity(bytes.len().saturating_mul(2)));
    for part in bytes.chunks(5) {
        let number = part.iter().chain(&[0; 5]).take(5);
        let number = number.fold(0_u64, |number, byte| number << 8 | u64::from(*byte));
        let count = part.len().saturating_mul(8).div_ceil(5);
        let letters = (0..8_u32).rev().take(count);
        text.extend(letters.filter_map(|at| {
            let letter = number >> at.saturating_mul(5) & 31;
            let letter = LETTERS.get(usize::try_from(letter).ok()?)?;
            Some(char::from(*letter))
        }));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{base32, hue_of};

    #[test]
    fn a_name_has_the_colour_of_the_extension() {
        for (name, hue) in [("GitHub", 42), (" github ", 42), ("Ärzte 🔑", 87)] {
            assert_eq!(hue_of(name), hue, "{name}");
        }
    }

    #[test]
    fn keys_are_written_as_a_website_does() {
        for (bytes, text) in [
            ("", ""),
            ("f", "MY"),
            ("fo", "MZXQ"),
            ("foo", "MZXW6"),
            ("foob", "MZXW6YQ"),
            ("fooba", "MZXW6YTB"),
            ("foobar", "MZXW6YTBOI"),
        ] {
            assert_eq!(*base32(bytes.as_bytes()), text);
        }
    }
}
