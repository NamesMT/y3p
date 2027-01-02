//! The vaults of this process. Dart and Kotlin both begin here, whichever of them starts first.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use y3p_client::{
    Backup, Client, DraftId, FingerSecret, NewBackup, NewFingerprint, Notes, Place, Store, System,
    Typed,
};
use y3p_core::crypto::HashSetting;
use y3p_core::{
    ClockReport, Credential, EntryId, Env, Kit, KitInfo, KitKind, NewKit, NewVault, Vault, VaultId,
    read_header,
};
use zeroize::Zeroizing;

use crate::Problem;
use crate::locking::{Waits, left, touch, watch_time};
use crate::settings::Settings;

type Result<T> = std::result::Result<T, Problem>;

/// Called after something was locked, opened or saved, from any thread. `false` ends it.
pub type Watcher = Arc<dyn Fn() -> bool + Send + Sync>;

struct State {
    transfer: Option<Transfer>,
    file: PathBuf,
    /// Without one: `NoDatabase` until the first vault is saved, or what is wrong.
    client: Result<Client<System>>,
    /// Goes up with each lock, also while there is no client.
    locks: u64,
    settings: Settings,
    waits: Waits,
    /// The backup that is being written.
    backup: Option<(VaultId, NewBackup)>,
    /// The fingerprint that the system is asking for.
    finger: Option<(VaultId, NewFingerprint)>,
}

impl State {
    fn open(file: PathBuf, locks: u64) -> Self {
        let client = Store::open(&file).map(|store| Client::new(store, System));
        let saved = client
            .as_ref()
            .ok()
            .and_then(|client| client.settings().ok());
        Self {
            file,
            client: client.map_err(Problem::from),
            locks,
            settings: Settings::read(&saved.unwrap_or_default()),
            waits: Waits::default(),
            backup: None,
            finger: None,
            transfer: None,
        }
    }

    fn lock(&mut self) {
        self.locks = self.locks.wrapping_add(1);
        self.transfer = None;
        self.finger = None;
        if let Ok(client) = &mut self.client {
            client.lock_all();
        }
    }

    /// Gives how long the vaults may still be open, or nothing if all are locked now.
    fn look_at_time(&mut self) -> Option<Duration> {
        let has_open = self.client.as_ref().is_ok_and(Client::has_open);
        let minutes = u64::try_from(self.settings.lock_after).unwrap_or(1);
        let left = left(Duration::from_secs(minutes.saturating_mul(60)));
        if has_open && left.is_none() {
            self.lock();
        }
        left.filter(|_| has_open)
    }
}

/// For the thread that locks.
fn look_at_time() -> Option<Duration> {
    let mut left = None;
    let _ = with_state(|state| {
        left = state.as_mut().and_then(State::look_at_time);
        Ok(())
    });
    left
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static WATCHERS: Mutex<Vec<Watcher>> = Mutex::new(Vec::new());

/// Everybody else waits meanwhile, also the button that locks. So `work` is never slow, such as
/// hashing a password.
///
/// If it panics, nobody knows what it left behind: then everything is locked and read again.
fn with_state<T>(work: impl FnOnce(&mut Option<State>) -> Result<T>) -> Result<T> {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let locks = |state: &Option<State>| state.as_ref().map(|state| state.locks);
    let before = locks(&state);
    let work = || {
        // Before anybody reads something.
        if let Some(state) = state.as_mut() {
            state.look_at_time();
        }
        let is_late = before != locks(&state);
        (work(&mut state), is_late)
    };
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok((given, is_late)) => {
            drop(state);
            if is_late {
                tell();
            }
            given
        }
        Err(panic) => {
            if let Some(State { file, locks, .. }) = state.take() {
                *state = Some(State::open(file, locks.wrapping_add(1)));
            }
            drop(state);
            tell();
            resume_unwind(panic)
        }
    }
}

fn with_client<T>(work: impl FnOnce(&mut Client<System>) -> Result<T>) -> Result<T> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        work(state.client.as_mut().map_err(|problem| *problem)?)
    })
}

/// Opens the database in this folder, unless that is done already.
pub fn start(folder: &str) -> Result<()> {
    with_state(|state| {
        let locks = match state {
            Some(State { client: Ok(_), .. }) => return Ok(()),
            Some(State { locks, .. }) => *locks,
            None => 0,
        };
        // After a problem, it may be over now.
        *state = Some(State::open(Path::new(folder).join("vaults.db"), locks));
        Ok(())
    })
}

pub fn watch(watcher: Watcher) {
    watchers().push(watcher);
}

fn watchers() -> MutexGuard<'static, Vec<Watcher>> {
    WATCHERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Never while `STATE` is held: a watcher may call us.
fn tell() {
    let all = watchers().clone();
    let ended: Vec<_> = all.into_iter().filter(|watcher| !watcher()).collect();
    if !ended.is_empty() {
        watchers().retain(|watcher| !ended.iter().any(|ended| Arc::ptr_eq(ended, watcher)));
    }
}

/// Each with whether it is open.
pub fn vaults() -> Result<Vec<(VaultId, bool)>> {
    with_state(
        |state| match &state.as_ref().ok_or(Problem::NoDatabase)?.client {
            Ok(client) => {
                let ids = client.vaults()?;
                Ok(ids.into_iter().map(|id| (id, client.is_open(id))).collect())
            }
            Err(Problem::NoDatabase) => Ok(Vec::new()),
            Err(problem) => Err(*problem),
        },
    )
}

/// All that are saved here, also those that the user removed.
pub fn places() -> Result<Vec<(Place, bool)>> {
    with_client(|client| {
        let places = client.places()?.into_iter();
        Ok(places
            .map(|place| (client.is_open(place.id), place))
            .map(|(is_open, place)| (place, is_open))
            .collect())
    })
}

fn place(client: &Client<System>, id: VaultId) -> Result<Place> {
    let places = client.places()?;
    let place = places.into_iter().find(|place| place.id == id);
    place.ok_or(Problem::NoVault)
}

/// How long the next password for this vault has to wait.
pub fn wait(id: VaultId) -> Result<Duration> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_ref().map_err(|problem| *problem)?;
        Ok(state.waits.left(id, place(client, id)?.tries))
    })
}

/// Counts the tries around `work`, which hashes what was typed.
fn try_typed<T>(id: VaultId, typed: &Typed<'_>, work: impl FnOnce() -> Result<T>) -> Result<T> {
    if !wait(id)?.is_zero() {
        return Err(Problem::TooSoon);
    }
    let done = work();
    let is_right = match &done {
        Ok(_) => true,
        Err(Problem::WrongCredential) => false,
        Err(_) => return done,
    };
    let has_password = matches!(typed, Typed::Password(_) | Typed::StrictKit(..));
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        state.waits.restart(id);
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        // What was typed stays right if this cannot be saved.
        let _ = client.count_try(id, is_right);
        if is_right && has_password {
            let _ = client.password_typed(id);
        }
        Ok(())
    })?;
    done
}

/// Takes about a second.
pub fn unlock(id: VaultId, typed: Typed<'_>) -> Result<()> {
    let opened = try_typed(id, &typed, || {
        let closed = with_client(|client| Ok(client.closed(id)?))?;
        Ok(closed.open(&System, typed)?)
    })?;
    with_client(|client| {
        // Before the time is looked at again.
        touch();
        client.enter(opened)?;
        if let Typed::Kit(_) | Typed::StrictKit(..) = typed
            && let Some(kit) = client.read(id, |vault, _| Ok(vault.kit()))?
        {
            // Who typed it has it.
            client.confirm_kit(id, &kit.id)?;
        }
        Ok(())
    })?;
    watch_time(look_at_time);
    tell();
    Ok(())
}

pub fn settings() -> Result<Settings> {
    with_state(|state| {
        let state = state.as_ref();
        Ok(state.map_or_else(
            || Settings::read(&BTreeMap::new()),
            |state| state.settings.clone(),
        ))
    })
}

pub fn change_settings(settings: Settings) -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        match &mut state.client {
            Ok(client) => client.save_settings(&settings.write())?,
            // Until there is a vault, they are only for now.
            Err(Problem::NoDatabase | Problem::LostDatabase) => {}
            Err(problem) => return Err(*problem),
        }
        state.settings = settings;
        Ok(())
    })?;
    watch_time(look_at_time);
    tell();
    Ok(())
}

/// The screen is off.
pub fn screen_off() {
    if settings().is_ok_and(|settings| settings.lock_with_screen) {
        lock();
    }
}

/// Takes about three seconds. `typed`: the password until now, or the kit if the user forgot it.
pub fn change_password(id: VaultId, typed: Typed<'_>, password: &str) -> Result<()> {
    // Something else can be saved meanwhile.
    for _ in 0..3 {
        let asked = with_client(|client| Ok(client.ask(id)?))?;
        let approval = try_typed(id, &typed, || Ok(asked.approve(typed)?))?;
        let changed = asked.change_password(&mut System, approval, password)?;
        let taken = with_client(|client| {
            let taken = client.take_password(changed);
            if taken.is_ok() {
                client.password_typed(id)?;
            }
            Ok(taken)
        })?;
        match taken {
            Err(y3p_client::Error::SavedSince) => {}
            taken => {
                tell();
                return Ok(taken?);
            }
        }
    }
    Err(Problem::Busy)
}

/// Begins to add a fingerprint. Takes about a second.
pub fn start_fingerprint(id: VaultId, password: &str) -> Result<()> {
    let typed = Typed::Password(password);
    let asked = with_client(|client| Ok(client.ask(id)?))?;
    let approval = try_typed(id, &typed, || Ok(asked.approve(typed)?))?;
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        state.finger = Some((id, client.new_fingerprint(id, approval)?));
        Ok(())
    })
}

/// What the system seals with the fingerprint.
pub fn finger_secret() -> Result<FingerSecret> {
    with_state(|state| {
        let finger = state.as_ref().and_then(|state| state.finger.as_ref());
        let (_, new) = finger.ok_or(Problem::NotOpen)?;
        Ok(new.secret().clone())
    })
}

/// `sealed`: what the system made of it.
pub fn finish_fingerprint(sealed: &[u8]) -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let (id, new) = state.finger.take().ok_or(Problem::NotOpen)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        Ok(client.keep_fingerprint(id, &new, sealed)?)
    })?;
    tell();
    Ok(())
}

pub fn drop_fingerprint(id: VaultId) -> Result<()> {
    with_client(|client| Ok(client.drop_fingerprint(id)?))?;
    tell();
    Ok(())
}

/// The sealed secret, if a fingerprint opens this vault now.
pub fn fingerprint(id: VaultId) -> Result<Option<Vec<u8>>> {
    with_client(|client| Ok(client.fingerprint(id)?))
}

/// Whether the user has to type the password this time.
pub fn is_password_due(typed_at_ms: u64, reminder: Option<i32>) -> bool {
    let Some(limit) = reminder.and_then(|days| u64::try_from(days).ok()) else {
        return false;
    };
    let age = System.now_ms().abs_diff(typed_at_ms);
    age >= limit.saturating_mul(86_400_000)
}

pub fn unlock_with_fingerprint(id: VaultId, secret: &FingerSecret) -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let typed_at = place(client, id)?.typed_at_ms;
        if is_password_due(typed_at, state.settings.password_reminder) {
            return Err(Problem::WrongCredential);
        }
        touch();
        Ok(client.open_with_fingerprint(id, secret)?)
    })?;
    watch_time(look_at_time);
    tell();
    Ok(())
}

/// Something quick that is saved beside a vault.
pub fn with_vaults(work: impl FnOnce(&mut Client<System>) -> Result<()>) -> Result<()> {
    with_client(work)?;
    tell();
    Ok(())
}

/// Locks all of them.
pub fn lock() {
    let _ = with_state(|state| {
        if let Some(state) = state {
            state.lock();
        }
        Ok(())
    });
    tell();
}

/// The number of locks until now, for [`keep`]. Before the slow part: what counts is the look when it
/// is saved. `id`: the vault, if it has one yet.
fn before_keeping(id: Option<VaultId>) -> Result<u64> {
    with_state(|state| {
        let state = state.as_ref().ok_or(Problem::NoDatabase)?;
        match &state.client {
            Ok(client) => match id {
                Some(id) => match place(client, id) {
                    Ok(Place {
                        removed_at_ms: Some(_),
                        ..
                    }) => Err(Problem::Removed),
                    Ok(_) => Err(Problem::HasVault),
                    Err(_) => Ok(state.locks),
                },
                None => Ok(state.locks),
            },
            Err(Problem::NoDatabase | Problem::LostDatabase) => Ok(state.locks),
            Err(problem) => Err(*problem),
        }
    })
}

/// Makes a new vault without a kit, and leaves it open.
pub fn create(name: &str, device_name: &str, password: &str) -> Result<VaultId> {
    let locks = before_keeping(None)?;
    let new = NewVault {
        password,
        setting: HashSetting::Standard,
        vault_name: name,
        device_name,
        kit: None,
    };
    let (vault, _) = Vault::create(&mut System, &new, ClockReport::default())?;
    let id = vault.id();
    let kept = keep(vault, locks, true, None);
    // Also after an error: it can be saved all the same.
    tell();
    kept?;
    Ok(id)
}

/// A new kit in place of the old one. Only this shows it.
pub fn make_kit(id: VaultId, password: &str, kind: KitKind) -> Result<NewKit> {
    let typed = Typed::Password(password);
    let asked = with_client(|client| Ok(client.ask(id)?))?;
    let approval = try_typed(id, &typed, || Ok(asked.approve(typed)?))?;
    change(id, None, |vault, env| vault.new_kit(env, approval, kind))
}

pub fn confirm_kit(id: VaultId, kit: &str) -> Result<()> {
    with_client(|client| Ok(client.confirm_kit(id, kit)?))?;
    tell();
    Ok(())
}

/// How far a vault can come back if this device is gone.
pub struct Safety {
    pub kit: Option<KitInfo>,
    pub has_kit: bool,
    pub backup: Option<Backup>,
}

pub fn safety(id: VaultId) -> Result<Safety> {
    with_client(|client| {
        Ok(Safety {
            kit: client.read(id, |vault, _| Ok(vault.kit()))?,
            has_kit: client.has_kit(id)?,
            backup: client.backup(id)?,
        })
    })
}

/// Gives the file to write. Only the last one that was begun can be finished.
pub fn start_backup(id: VaultId) -> Result<Vec<u8>> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let new = client.start_backup(id)?;
        let file = new.file().to_vec();
        state.backup = Some((id, new));
        Ok(file)
    })
}

/// `read`: what the place of the backup gives now.
pub fn finish_backup(id: VaultId, read: &[u8]) -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let new = state.backup.as_ref().filter(|(of, _)| *of == id);
        let (_, new) = new.ok_or(Problem::NoBackup)?;
        client.finish_backup(id, new, read)?;
        state.backup = None;
        Ok(())
    })?;
    tell();
    Ok(())
}

pub fn take_notes() -> Result<Notes> {
    with_client(|client| Ok(client.take_notes()))
}

/// Changes an open vault and saves it, with the end of this draft.
pub fn change<T>(
    id: VaultId,
    draft: Option<DraftId>,
    work: impl FnOnce(&mut Vault, &mut System) -> std::result::Result<T, y3p_core::Error>,
) -> Result<T> {
    let changed = with_client(|client| Ok(client.change(id, draft, work)?));
    // Also after an error: it can be saved all the same.
    tell();
    changed
}

/// Everything about drafts that is quick and changes nothing in the vault.
pub fn with_drafts<T>(work: impl FnOnce(&mut Client<System>) -> Result<T>) -> Result<T> {
    with_client(work)
}

pub struct Restored {
    pub vault: VaultId,
    /// The names of the devices that were removed, and count again.
    pub came_back: Vec<Zeroizing<String>>,
}

pub fn restore(backup: &[u8], typed: &Kit, password: &str, device_name: &str) -> Result<Restored> {
    let id = read_header(backup)?.vault;
    let locks = before_keeping(Some(id))?;
    let credential = match typed {
        Kit::Normal(code) => Credential::Recovery(code),
        Kit::Strict(secret) => Credential::Password { password, secret },
    };
    let clock = ClockReport::default();
    let new = match Vault::restore_backup(&mut System, backup, credential, device_name, clock)? {
        y3p_core::Restored::New(new) => *new,
        y3p_core::Restored::ReadOnly(_) => return Err(Problem::NeedsNewerVersion),
    };
    let devices = new.vault.devices().into_iter();
    let came_back = devices
        .filter(|device| new.not_removed.contains(&device.id))
        .map(|device| device.name)
        .collect();
    // Who typed it has it.
    let kit = new.vault.kit();
    let kept = keep(new.vault, locks, matches!(typed, Kit::Strict(_)), kit);
    // Also after an error: it can be saved all the same.
    tell();
    kept?;
    Ok(Restored {
        vault: id,
        came_back,
    })
}

/// Saves it. It stays open, unless something was locked since `locks` was read.
/// `has_password`: the user has just typed it. `kit`: the one that the user has.
fn keep(vault: Vault, locks: u64, has_password: bool, kit: Option<KitInfo>) -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        if let Err(Problem::NoDatabase | Problem::LostDatabase) = state.client {
            let store = match Store::create(&state.file) {
                // Another process was faster.
                Err(y3p_client::Error::HasDatabase) => Store::open(&state.file),
                made => made,
            };
            let mut client = Client::new(store?, System);
            // What was chosen before there was a place for it.
            client.save_settings(&state.settings.write())?;
            state.client = Ok(client);
        }
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let id = client.keep(vault)?;
        touch();
        if has_password {
            client.password_typed(id)?;
        }
        if let Some(kit) = kit {
            client.confirm_kit(id, &kit.id)?;
        }
        if locks != state.locks {
            client.lock(id);
        }
        Ok(())
    })?;
    watch_time(look_at_time);
    Ok(())
}

pub fn read<T>(
    id: VaultId,
    look: impl FnOnce(&Vault, &System) -> std::result::Result<T, y3p_core::Error>,
) -> Result<T> {
    with_client(|client| Ok(client.read(id, look)?))
}

pub fn write_id(id: &[u8; 16]) -> String {
    format!("{:032x}", u128::from_be_bytes(*id))
}

fn read_id(text: &str) -> Result<[u8; 16]> {
    u128::from_str_radix(text, 16)
        .map(u128::to_be_bytes)
        .map_err(|_| Problem::NotFound)
}

pub fn vault_id(text: &str) -> Result<VaultId> {
    read_id(text).map(VaultId)
}

pub fn entry_id(text: &str) -> Result<EntryId> {
    read_id(text).map(EntryId)
}

pub fn draft_id(text: &str) -> Result<DraftId> {
    read_id(text).map(DraftId)
}

/// Only the page that started a transfer can continue it, even after a lock and another unlock.
struct Transfer {
    token: i64,
    id: VaultId,
    import: y3p_client::Import,
    plain: Option<Zeroizing<Vec<u8>>>,
}

pub fn begin(id: VaultId, authenticator: bool) -> Result<i64> {
    use std::sync::atomic::{AtomicI64, Ordering};
    static NEXT: AtomicI64 = AtomicI64::new(1);
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NotOpen)?;
        if !state.client.as_ref().is_ok_and(|client| client.is_open(id)) {
            return Err(Problem::NotOpen);
        }
        let token = NEXT.fetch_add(1, Ordering::Relaxed);
        state.transfer = Some(Transfer {
            token,
            id,
            import: y3p_client::Import::new(authenticator),
            plain: None,
        });
        Ok(token)
    })
}

pub fn end(token: i64) -> Result<()> {
    with_state(|state| {
        if let Some(state) = state
            && state
                .transfer
                .as_ref()
                .is_some_and(|job| job.token == token)
        {
            state.transfer = None;
        }
        Ok(())
    })
}

fn transfer<T>(
    token: i64,
    work: impl FnOnce(&mut Transfer, &mut Client<System>) -> Result<T>,
) -> Result<T> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NotOpen)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let job = state
            .transfer
            .as_mut()
            .filter(|job| job.token == token && client.is_open(job.id))
            .ok_or(Problem::NotOpen)?;
        work(job, client)
    })
}

pub fn take_answer(
    token: i64,
    input: y3p_client::Input,
    answer: &[u8],
) -> Result<y3p_client::Outcome> {
    // Parsing a large answer must not delay a lock.
    let mut import = transfer(token, |job, _| Ok(std::mem::take(&mut job.import)))?;
    let result = import.take(&mut System, input, answer);
    transfer(token, |job, _| {
        job.import = import;
        Ok(result?)
    })
}

pub fn review(token: i64) -> Result<crate::dart::transfer::Review> {
    transfer(token, |job, client| {
        let import = &mut job.import;
        let rows = client.read(job.id, |vault, _| import.rows(vault))?;
        Ok(crate::dart::transfer::reviewed(import, rows))
    })
}

pub fn add_import(token: i64, chosen: &[u32]) -> Result<usize> {
    let result = transfer(token, |job, client| {
        let import = &mut job.import;
        import.select(chosen);
        let added = client.change(job.id, None, |vault, env| import.add(vault, env));
        if added.is_ok() {
            import.finish()
        } else {
            import.doubt()
        }
        Ok(added?)
    });
    tell();
    result
}

pub fn prepare_plain(
    token: i64,
    password: &str,
    format: y3p_client::PlainFormat,
) -> Result<y3p_client::PlainParts> {
    let (id, asked) = transfer(token, |job, client| {
        job.plain = None;
        Ok((job.id, client.ask(job.id)?))
    })?;
    let typed = Typed::Password(password);
    let export = try_typed(id, &typed, || {
        Ok(asked.export_plain(&System, typed, format)?)
    })?;
    transfer(token, |job, _| {
        job.plain = Some(export.file);
        Ok(export.parts)
    })
}

pub fn take_plain(token: i64) -> Result<Vec<u8>> {
    transfer(token, |job, _| {
        job.plain
            .take()
            .map(|mut file| std::mem::take(&mut *file))
            .ok_or(Problem::NotFound)
    })
}
