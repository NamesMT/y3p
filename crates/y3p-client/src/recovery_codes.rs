//! The recovery codes of a website in an entry. In a form, they are a text with one code per line.

use y3p_core::{Edit, EntryId, Env, Error, HistoryField, SiteRecoveryCode, Vault};
use zeroize::Zeroizing;

/// The codes of a text, without empty lines.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.split(['\r', '\n']);
    lines.filter(|line| !line.trim().is_empty())
}

pub(crate) fn tidy(text: &str) -> Zeroizing<String> {
    let mut tidy = Zeroizing::new(String::with_capacity(text.len()));
    for line in lines(text) {
        if !tidy.is_empty() {
            tidy.push('\n');
        }
        tidy.push_str(line);
    }
    tidy
}

/// A code whose text was there before keeps its id, and so its mark. Two with the same text are two codes. A
/// new one is without the spaces around it.
pub(crate) fn codes_of(
    env: &mut dyn Env,
    text: &str,
    mut before: Vec<SiteRecoveryCode>,
) -> Result<Vec<SiteRecoveryCode>, Error> {
    let code = |line: &str| match before.iter().position(|code| *code.text == *line) {
        Some(at) => Ok(before.remove(at)),
        None => Ok(SiteRecoveryCode {
            id: new_id(env)?,
            text: line.trim().to_owned().into(),
            used: false,
        }),
    };
    lines(text).map(code).collect()
}

fn new_id(env: &mut dyn Env) -> Result<[u8; 16], Error> {
    let mut id = [0; 16];
    env.fill_random(&mut id)?;
    Ok(id)
}

/// Those that are in use. Empty if there are none.
///
/// # Errors
///
/// Those of [`Vault::reveal`], and `Locked` for an entry with the extra lock.
pub fn recovery_codes(vault: &Vault, entry: EntryId) -> Result<Vec<SiteRecoveryCode>, Error> {
    let versions = vault.reveal(entry, HistoryField::SiteRecoveryCodes)?;
    let current = versions.into_iter().find(|version| version.current);
    match current {
        Some(version) if version.locked => Err(Error::Locked),
        Some(version) if version.unreadable => Err(Error::Damaged),
        version => Ok(version
            .and_then(|version| version.recovery_codes)
            .unwrap_or_default()),
    }
}

/// Marks a code as used, or takes that back. Nothing takes a mark from an id, so the code gets a new one then.
///
/// # Errors
///
/// `NotFound` if the code is not there any more, and those of [`Vault::edit`].
pub fn mark_recovery_code(
    vault: &mut Vault,
    env: &mut impl Env,
    entry: EntryId,
    code: [u8; 16],
    used: bool,
) -> Result<(), Error> {
    let mut codes = recovery_codes(vault, entry)?;
    let marked = codes.iter_mut().find(|held| held.id == code);
    let marked = marked.ok_or(Error::NotFound)?;
    if marked.used == used {
        return Ok(());
    }
    let edit = if used {
        Edit::SiteRecoveryCodeUsed(code)
    } else {
        (marked.id, marked.used) = (new_id(env)?, false);
        Edit::SiteRecoveryCodes(codes)
    };
    vault.edit(env, entry, vec![edit])
}
