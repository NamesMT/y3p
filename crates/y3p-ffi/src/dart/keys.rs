//! New vaults, their passwords and kits, and what opens them.

use flutter_rust_bridge::frb;
use y3p_client::{PASSWORD_KINDS, System, Typed, suggest_password, suggest_words};
use y3p_core::{Kit, KitKind, draw_kit, read_kit, write_kit};

use crate::Problem;
use crate::state::{self, vault_id, write_id};

/// Takes about a second. `TooSoon` after several wrong ones: see [`wait_ms`].
pub fn unlock(vault: String, password: String) -> Result<(), Problem> {
    state::unlock(vault_id(&vault)?, Typed::Password(&password))
}

/// How long the next try has to wait.
pub fn wait_ms(vault: String) -> Result<i64, Problem> {
    let wait = state::wait(vault_id(&vault)?)?;
    Ok(i64::try_from(wait.as_millis()).unwrap_or(i64::MAX))
}

/// Whether the code is that of a strict kit, which needs the password too. `TypingMistake` and the like if it is no
/// code.
pub fn is_strict_kit(kit: String) -> Result<bool, Problem> {
    Ok(matches!(read_kit(&kit)?, Kit::Strict(_)))
}

fn with_kit<T>(
    kit: &str,
    password: &str,
    work: impl FnOnce(Typed<'_>) -> Result<T, Problem>,
) -> Result<T, Problem> {
    match read_kit(kit)? {
        Kit::Normal(code) => work(Typed::Kit(&code)),
        Kit::Strict(secret) => work(Typed::StrictKit(&secret, password)),
    }
}

/// `password` counts only for a strict kit.
pub fn unlock_with_kit(vault: String, kit: String, password: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    with_kit(&kit, &password, |typed| state::unlock(id, typed))
}

/// Takes about three seconds.
pub fn change_password(
    vault: String,
    password: String,
    new_password: String,
) -> Result<(), Problem> {
    state::change_password(vault_id(&vault)?, Typed::Password(&password), &new_password)
}

/// For who forgot the password, and has just opened the vault with this kit.
pub fn set_password(vault: String, kit: String, new_password: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    with_kit(&kit, "", |typed| {
        state::change_password(id, typed, &new_password)
    })
}

/// Checks the password, before the system asks for the fingerprint. Kotlin does the rest.
pub fn start_fingerprint(vault: String, password: String) -> Result<(), Problem> {
    state::start_fingerprint(vault_id(&vault)?, &password)
}

pub fn drop_fingerprint(vault: String) -> Result<(), Problem> {
    state::drop_fingerprint(vault_id(&vault)?)
}

/// Whether the name of a vault can be read while it is locked.
pub fn show_name(vault: String, is_shown: bool) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    state::with_vaults(|client| Ok(client.show_name(id, is_shown)?))
}

pub fn rename_vault(vault: String, name: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    state::change(id, None, |vault, env| vault.rename_vault(env, &name))?;
    let shows = state::places()?;
    let shows = shows
        .iter()
        .any(|(place, _)| place.id == id && place.name.is_some());
    if shows {
        show_name(vault, true)?;
    }
    Ok(())
}

/// Takes a vault away. It can be put back until it is erased.
pub fn remove_vault(vault: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    state::with_vaults(|client| Ok(client.remove_vault(id)?))
}

pub fn put_back_vault(vault: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    state::with_vaults(|client| Ok(client.put_back_vault(id)?))
}

/// For good, with its earlier copies and drafts.
pub fn erase_vault(vault: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    state::with_vaults(|client| Ok(client.erase_vault(id)?))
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

/// Random words. 5 are good for a master password.
pub fn random_words(count: u8) -> Result<String, Problem> {
    Ok(suggest_words(&mut System, count.into())?.to_string())
}

/// What a password can have
pub struct PasswordKinds {
    pub lower: bool,
    pub upper: bool,
    pub digits: bool,
    pub symbols: bool,
}

/// A password for a website. One kind at least has to be on.
pub fn random_password(length: u8, kinds: PasswordKinds) -> Result<String, Problem> {
    let PasswordKinds {
        lower,
        upper,
        digits,
        symbols,
    } = kinds;
    let kinds = [lower, upper, digits, symbols];
    Ok(suggest_password(&mut System, length.into(), kinds)?.to_string())
}

/// All symbols that a password can have
#[frb(sync)]
pub fn password_symbols() -> String {
    let [.., symbols] = PASSWORD_KINDS;
    symbols.to_owned()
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
