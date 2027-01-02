//! What Android asks for through Kotlin, also while Flutter does not run.

use y3p_core::{EntryId, EntrySummary, Error, HistoryField, Vault};

use y3p_client::Typed;
use zeroize::Zeroizing;

use crate::Problem;
use crate::state::{self, draft_id, entry_id, read_id, vault_id, write_id};

/// A login that can be filled in. Without its password.
#[derive(uniffi::Record)]
pub struct Login {
    pub vault: String,
    pub entry: String,
    pub name: String,
    pub account: Option<String>,
}

/// What goes into a form.
#[derive(uniffi::Record)]
pub struct Filling {
    pub name: String,
    pub account: Option<String>,
    /// Empty if nobody asked for it.
    pub password: String,
}

/// See `dart::start`. Whichever comes first opens the database.
#[uniffi::export]
pub fn start(folder: &str) -> Result<(), Problem> {
    state::start(folder)
}

#[uniffi::export]
pub fn is_open() -> bool {
    state::vaults().is_ok_and(|vaults| vaults.iter().any(|(_, is_open)| *is_open))
}

#[derive(uniffi::Record)]
pub struct LockedVault {
    pub id: String,
    pub number: i64,
    pub name: Option<String>,
}

/// Only the names that may be shown while locked.
#[uniffi::export]
pub fn vaults() -> Result<Vec<LockedVault>, Problem> {
    let places = match state::places() {
        Err(Problem::NoDatabase) => return Ok(Vec::new()),
        result => result?,
    };
    Ok(places
        .into_iter()
        .filter(|(place, _)| place.removed_at_ms.is_none())
        .map(|(place, _)| LockedVault {
            id: write_id(&place.id.0),
            number: place.number,
            name: place.name,
        })
        .collect())
}

#[uniffi::export]
pub fn locked_vaults() -> Result<Vec<LockedVault>, Problem> {
    let places = match state::places() {
        Err(Problem::NoDatabase) => return Ok(Vec::new()),
        result => result?,
    };
    Ok(places
        .into_iter()
        .filter(|(place, is_open)| !is_open && place.removed_at_ms.is_none())
        .map(|(place, _)| LockedVault {
            id: write_id(&place.id.0),
            number: place.number,
            name: place.name,
        })
        .collect())
}

#[uniffi::export]
pub fn cancel_fingerprint() {
    state::cancel_fingerprint();
}

/// See `dart::unlock`.
#[uniffi::export]
pub fn unlock(vault: &str, password: &str) -> Result<(), Problem> {
    state::unlock(vault_id(vault)?, Typed::Password(password))
}

#[uniffi::export]
pub fn lock() {
    state::lock();
}

/// The screen is off.
#[uniffi::export]
pub fn screen_off() {
    state::screen_off();
}

/// Seconds until a copied secret leaves the clipboard, if it ever does.
#[uniffi::export]
pub fn clear_after() -> Option<i32> {
    state::settings().ok()?.clear_after
}

/// What the key of the new fingerprint has to seal: see `dart::keys::start_fingerprint`.
#[uniffi::export]
pub fn finger_secret() -> Result<Vec<u8>, Problem> {
    Ok(state::finger_secret()?.to_vec())
}

#[uniffi::export]
pub fn finish_fingerprint(sealed: Vec<u8>) -> Result<(), Problem> {
    state::finish_fingerprint(&sealed)
}

#[derive(uniffi::Record)]
pub struct Fingerprint {
    pub sealed: Vec<u8>,
    /// A lock while the prompt is up cancels the unlock.
    pub locks: u64,
}

/// What the fingerprint has to open, if it unlocks this vault now.
#[uniffi::export]
pub fn fingerprint(vault: &str) -> Result<Option<Fingerprint>, Problem> {
    Ok(state::fingerprint(vault_id(vault)?)?.map(|(sealed, locks)| Fingerprint { sealed, locks }))
}

#[uniffi::export]
pub fn unlock_with_fingerprint(vault: &str, secret: Vec<u8>, locks: u64) -> Result<(), Problem> {
    let secret = Zeroizing::new(secret);
    let secret = <[u8; 64]>::try_from(secret.as_slice()).map_err(|_| Problem::WrongCredential)?;
    state::unlock_with_fingerprint(vault_id(vault)?, &Zeroizing::new(secret), locks)
}

/// Those of all open vaults for this origin, such as `https://example.com`, obeying the entry's
/// subdomain flag and the Public Suffix List.
#[uniffi::export]
pub fn logins(origin: &str) -> Result<Vec<Login>, Problem> {
    let mut all = Vec::new();
    for (id, _) in state::vaults()?.into_iter().filter(|(_, is_open)| *is_open) {
        let list = state::read(id, |vault, _| Ok(vault.list()))?;
        let fitting = list.iter().filter(|entry| fits(entry, origin));
        all.extend(fitting.map(|entry| Login {
            vault: write_id(&id.0),
            entry: write_id(&entry.id.0),
            name: entry.name.to_string(),
            account: entry.account.as_deref().cloned(),
        }));
    }
    Ok(all)
}

fn fits(entry: &EntrySummary, origin: &str) -> bool {
    entry.has_password
        && entry.in_trash.is_none()
        && !entry.locked
        && y3p_client::fits_website(&entry.websites, origin)
}

/// One of `logins`, if asked with the password that is in use. `NotFound` if it does not fit any more.
#[uniffi::export]
pub fn login(
    vault: &str,
    entry: &str,
    origin: &str,
    with_password: bool,
) -> Result<Filling, Problem> {
    let id = entry_id(entry)?;
    state::read(vault_id(vault)?, |vault, _| {
        let list = vault.list();
        let mut fitting = list.iter().filter(|entry| fits(entry, origin));
        let entry = fitting.find(|entry| entry.id == id);
        let entry = entry.ok_or(Error::NotFound)?;
        let password = if with_password {
            current(vault, id, HistoryField::Password)?
        } else {
            String::new()
        };
        Ok(Filling {
            name: entry.name.to_string(),
            account: entry.account.as_deref().cloned(),
            password,
        })
    })
}

fn current(vault: &Vault, entry: EntryId, field: HistoryField) -> Result<String, Error> {
    let versions = vault.reveal(entry, field)?;
    let current = versions.iter().find(|version| version.current);
    let current = current.ok_or(Error::NotFound)?;
    if current.locked {
        return Err(Error::Locked);
    }
    Ok(current.value.to_string())
}

/// What can be copied.
#[derive(Clone, Copy, uniffi::Enum)]
pub enum Secret {
    Code,
    Password,
    Token,
    Notes,
}

/// For the clipboard, so that Dart never has it.
#[uniffi::export]
pub fn secret(vault: &str, entry: &str, what: Secret) -> Result<String, Problem> {
    let entry = entry_id(entry)?;
    state::read(vault_id(vault)?, |vault, env| match what {
        Secret::Code => Ok(vault.code(env, entry)?.code.to_string()),
        Secret::Password => current(vault, entry, HistoryField::Password),
        Secret::Token => current(vault, entry, HistoryField::Token),
        Secret::Notes => current(vault, entry, HistoryField::Notes),
    })
}

/// One recovery code of a website, by its id
#[uniffi::export]
pub fn recovery_code(vault: &str, entry: &str, code: &str) -> Result<String, Problem> {
    let (entry, id) = (entry_id(entry)?, read_id(code)?);
    state::read(vault_id(vault)?, |vault, _| {
        let codes = y3p_client::recovery_codes(vault, entry)?;
        let code = codes.iter().find(|code| code.id == id);
        Ok(code.ok_or(Error::NotFound)?.text.to_string())
    })
}

/// The password in a form that is not saved: see `y3p_client::Client::copy_from_draft`.
#[uniffi::export]
pub fn draft_password(vault: &str, draft: &str) -> Result<String, Problem> {
    let (vault, draft) = (vault_id(vault)?, draft_id(draft)?);
    state::with_drafts(|client| Ok(client.copy_from_draft(vault, draft)?.to_string()))
}

/// The reader's answer stays out of the screens. They get only what is needed to review it.
#[uniffi::export]
pub fn take_answer(
    token: i64,
    source: &str,
    answer: Vec<u8>,
    is_json: bool,
    had_password: bool,
    is_again: bool,
) -> Result<String, Problem> {
    use y3p_client::Input;
    let input = match source {
        "picture" | "camera" => Input::Codes,
        "links" => Input::Links,
        "file" => Input::File {
            is_json,
            had_password,
            is_again,
        },
        _ => return Err(Problem::InvalidValue),
    };
    Ok(format!("{:?}", state::take_answer(token, input, &answer)?))
}

#[uniffi::export]
pub fn take_plain(token: i64) -> Result<Vec<u8>, Problem> {
    state::take_plain(token)
}

#[derive(uniffi::Enum)]
pub enum SavePlan {
    AlreadySaved,
    Saved,
    Ask { token: i64 },
}

#[derive(uniffi::Record)]
pub struct SavePreview {
    pub origin: String,
    pub account: Option<String>,
    pub is_update: bool,
    pub entry_name: Option<String>,
}

#[uniffi::export]
pub fn prepare_save_login(
    origin: &str,
    account: Option<String>,
    password: String,
) -> Result<SavePlan, Problem> {
    match state::prepare_save_login(origin, account, password)? {
        state::SavePlan::AlreadySaved => Ok(SavePlan::AlreadySaved),
        state::SavePlan::Saved => Ok(SavePlan::Saved),
        state::SavePlan::Ask { token } => Ok(SavePlan::Ask { token }),
    }
}

#[uniffi::export]
pub fn preview_save_login(token: i64, vault: Option<String>) -> Result<SavePreview, Problem> {
    let vault = vault.as_deref().map(vault_id).transpose()?;
    let preview = state::preview_save_login(token, vault)?;
    Ok(SavePreview {
        origin: preview.origin,
        account: preview.account,
        is_update: preview.is_update,
        entry_name: preview.entry_name,
    })
}

#[uniffi::export]
pub fn commit_save_login(token: i64, vault: &str) -> Result<(), Problem> {
    state::commit_save_login(token, vault_id(vault)?)
}

#[uniffi::export]
pub fn cancel_save_login(token: i64) {
    state::cancel_save_login(token);
}

#[uniffi::export]
pub fn writable_open_vaults() -> Result<Vec<LockedVault>, Problem> {
    Ok(state::writable_open_vaults()?
        .into_iter()
        .map(|place| LockedVault {
            id: write_id(&place.id.0),
            number: place.number,
            name: place.name,
        })
        .collect())
}

pub use crate::passkeys::{PasskeyCaller, PasskeyCreatePreview, PasskeyOption};

#[uniffi::export]
pub fn passkey_rp_id(
    request_json: &str,
    origin: Option<String>,
    is_create: bool,
) -> Result<String, Problem> {
    crate::passkeys::passkey_rp_id(request_json, origin, is_create)
}

#[uniffi::export]
pub fn passkeys_for_get(
    request_json: &str,
    origin: Option<String>,
) -> Result<Vec<PasskeyOption>, Problem> {
    crate::passkeys::passkeys_for_get(request_json, origin)
}

#[uniffi::export]
pub fn preview_create_passkey(
    vault: &str,
    request_json: &str,
    origin: Option<String>,
) -> Result<PasskeyCreatePreview, Problem> {
    crate::passkeys::preview_create_passkey(vault, request_json, origin)
}

#[uniffi::export]
pub fn sign_in_passkey(
    vault: &str,
    entry: &str,
    request_json: &str,
    caller: PasskeyCaller,
    password: Option<String>,
    finger_secret: Option<Vec<u8>>,
    finger_locks: Option<u64>,
) -> Result<String, Problem> {
    crate::passkeys::sign_in_passkey(
        vault,
        entry,
        request_json,
        caller,
        password,
        finger_secret,
        finger_locks,
    )
}

#[uniffi::export]
pub fn create_passkey(
    vault: &str,
    request_json: &str,
    caller: PasskeyCaller,
    password: Option<String>,
    finger_secret: Option<Vec<u8>>,
    finger_locks: Option<u64>,
) -> Result<String, Problem> {
    crate::passkeys::create_passkey(
        vault,
        request_json,
        caller,
        password,
        finger_secret,
        finger_locks,
    )
}

#[derive(uniffi::Record)]
pub struct HttpHeader {
    pub name: String,
    pub value: String,
}

#[derive(uniffi::Record)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<HttpHeader>,
    pub body: Vec<u8>,
    pub most: u64,
    pub wait_ms: u64,
    pub longest_ms: u64,
    pub token: u64,
}

#[derive(uniffi::Record)]
pub struct HttpAnswer {
    pub status: u16,
    pub headers: Vec<HttpHeader>,
    pub body: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum HttpFail {
    Offline,
    Slow,
    Stopped,
}

#[derive(uniffi::Enum)]
pub enum HttpOutcome {
    Answer(HttpAnswer),
    Fail(HttpFail),
}

#[uniffi::export(with_foreign)]
pub trait HttpBridge: Send + Sync {
    fn send(&self, request: HttpRequest) -> HttpOutcome;
    fn cancel(&self, token: u64);
    fn has_network(&self) -> bool;
}

#[uniffi::export]
pub fn set_http_bridge(bridge: std::sync::Arc<dyn HttpBridge>) {
    crate::sync::set_http_bridge(bridge);
}

#[uniffi::export]
pub fn network_available() {
    crate::sync::on_network_available();
}
