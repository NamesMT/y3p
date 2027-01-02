//! The vaults of this process. Dart and Kotlin both begin here, whichever of them starts first.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use y3p_client::{
    Backup, BothStates, Client, Comparison, DraftId, FingerSecret, FormAnswer, IfGone, KitInHand,
    NewBackup, NewFingerprint, Pending, Store, System, Typed, VaultPlace, Whose,
};
use y3p_core::crypto::HashSetting;
use y3p_core::{
    ClockReport, Credential, Edit, EntryId, EntrySummary, EntryType, Env, HistoryField, Kit,
    KitInfo, KitKind, NewKit, NewVault, Vault, VaultId,
};
use zeroize::Zeroizing;

use crate::Problem;
use crate::locking::{Waits, left, touch, watch_time};
use crate::settings::Settings;

mod safety;
pub use safety::*;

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
    /// What the user compares an open vault with
    compared: Option<Comparison>,
    /// A backup of a later version. It is saved nowhere.
    reading: Option<Vault>,
    /// A vault for which the user has to choose
    both: Option<(VaultId, BothStates)>,
    /// Logins captured by Android Autofill awaiting unlock or vault choice (5-minute TTL).
    pending_saves: Vec<PendingSave>,
}

const SAVE_TTL: Duration = Duration::from_secs(300);
const MAX_PENDING_SAVES: usize = 8;

struct PendingSave {
    token: i64,
    origin: String,
    account: Option<Zeroizing<String>>,
    password: Zeroizing<String>,
    captured_while_open: bool,
    created: Instant,
}

/// What Android Autofill should do with a captured login.
pub enum SavePlan {
    AlreadySaved,
    Saved,
    Ask { token: i64 },
}

/// Non-secret summary shown before saving into a chosen vault.
pub struct SavePreview {
    pub origin: String,
    pub account: Option<String>,
    pub is_update: bool,
    pub entry_name: Option<String>,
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
            compared: None,
            reading: None,
            both: None,
            transfer: None,
            pending_saves: Vec::new(),
        }
    }

    fn lock(&mut self) {
        self.locks = self.locks.wrapping_add(1);
        self.transfer = None;
        self.finger = None;
        self.compared = None;
        self.reading = None;
        self.both = None;
        self.pending_saves.retain(|item| !item.captured_while_open);
        if let Ok(client) = &mut self.client {
            client.lock_all();
        }
    }

    fn has_open(&self) -> bool {
        let has_other = self.reading.is_some() || self.both.is_some();
        has_other || self.client.as_ref().is_ok_and(Client::has_open)
    }

    /// Gives how long the vaults may still be open (or waiting saves live), or nothing if done.
    fn look_at_time(&mut self) -> Option<Duration> {
        let now = Instant::now();
        prune_saves(&mut self.pending_saves);
        let has_open = self.has_open();
        let minutes = u64::try_from(self.settings.lock_after).unwrap_or(1);
        let left = left(Duration::from_secs(minutes.saturating_mul(60)));
        if has_open && left.is_none() {
            self.lock();
        }
        let vault_left = left.filter(|_| has_open);
        let save_left = self
            .pending_saves
            .iter()
            .map(|item| SAVE_TTL.saturating_sub(now.saturating_duration_since(item.created)))
            .min();
        match (vault_left, save_left) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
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
                crate::sync::on_lock_all();
                tell();
            }
            given
        }
        Err(panic) => {
            if let Some(State { file, locks, .. }) = state.take() {
                *state = Some(State::open(file, locks.wrapping_add(1)));
            }
            drop(state);
            crate::sync::on_lock_all();
            tell();
            resume_unwind(panic)
        }
    }
}

pub(crate) fn with_client<T>(work: impl FnOnce(&mut Client<System>) -> Result<T>) -> Result<T> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        work(state.client.as_mut().map_err(|problem| *problem)?)
    })
}

pub(crate) fn with_client_raw<T>(
    work: impl FnOnce(&mut Client<System>) -> T,
) -> std::result::Result<T, y3p_client::Error> {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let before = state.as_ref().map(|state| state.locks);
    let run = || {
        if let Some(state) = state.as_mut() {
            state.look_at_time();
        }
        let is_late = before != state.as_ref().map(|state| state.locks);
        let result = match state.as_mut() {
            None => Err(y3p_client::Error::NoDatabase),
            Some(State {
                client: Ok(client), ..
            }) => Ok(work(client)),
            Some(State {
                client: Err(problem),
                ..
            }) => Err(client_error(*problem)),
        };
        (result, is_late)
    };
    match catch_unwind(AssertUnwindSafe(run)) {
        Ok((result, is_late)) => {
            drop(state);
            if is_late {
                crate::sync::on_lock_all();
                tell();
            }
            result
        }
        Err(panic) => {
            if let Some(State { file, locks, .. }) = state.take() {
                *state = Some(State::open(file, locks.wrapping_add(1)));
            }
            drop(state);
            crate::sync::on_lock_all();
            tell();
            resume_unwind(panic)
        }
    }
}

fn client_error(problem: Problem) -> y3p_client::Error {
    match problem {
        Problem::NoDatabase => y3p_client::Error::NoDatabase,
        Problem::LostDatabase => y3p_client::Error::LostDatabase,
        Problem::HasDatabase => y3p_client::Error::HasDatabase,
        Problem::DamagedDatabase => y3p_client::Error::DamagedDatabase,
        Problem::NewerDatabase => y3p_client::Error::NewerDatabase,
        Problem::Full => y3p_client::Error::Full,
        Problem::Busy => y3p_client::Error::Busy,
        _ => y3p_client::Error::Unavailable,
    }
}

pub(crate) fn is_vault_open(id: VaultId) -> bool {
    with_client(|client| Ok(client.is_open(id))).unwrap_or(false)
}

pub(crate) fn locks_count() -> Result<u64> {
    with_state(|state| Ok(state.as_ref().ok_or(Problem::NoDatabase)?.locks))
}

pub(crate) fn ensure_database() -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        if let Err(Problem::NoDatabase) = state.client {
            let store = match Store::create(&state.file) {
                Err(y3p_client::Error::HasDatabase) => Store::open(&state.file),
                made => made,
            };
            let mut client = Client::new(store?, System);
            client.save_settings(&state.settings.write())?;
            state.client = Ok(client);
        }
        Ok(())
    })
}

pub(crate) fn keep_joined_db(
    locks: u64,
    has_password: bool,
    kit_id: Option<String>,
    save: impl FnOnce(&mut Client<System>) -> Result<VaultId>,
) -> Result<VaultId> {
    ensure_database()?;
    let (id, stayed_open) = with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let id = save(client)?;
        if has_password {
            let _ = client.password_typed(id);
        }
        let confirmed = kit_id
            .as_deref()
            .map(|kit| client.confirm_kit(id, kit))
            .transpose();
        let stayed_open = locks == state.locks && confirmed.is_ok();
        if !stayed_open {
            client.lock(id);
        } else {
            touch();
        }
        confirmed?;
        Ok((id, stayed_open))
    })?;
    if stayed_open {
        watch_time(look_at_time);
        crate::sync::on_vault_opened(id);
    }
    tell();
    Ok(id)
}

/// Opens the database in this folder, unless that is done already.
pub fn start(folder: &str) -> Result<()> {
    with_state(|state| {
        let locks = match state {
            Some(
                State { client: Ok(_), .. }
                | State {
                    reading: Some(_), ..
                },
            ) => return Ok(()),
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
pub(crate) fn tell() {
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
pub fn places() -> Result<Vec<(VaultPlace, bool)>> {
    with_client(|client| {
        let places = client.places()?.into_iter();
        Ok(places
            .map(|place| (client.is_open(place.id), place))
            .map(|(is_open, place)| (place, is_open))
            .collect())
    })
}

fn place(client: &Client<System>, id: VaultId) -> Result<VaultPlace> {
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

/// A password can be asked for by both the app and Android at once.
static TRYING: Mutex<BTreeSet<VaultId>> = Mutex::new(BTreeSet::new());

struct Trying(VaultId);
impl Drop for Trying {
    fn drop(&mut self) {
        TRYING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.0);
    }
}

/// Counts the tries around `work`, which hashes what was typed.
pub(crate) fn try_typed<T>(
    id: VaultId,
    typed: &Typed<'_>,
    work: impl FnOnce() -> Result<T>,
) -> Result<T> {
    if !TRYING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(id)
    {
        return Err(Problem::TooSoon);
    }
    let _trying = Trying(id);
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
        if client.count_try(id, is_right).is_ok() && !is_right {
            state.waits.left(id, place(client, id)?.tries);
        }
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
        Ok(closed.open(&mut System, typed)?)
    })?;
    with_client(|client| {
        // Before the time is looked at again.
        client.enter(opened)?;
        touch();
        Ok(())
    })?;
    watch_time(look_at_time);
    crate::sync::on_vault_opened(id);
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

/// Check the old deadline under the same lock before extending it.
pub fn used() {
    let _ = with_state(|_| {
        touch();
        Ok(())
    });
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
                let _ = client.password_typed(id);
            }
            Ok(taken)
        })?;
        match taken {
            Err(y3p_client::Error::SavedSince) => {}
            taken => {
                let is_ok = taken.is_ok();
                if is_ok {
                    crate::sync::on_vault_edited(id);
                }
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
    let (asked, locks) = with_state(|state| {
        let state = state.as_ref().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_ref().map_err(|problem| *problem)?;
        Ok((client.ask(id)?, state.locks))
    })?;
    let new = try_typed(id, &typed, || {
        Ok(asked.new_fingerprint(&mut System, password)?)
    })?;
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        if state.locks != locks || !state.client.as_ref().is_ok_and(|client| client.is_open(id)) {
            return Err(Problem::NotOpen);
        }
        state.finger = Some((id, new));
        Ok(())
    })
}

pub fn cancel_fingerprint() {
    let _ = with_state(|state| {
        if let Some(state) = state {
            state.finger = None;
        }
        Ok(())
    });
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
pub fn fingerprint(id: VaultId) -> Result<Option<(Vec<u8>, u64)>> {
    with_state(|state| {
        let state = state.as_ref().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_ref().map_err(|problem| *problem)?;
        Ok(client.fingerprint(id)?.map(|sealed| (sealed, state.locks)))
    })
}

/// Whether the user has to type the password this time.
pub fn is_password_due(typed_at_ms: u64, reminder: Option<i32>) -> bool {
    let Some(limit) = reminder.and_then(|days| u64::try_from(days).ok()) else {
        return false;
    };
    let age = System.now_ms().abs_diff(typed_at_ms);
    age >= limit.saturating_mul(86_400_000)
}

pub fn unlock_with_fingerprint(id: VaultId, secret: &FingerSecret, locks: u64) -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        if state.locks != locks {
            return Err(Problem::NotOpen);
        }
        let typed_at = place(client, id)?.typed_at_ms;
        if is_password_due(typed_at, state.settings.password_reminder) {
            return Err(Problem::WrongCredential);
        }
        client.open_with_fingerprint(id, secret)?;
        touch();
        Ok(())
    })?;
    watch_time(look_at_time);
    crate::sync::on_vault_opened(id);
    tell();
    Ok(())
}

/// Something quick to read.
pub fn with_found<T>(
    look: impl FnOnce(&Client<System>) -> std::result::Result<T, y3p_client::Error>,
) -> Result<T> {
    with_client(|client| Ok(look(client)?))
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
    crate::sync::on_lock_all();
    tell();
}

/// The number of locks until now, for [`keep`]. Before the slow part: what counts is the look when it
/// is saved. `id`: the vault, if it has one yet.
pub(crate) fn before_keeping(id: Option<VaultId>) -> Result<u64> {
    with_state(|state| {
        let state = state.as_ref().ok_or(Problem::NoDatabase)?;
        match &state.client {
            Ok(client) => match id {
                Some(id) => match client.whose(id)? {
                    Whose::Removed => Err(Problem::Removed),
                    Whose::Here => Err(Problem::HasVault),
                    Whose::New => Ok(state.locks),
                },
                None => Ok(state.locks),
            },
            Err(Problem::NoDatabase) => Ok(state.locks),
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
    let kept = keep(|client| client.keep(vault), locks, true, None);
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
    let kit = change(id, None, |vault, env| vault.new_kit(env, approval, kind))?;
    Ok(kit)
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
    /// The one that the user has, if it still opens the vault here
    pub in_hand: Option<KitInHand>,
    pub pending: Pending,
    pub backup: Option<Backup>,
}

pub fn safety(id: VaultId) -> Result<Safety> {
    with_client(|client| {
        Ok(Safety {
            kit: client.read(id, |vault, _| Ok(vault.kit()))?,
            has_kit: client.has_kit(id)?,
            in_hand: client.kit_in_hand(id)?,
            pending: client.pending(id)?,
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

/// Changes an open vault and saves it, with the end of this draft.
pub fn change<T>(
    id: VaultId,
    draft: Option<DraftId>,
    work: impl FnOnce(&mut Vault, &mut System) -> std::result::Result<T, y3p_core::Error>,
) -> Result<T> {
    let changed = with_client(|client| Ok(client.change(id, draft, work)?));
    if changed.is_ok() {
        crate::sync::on_vault_edited(id);
    }
    // Also after an error: it can be saved all the same.
    tell();
    changed
}

/// See `Client::save_form`.
pub fn save_form(id: VaultId, draft: DraftId, gone: Option<IfGone>) -> Result<FormAnswer> {
    let saved = with_client(|client| Ok(client.save_form(id, draft, gone)?));
    if matches!(saved, Ok(FormAnswer::Saved(_))) {
        crate::sync::on_vault_edited(id);
    }
    // Also after an error: it can be saved all the same.
    tell();
    saved
}

/// Everything about drafts that is quick and changes nothing in the vault.
pub fn with_drafts<T>(work: impl FnOnce(&mut Client<System>) -> Result<T>) -> Result<T> {
    with_client(work)
}

/// Gives whether it is saved and open now. Otherwise a later version made it, and it is open only to read:
/// [`reading`].
pub fn restore(backup: &[u8], typed: &Kit, password: &str, device_name: &str) -> Result<bool> {
    let id = vault_of(backup)?;
    let locks = before_keeping(Some(id))?;
    let credential = match typed {
        Kit::Normal(code) => Credential::Recovery(code),
        Kit::Strict(secret) => Credential::Password { password, secret },
    };
    let clock = ClockReport::default();
    let new = match Vault::restore_backup(&mut System, backup, credential, device_name, clock)? {
        y3p_core::Restored::New(new) => *new,
        y3p_core::Restored::ReadOnly(vault) => {
            read_only(*vault, locks)?;
            return Ok(false);
        }
    };
    let is_strict = matches!(typed, Kit::Strict(_));
    // Who typed it has it. A strict one still opens a vault that has a normal one now.
    let kit = { new.vault.kit() }.filter(|kit| (kit.kind == KitKind::Strict) == is_strict);
    let kept = keep(|client| client.keep_restored(new), locks, is_strict, kit);
    // Also after an error: it can be saved all the same.
    tell();
    kept?;
    Ok(true)
}

/// Saves it. It stays open, unless something was locked since `locks` was read.
/// `has_password`: the user has just typed it. `kit`: the one that the user has.
pub(crate) fn keep(
    save: impl FnOnce(&mut Client<System>) -> std::result::Result<VaultId, y3p_client::Error>,
    locks: u64,
    has_password: bool,
    kit: Option<KitInfo>,
) -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        if let Err(Problem::NoDatabase) = state.client {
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
        let id = save(client)?;
        if has_password {
            let _ = client.password_typed(id);
        }
        let confirmed = kit.map(|kit| client.confirm_kit(id, &kit.id)).transpose();
        if locks != state.locks || confirmed.is_err() {
            client.lock(id);
        } else {
            touch();
        }
        confirmed?;
        Ok(())
    })?;
    watch_time(look_at_time);
    Ok(())
}

pub fn read<T>(
    id: VaultId,
    look: impl FnOnce(&Vault, &System) -> std::result::Result<T, y3p_core::Error>,
) -> Result<T> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        match &state.reading {
            // Nothing else of this vault is open then.
            Some(vault) if vault.id() == id => Ok(look(vault, &System)?),
            _ => {
                let client = state.client.as_mut().map_err(|problem| *problem)?;
                Ok(client.read(id, look)?)
            }
        }
    })
}

pub fn write_id(id: &[u8; 16]) -> String {
    format!("{:032x}", u128::from_be_bytes(*id))
}

pub fn read_id(text: &str) -> Result<[u8; 16]> {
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

/// Hash outside the shared state. Only this request gets the key.
pub fn vault_lock(id: VaultId, password: &str) -> Result<y3p_core::Lock> {
    let typed = Typed::Password(password);
    let asked = with_client(|client| Ok(client.ask(id)?))?;
    let approval = try_typed(id, &typed, || Ok(asked.approve(typed)?))?;
    Ok(approval.into_lock())
}

pub fn lock_with_fingerprint(
    id: VaultId,
    secret: &FingerSecret,
    locks: u64,
) -> Result<y3p_core::Lock> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        if state.locks != locks {
            return Err(Problem::NotOpen);
        }
        let typed_at = place(client, id)?.typed_at_ms;
        if is_password_due(typed_at, state.settings.password_reminder) {
            return Err(Problem::WrongCredential);
        }
        Ok(client.lock_with_fingerprint(id, secret)?)
    })
}

pub fn is_backed_up(id: VaultId) -> bool {
    with_client(|client| {
        let backup = client.backup(id)?;
        if matches!(
            backup.map(|backup| backup.lacks()),
            Some(y3p_client::Lacks::Nothing)
        ) {
            return Ok(true);
        }
        if !client.has_kit(id)? {
            return Ok(false);
        }
        client.save_synced(id, |saving| {
            if saving.vault.is_removed() {
                return Ok::<_, Problem>(false);
            }
            let Some(kit_id) = saving.vault.kit().map(|kit| kit.id) else {
                return Ok(false);
            };
            let Some(sync) = saving.sync.as_ref() else {
                return Ok(false);
            };
            if !sync.is_read_back() {
                return Ok(false);
            }
            let Some(copy) = sync.copy.as_ref() else {
                return Ok(false);
            };
            if copy.sent.kit.as_deref() != Some(kit_id.as_str()) {
                return Ok(false);
            }
            let Ok(plain) = y3p_core::open_local(
                saving.vault.key(),
                id,
                saving.vault.device(),
                y3p_core::LocalPurpose::Draft,
                &copy.mark,
            ) else {
                return Ok(false);
            };
            let changed = saving.vault.changed_since(&plain)?;
            Ok(changed.important.is_empty() && changed.others == 0)
        })
    })
    .unwrap_or(false)
}

pub fn entry_key(
    id: VaultId,
    entry: y3p_core::EntryId,
    password: &str,
) -> Result<y3p_core::EntryLock> {
    let typed = Typed::Password(password);
    let asked = with_client(|client| Ok(client.ask(id)?))?;
    let approval = try_typed(id, &typed, || Ok(asked.approve(typed)?))?;
    Ok(approval.into_lock().entry(entry))
}

pub fn move_entry(from: VaultId, entry: y3p_core::EntryId, to: VaultId) -> Result<(bool, bool)> {
    let result = with_client(|client| Ok(client.move_entry(from, entry, to)?));
    if result.is_ok() {
        crate::sync::on_vault_edited(from);
        crate::sync::on_vault_edited(to);
    }
    tell();
    result
}

/// Only the page that started a transfer can continue it, even after a lock and another unlock.
struct Transfer {
    token: i64,
    id: VaultId,
    import: y3p_client::Import,
    plain: Option<zeroize::Zeroizing<Vec<u8>>>,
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
) -> Result<y3p_client::ImportOutcome> {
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
        let draft = import
            .take_form()
            .map(|form| client.keep_form(job.id, None, &form))
            .transpose()?;
        let draft = draft.map(|id| write_id(&id.0));
        Ok(crate::dart::transfer::reviewed(import, rows, draft))
    })
}

pub fn add_import(token: i64, chosen: &[u32]) -> Result<usize> {
    let mut vault_id = None;
    let result = transfer(token, |job, client| {
        vault_id = Some(job.id);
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
    if result.is_ok()
        && let Some(id) = vault_id
    {
        crate::sync::on_vault_edited(id);
    }
    tell();
    result
}

#[cfg(test)]
pub fn stop() {
    crate::sync::on_lock_all();
    with_state(|state| {
        *state = None;
        Ok(())
    })
    .unwrap();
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

fn prune_saves(saves: &mut Vec<PendingSave>) {
    let now = Instant::now();
    saves.retain(|item| now.saturating_duration_since(item.created) < SAVE_TTL);
}

fn norm_account(text: &str) -> String {
    text.trim().to_lowercase()
}

fn matching_entry(
    entries: &[EntrySummary],
    origin: &str,
    account: Option<&str>,
) -> (Option<EntrySummary>, bool) {
    let target = account.map(norm_account).unwrap_or_default();
    let fitting: Vec<&EntrySummary> = entries
        .iter()
        .filter(|entry| {
            entry.in_trash.is_none()
                && !entry.locked
                && entry.has_password
                && y3p_client::fits_website(&entry.websites, origin)
        })
        .collect();
    if target.is_empty() {
        return match fitting.as_slice() {
            [only] => (Some((*only).clone()), false),
            [] => (None, false),
            _ => (None, true),
        };
    }
    (
        fitting
            .into_iter()
            .find(|entry| {
                entry
                    .account
                    .as_ref()
                    .is_some_and(|have| norm_account(have) == target)
            })
            .cloned(),
        false,
    )
}

fn has_locked_match(client: &mut Client<System>, origin: &str, account: Option<&str>) -> bool {
    let Ok(ids) = client.places() else {
        return false;
    };
    let target = account.map(norm_account).unwrap_or_default();
    for place in ids {
        if !client.is_open(place.id) {
            continue;
        }
        let found = client.read(place.id, |vault, _| {
            Ok(vault.list().into_iter().any(|entry| {
                if entry.in_trash.is_some()
                    || !entry.locked
                    || !y3p_client::fits_website(&entry.websites, origin)
                {
                    return false;
                }
                let have = entry
                    .account
                    .as_deref()
                    .map(|text| norm_account(text))
                    .unwrap_or_default();
                target.is_empty() || have.is_empty() || have == target
            }))
        });
        if matches!(found, Ok(true)) {
            return true;
        }
    }
    false
}

fn already_saved(
    client: &mut Client<System>,
    origin: &str,
    account: Option<&str>,
    pw: &str,
) -> bool {
    let Ok(ids) = client.places() else {
        return false;
    };
    let target = account.map(norm_account).unwrap_or_default();
    for place in ids {
        if !client.is_open(place.id) {
            continue;
        }
        let found = client.read(place.id, |vault, _| {
            for entry in vault.list() {
                if entry.in_trash.is_some()
                    || entry.locked
                    || !entry.has_password
                    || !y3p_client::fits_website(&entry.websites, origin)
                {
                    continue;
                }
                if !target.is_empty() {
                    let have = entry
                        .account
                        .as_deref()
                        .map(|text| norm_account(text))
                        .unwrap_or_default();
                    if have != target {
                        continue;
                    }
                }
                if let Ok(versions) = vault.reveal(entry.id, HistoryField::Password)
                    && versions
                        .iter()
                        .any(|version| version.current && !version.locked && *version.value == *pw)
                {
                    return Ok(true);
                }
            }
            Ok(false)
        });
        if matches!(found, Ok(true)) {
            return true;
        }
    }
    false
}

fn origin_name(origin: &str) -> String {
    let without_scheme = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
        .unwrap_or(origin);
    without_scheme
        .split(':')
        .next()
        .unwrap_or(without_scheme)
        .to_owned()
}

fn save_into_vault(
    client: &mut Client<System>,
    id: VaultId,
    origin: &str,
    account: Option<&str>,
    password: &str,
) -> Result<()> {
    let is_read_only = client.read(id, |vault, _| Ok(vault.is_read_only()))?;
    if is_read_only {
        return Err(Problem::ReadOnly);
    }
    client.change(id, None, |vault, env| {
        if let (Some(entry), false) = matching_entry(&vault.list(), origin, account) {
            return vault.edit(
                env,
                entry.id,
                vec![Edit::Password(password.to_owned().into())],
            );
        }
        let mut edits = vec![
            Edit::Name(origin_name(origin).into()),
            Edit::Password(password.to_owned().into()),
            Edit::AddWebsite {
                address: origin.to_owned().into(),
                subdomains: false,
            },
        ];
        if let Some(account) = account.map(str::trim).filter(|text| !text.is_empty()) {
            edits.push(Edit::Account(Some(account.to_owned().into())));
        }
        vault.add_entry(env, EntryType::Password, edits).map(drop)
    })?;
    Ok(())
}

pub fn prepare_save_login(
    origin: &str,
    account: Option<String>,
    password: String,
) -> Result<SavePlan> {
    let password = Zeroizing::new(password);
    let account = account.map(Zeroizing::new);
    let Some(origin) = y3p_client::website_address(origin) else {
        return Err(Problem::InvalidValue);
    };
    if password.is_empty() || password.chars().count() > 1000 {
        return Err(Problem::InvalidValue);
    }
    let mut saved_vault = None;
    let mut started_timer = false;
    let result = with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        prune_saves(&mut state.pending_saves);
        let captured_while_open = state.has_open();
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let account_ref = account.as_deref().map(String::as_str);
        if has_locked_match(client, &origin, account_ref)
            || already_saved(client, &origin, account_ref, &password)
        {
            return Ok(SavePlan::AlreadySaved);
        }
        let mut writable = Vec::new();
        for place in client.places()? {
            if client.is_open(place.id)
                && client
                    .read(place.id, |vault, _| Ok(!vault.is_read_only()))
                    .unwrap_or(false)
            {
                writable.push(place.id);
            }
        }
        let account_empty = account_ref.is_none_or(|text| text.trim().is_empty());
        if let [only] = writable.as_slice() {
            let (matched, ambiguous) = client
                .read(*only, |vault, _| {
                    Ok(matching_entry(&vault.list(), &origin, account_ref))
                })
                .unwrap_or((None, true));
            if !account_empty && matched.is_none() && !ambiguous {
                save_into_vault(client, *only, &origin, account_ref, &password)?;
                saved_vault = Some(*only);
                return Ok(SavePlan::Saved);
            }
        }
        let mut bytes = [0u8; 8];
        System.fill_random(&mut bytes)?;
        let token = i64::from_be_bytes(bytes) & i64::MAX;
        let token = if token == 0 { 1 } else { token };
        if state.pending_saves.len() >= MAX_PENDING_SAVES {
            state.pending_saves.remove(0);
        }
        state.pending_saves.push(PendingSave {
            token,
            origin,
            account,
            password,
            captured_while_open,
            created: Instant::now(),
        });
        started_timer = true;
        Ok(SavePlan::Ask { token })
    })?;
    if started_timer {
        watch_time(look_at_time);
    }
    if let Some(id) = saved_vault {
        crate::sync::on_vault_edited(id);
        tell();
    }
    Ok(result)
}

pub fn preview_save_login(token: i64, vault: Option<VaultId>) -> Result<SavePreview> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        prune_saves(&mut state.pending_saves);
        let found = state
            .pending_saves
            .iter()
            .find(|item| item.token == token)
            .ok_or(Problem::NotFound)?;
        let (is_update, entry_name) = match (vault, state.client.as_mut()) {
            (Some(id), Ok(client)) if client.is_open(id) => client
                .read(id, |v, _| {
                    let (matched, _) = matching_entry(
                        &v.list(),
                        &found.origin,
                        found.account.as_deref().map(String::as_str),
                    );
                    Ok(match matched {
                        Some(entry) => (true, Some(entry.name.to_string())),
                        None => (false, None),
                    })
                })
                .unwrap_or((false, None)),
            _ => (false, None),
        };
        Ok(SavePreview {
            origin: found.origin.clone(),
            account: found.account.as_deref().cloned(),
            is_update,
            entry_name,
        })
    })
}

pub fn commit_save_login(token: i64, vault: VaultId) -> Result<()> {
    let mut did_save = false;
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        prune_saves(&mut state.pending_saves);
        let index = state
            .pending_saves
            .iter()
            .position(|item| item.token == token)
            .ok_or(Problem::NotFound)?;
        let pending = state.pending_saves.remove(index);
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        if !client.is_open(vault) {
            state.pending_saves.push(pending);
            return Err(Problem::NotOpen);
        }
        let account_ref = pending.account.as_deref().map(String::as_str);
        if has_locked_match(client, &pending.origin, account_ref)
            || already_saved(client, &pending.origin, account_ref, &pending.password)
        {
            return Ok(());
        }
        if let Err(problem) = save_into_vault(
            client,
            vault,
            &pending.origin,
            account_ref,
            &pending.password,
        ) {
            state.pending_saves.push(pending);
            return Err(problem);
        }
        did_save = true;
        Ok(())
    })?;
    if did_save {
        crate::sync::on_vault_edited(vault);
        tell();
    }
    Ok(())
}

pub fn cancel_save_login(token: i64) {
    let _ = with_state(|state| {
        if let Some(state) = state {
            state.pending_saves.retain(|item| item.token != token);
        }
        Ok(())
    });
}

pub fn writable_open_vaults() -> Result<Vec<VaultPlace>> {
    with_client(|client| {
        let mut out = Vec::new();
        for place in client.places()? {
            if client.is_open(place.id)
                && client
                    .read(place.id, |vault, _| Ok(!vault.is_read_only()))
                    .unwrap_or(false)
            {
                out.push(place);
            }
        }
        Ok(out)
    })
}
