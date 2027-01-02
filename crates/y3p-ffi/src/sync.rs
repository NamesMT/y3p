//! Background sync workers, HTTP bridge adapter, and transient sync state (questions, joining,
//! storage update previews).
//!
//! Lock ordering: NEVER hold `SYNC_RUNTIME` while acquiring `STATE` or doing network I/O; NEVER
//! hold `STATE` while acquiring `SYNC_RUNTIME` or doing network I/O.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use y3p_client::{Client, System};
use y3p_core::{Env, VaultId};
use y3p_sync::{
    Answer, App, Http, Joining, NoAnswer, NoLogins, Question, Request, Stop, Synced, Syncing,
    Timing, Update, Vaults,
};

use crate::kotlin::{HttpBridge, HttpFail, HttpHeader, HttpOutcome, HttpRequest};
use crate::state;

/// Delay before uploading after a local edit, matching the web/extension cadence.
const EDIT_DELAY_MS: u64 = 2_000;
const MAX_IDLE_WAIT: Duration = Duration::from_secs(30);

pub(crate) struct FfiVaults {}

impl Vaults for FfiVaults {
    type Env = System;

    fn env(&self) -> System {
        System
    }

    fn with<T>(&self, work: impl FnOnce(&mut Client<System>) -> T) -> Result<T, y3p_client::Error> {
        state::with_client_raw(work)
    }
}

pub(crate) struct BridgeHttp {}

struct ActiveHttp {
    token: u64,
    stop: Stop,
}

static FFI_VAULTS: FfiVaults = FfiVaults {};
static BRIDGE_HTTP: BridgeHttp = BridgeHttp {};
static NO_LOGINS: NoLogins = NoLogins;

static HTTP_BRIDGE: Mutex<Option<Arc<dyn HttpBridge>>> = Mutex::new(None);
#[cfg(test)]
static TEST_HTTP: Mutex<Option<Arc<dyn Http>>> = Mutex::new(None);
static NEXT_HTTP_TOKEN: AtomicU64 = AtomicU64::new(1);
static ACTIVE_HTTP: Mutex<Vec<ActiveHttp>> = Mutex::new(Vec::new());

static NEXT_OP_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);
static SYNC_RUNTIME: Mutex<Option<SyncRuntime>> = Mutex::new(None);

struct VaultWorker {
    run_id: u64,
    stop: Stop,
    timing: Timing,
    is_syncing: bool,
    is_uploading: bool,
    listener_running: bool,
    wake: Arc<(Mutex<bool>, Condvar)>,
    listen_wake: Arc<(Mutex<bool>, Condvar)>,
}

#[derive(Default)]
struct SyncRuntime {
    workers: BTreeMap<VaultId, VaultWorker>,
    questions: BTreeMap<VaultId, Question>,
    joining: BTreeMap<i64, Joining<'static, FfiVaults>>,
    updates: BTreeMap<i64, (VaultId, Update)>,
    op_stops: Vec<(u64, Option<VaultId>, Stop)>,
}

pub(crate) struct WorkerSnapshot {
    pub is_syncing: bool,
    pub is_uploading: bool,
    pub status: Option<y3p_sync::Status>,
    pub has_question: bool,
}

pub(crate) struct OpGuard {
    id: u64,
    pub stop: Stop,
}

impl Drop for OpGuard {
    fn drop(&mut self) {
        let mut guard = SYNC_RUNTIME.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(runtime) = guard.as_mut() {
            runtime.op_stops.retain(|(id, _, _)| *id != self.id);
        }
    }
}

fn with_runtime<T>(work: impl FnOnce(&mut SyncRuntime) -> T) -> T {
    let mut guard = SYNC_RUNTIME.lock().unwrap_or_else(PoisonError::into_inner);
    let runtime = guard.get_or_insert_with(SyncRuntime::default);
    work(runtime)
}

pub(crate) fn app() -> App<'static, FfiVaults> {
    App {
        vaults: &FFI_VAULTS,
        http: &BRIDGE_HTTP,
        logins: &NO_LOGINS,
    }
}

pub(crate) fn set_http_bridge(bridge: Arc<dyn HttpBridge>) {
    *HTTP_BRIDGE.lock().unwrap_or_else(PoisonError::into_inner) = Some(bridge);
}

#[cfg(test)]
pub(crate) fn set_test_http(http: Option<Arc<dyn Http>>) {
    *TEST_HTTP.lock().unwrap_or_else(PoisonError::into_inner) = http;
}

pub(crate) fn has_network() -> bool {
    #[cfg(test)]
    if TEST_HTTP
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()
    {
        return true;
    }
    let bridge = HTTP_BRIDGE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    bridge.is_none_or(|bridge| bridge.has_network())
}

fn remove_active_http(token: u64) {
    ACTIVE_HTTP
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|item| item.token != token);
}

fn cancel_stopped_http() {
    let tokens: Vec<u64> = {
        let active = ACTIVE_HTTP.lock().unwrap_or_else(PoisonError::into_inner);
        active
            .iter()
            .filter(|item| item.stop.is_stopped())
            .map(|item| item.token)
            .collect()
    };
    if tokens.is_empty() {
        return;
    }
    let bridge = HTTP_BRIDGE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if let Some(bridge) = bridge {
        for token in tokens {
            bridge.cancel(token);
        }
    }
}

impl Http for BridgeHttp {
    fn send(&self, request: &Request<'_>, stop: &Stop) -> Result<Answer, NoAnswer> {
        #[cfg(test)]
        {
            let test_http = TEST_HTTP
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            if let Some(test_http) = test_http {
                return test_http.send(request, stop);
            }
        }
        let bridge = HTTP_BRIDGE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let Some(bridge) = bridge else {
            return Err(NoAnswer::Offline);
        };
        if stop.is_stopped() {
            return Err(NoAnswer::Stopped);
        }
        let token = NEXT_HTTP_TOKEN.fetch_add(1, Ordering::Relaxed);
        {
            ACTIVE_HTTP
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(ActiveHttp {
                    token,
                    stop: stop.clone(),
                });
        }
        if stop.is_stopped() {
            remove_active_http(token);
            return Err(NoAnswer::Stopped);
        }
        let req = HttpRequest {
            method: request.method.to_owned(),
            url: request.url.to_owned(),
            headers: request
                .headers
                .iter()
                .map(|(name, value)| HttpHeader {
                    name: (*name).to_owned(),
                    value: value.as_str().to_owned(),
                })
                .collect(),
            body: request.body.to_vec(),
            most: u64::try_from(request.most).unwrap_or(u64::MAX),
            wait_ms: u64::try_from(request.wait.as_millis()).unwrap_or(u64::MAX),
            longest_ms: u64::try_from(request.longest.as_millis()).unwrap_or(u64::MAX),
            token,
        };
        let outcome = bridge.send(req);
        remove_active_http(token);
        if stop.is_stopped() {
            return Err(NoAnswer::Stopped);
        }
        match outcome {
            HttpOutcome::Answer(answer) => Ok(Answer {
                status: answer.status,
                headers: answer
                    .headers
                    .into_iter()
                    .map(|header| (header.name, header.value))
                    .collect(),
                body: answer.body,
            }),
            HttpOutcome::Fail(HttpFail::Offline) => Err(NoAnswer::Offline),
            HttpOutcome::Fail(HttpFail::Slow) => Err(NoAnswer::Slow),
            HttpOutcome::Fail(HttpFail::Stopped) => Err(NoAnswer::Stopped),
        }
    }
}

pub(crate) fn register_op(vault: Option<VaultId>) -> OpGuard {
    let id = NEXT_OP_ID.fetch_add(1, Ordering::Relaxed);
    let stop = Stop::default();
    with_runtime(|runtime| runtime.op_stops.push((id, vault, stop.clone())));
    OpGuard { id, stop }
}

pub(crate) fn next_handle() -> i64 {
    let raw = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed) & (i64::MAX.cast_unsigned());
    i64::try_from(raw).unwrap_or(1).max(1)
}

fn random_u64() -> u64 {
    let mut bytes = [0u8; 8];
    let _ = System.fill_random(&mut bytes);
    u64::from_le_bytes(bytes)
}

fn notify(wake: &(Mutex<bool>, Condvar)) {
    let (flag, cond) = wake;
    let mut woken = flag.lock().unwrap_or_else(PoisonError::into_inner);
    *woken = true;
    cond.notify_all();
}

fn wait_for(wake: &(Mutex<bool>, Condvar), duration: Duration) {
    let (flag, cond) = wake;
    let guard = flag.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut guard, _) = cond
        .wait_timeout_while(guard, duration, |woken| !*woken)
        .unwrap_or_else(PoisonError::into_inner);
    *guard = false;
}

pub(crate) fn snapshot(id: VaultId) -> WorkerSnapshot {
    with_runtime(|runtime| {
        let worker = runtime.workers.get(&id);
        WorkerSnapshot {
            is_syncing: worker.is_some_and(|w| w.is_syncing),
            is_uploading: worker.is_some_and(|w| w.is_uploading),
            status: worker.and_then(|w| w.timing.status().cloned()),
            has_question: runtime.questions.contains_key(&id),
        }
    })
}

pub(crate) fn on_vault_opened(id: VaultId) {
    let already_running = with_runtime(|runtime| {
        runtime
            .workers
            .get(&id)
            .is_some_and(|worker| !worker.stop.is_stopped())
    });
    if already_running {
        return;
    }
    let has_sync = Syncing::new(app(), id, &Stop::default())
        .and_then(|sync| sync.view())
        .is_ok_and(|view| view.is_some());
    if !has_sync || !state::is_vault_open(id) {
        return;
    }
    let spawned = with_runtime(|runtime| {
        if runtime
            .workers
            .get(&id)
            .is_some_and(|worker| !worker.stop.is_stopped())
        {
            return None;
        }
        let run_id = NEXT_OP_ID.fetch_add(1, Ordering::Relaxed);
        let stop = Stop::default();
        let wake = Arc::new((Mutex::new(false), Condvar::new()));
        let listen_wake = Arc::new((Mutex::new(false), Condvar::new()));
        let timing = Timing::new(System.now_ms(), EDIT_DELAY_MS);
        runtime.workers.insert(
            id,
            VaultWorker {
                run_id,
                stop: stop.clone(),
                timing,
                is_syncing: false,
                is_uploading: false,
                listener_running: false,
                wake: Arc::clone(&wake),
                listen_wake,
            },
        );
        Some((run_id, stop, wake))
    });
    if let Some((run_id, stop, wake)) = spawned {
        let _ = thread::Builder::new()
            .name("y3p-sync".to_owned())
            .spawn(move || run_worker(id, run_id, stop, wake));
    }
}

pub(crate) fn on_vault_edited(id: VaultId) {
    let wake = with_runtime(|runtime| {
        let worker = runtime.workers.get_mut(&id)?;
        worker.timing.edited(System.now_ms());
        Some(Arc::clone(&worker.wake))
    });
    if let Some(wake) = wake {
        notify(&wake);
    }
}

pub(crate) fn on_network_available() {
    let wakes: Vec<_> = with_runtime(|runtime| {
        let now = System.now_ms();
        runtime
            .workers
            .values_mut()
            .map(|worker| {
                worker.timing.reconnected(now);
                Arc::clone(&worker.wake)
            })
            .collect()
    });
    for wake in wakes {
        notify(&wake);
    }
}

pub(crate) fn on_manual_result(id: VaultId, result: &Result<Synced, y3p_sync::Error>) {
    let online = has_network();
    let wake = with_runtime(|runtime| {
        let worker = runtime.workers.get_mut(&id)?;
        worker
            .timing
            .end(System.now_ms(), result, online, random_u64());
        Some(Arc::clone(&worker.wake))
    });
    if let Some(wake) = wake {
        notify(&wake);
    }
    state::tell();
}

pub(crate) fn on_answered(id: VaultId) {
    let wake = with_runtime(|runtime| {
        let worker = runtime.workers.get_mut(&id)?;
        worker.timing.answered(System.now_ms());
        Some(Arc::clone(&worker.wake))
    });
    if let Some(wake) = wake {
        notify(&wake);
    }
}

pub(crate) fn on_vault_closed(id: VaultId) {
    let worker = with_runtime(|runtime| {
        runtime.questions.remove(&id);
        runtime.updates.retain(|_, (vault, _)| *vault != id);
        for (_, vault, stop) in &runtime.op_stops {
            if *vault == Some(id) {
                stop.stop();
            }
        }
        runtime.workers.remove(&id)
    });
    if let Some(worker) = worker {
        worker.stop.stop();
        notify(&worker.wake);
        notify(&worker.listen_wake);
    }
    cancel_stopped_http();
}

pub(crate) fn on_lock_all() {
    let wakes: Vec<_> = with_runtime(|runtime| {
        for (_, _, stop) in &runtime.op_stops {
            stop.stop();
        }
        runtime.questions.clear();
        runtime.joining.clear();
        runtime.updates.clear();
        let workers: Vec<_> = std::mem::take(&mut runtime.workers).into_values().collect();
        workers
            .into_iter()
            .flat_map(|worker| {
                worker.stop.stop();
                [worker.wake, worker.listen_wake]
            })
            .collect()
    });
    for wake in wakes {
        notify(&wake);
    }
    cancel_stopped_http();
}

pub(crate) fn store_question(id: VaultId, question: Question, stop: &Stop) -> bool {
    with_runtime(|runtime| {
        if stop.is_stopped() {
            return false;
        }
        runtime.questions.insert(id, question);
        true
    })
}

pub(crate) fn take_question(id: VaultId) -> Option<Question> {
    with_runtime(|runtime| runtime.questions.remove(&id))
}

pub(crate) fn store_joining(token: i64, joining: Joining<'static, FfiVaults>, stop: &Stop) -> bool {
    with_runtime(|runtime| {
        if stop.is_stopped() {
            return false;
        }
        runtime.joining.insert(token, joining);
        true
    })
}

pub(crate) fn take_joining(token: i64) -> Option<Joining<'static, FfiVaults>> {
    with_runtime(|runtime| runtime.joining.remove(&token))
}

pub(crate) fn store_update(token: i64, vault: VaultId, update: Update, stop: &Stop) -> bool {
    with_runtime(|runtime| {
        if stop.is_stopped() {
            return false;
        }
        runtime.updates.insert(token, (vault, update));
        true
    })
}

pub(crate) fn take_update(token: i64) -> Option<(VaultId, Update)> {
    with_runtime(|runtime| runtime.updates.remove(&token))
}

fn run_worker(id: VaultId, run_id: u64, stop: Stop, wake: Arc<(Mutex<bool>, Condvar)>) {
    loop {
        if stop.is_stopped() || !state::is_vault_open(id) {
            break;
        }
        let next = with_runtime(|runtime| {
            let worker = runtime
                .workers
                .get_mut(&id)
                .filter(|w| w.run_id == run_id)?;
            let now = System.now_ms();
            let due = worker.timing.due_ms();
            match due {
                Some(at) if at <= now => {
                    let wish = worker.timing.begin(now);
                    worker.is_syncing = true;
                    worker.is_uploading = wish.upload;
                    Some(Ok(wish))
                }
                Some(at) => Some(Err(
                    Duration::from_millis(at.saturating_sub(now)).min(MAX_IDLE_WAIT)
                )),
                None => Some(Err(MAX_IDLE_WAIT)),
            }
        });
        let Some(step) = next else {
            break;
        };
        match step {
            Err(wait) => {
                wait_for(&wake, wait);
                continue;
            }
            Ok(wish) => {
                state::tell();
                let result = Syncing::new(app(), id, &stop).and_then(|sync| sync.sync(wish));
                let stop_worker =
                    matches!(result, Ok(Synced::Off) | Err(y3p_sync::Error::NotSynced));
                let online = if stop_worker { false } else { has_network() };
                let listener = with_runtime(|runtime| {
                    let worker = runtime
                        .workers
                        .get_mut(&id)
                        .filter(|w| w.run_id == run_id)?;
                    worker.is_syncing = false;
                    worker.is_uploading = false;
                    if stop_worker {
                        return None;
                    }
                    worker
                        .timing
                        .end(System.now_ms(), &result, online, random_u64());
                    if let Some(cursor) = worker.timing.listens()
                        && !worker.listener_running
                    {
                        worker.listener_running = true;
                        Some((cursor.map(str::to_owned), Arc::clone(&worker.listen_wake)))
                    } else {
                        None
                    }
                });
                state::tell();
                if stop_worker {
                    break;
                }
                if let Some((cursor, listen_wake)) = listener {
                    let stop_clone = stop.clone();
                    let wake_clone = Arc::clone(&wake);
                    let _ = thread::Builder::new()
                        .name("y3p-sync-listen".to_owned())
                        .spawn(move || {
                            run_listener(id, run_id, stop_clone, wake_clone, listen_wake, cursor);
                        });
                }
            }
        }
    }
    with_runtime(|runtime| {
        if runtime.workers.get(&id).is_some_and(|w| w.run_id == run_id) {
            runtime.workers.remove(&id);
        }
    });
}

fn run_listener(
    id: VaultId,
    run_id: u64,
    stop: Stop,
    wake: Arc<(Mutex<bool>, Condvar)>,
    listen_wake: Arc<(Mutex<bool>, Condvar)>,
    mut cursor: Option<String>,
) {
    loop {
        if stop.is_stopped() || !state::is_vault_open(id) {
            break;
        }
        let heard = Syncing::new(app(), id, &stop).and_then(|sync| sync.changed(cursor.as_deref()));
        if let Ok(Some(next_cursor)) = &heard {
            cursor = Some(next_cursor.clone());
        }
        let pause = with_runtime(|runtime| {
            let worker = runtime
                .workers
                .get_mut(&id)
                .filter(|w| w.run_id == run_id)?;
            let pause = worker.timing.heard(System.now_ms(), heard);
            Some(pause)
        });
        notify(&wake);
        let Some(Some(pause_ms)) = pause else {
            break;
        };
        wait_for(&listen_wake, Duration::from_millis(pause_ms));
    }
    with_runtime(|runtime| {
        if let Some(worker) = runtime.workers.get_mut(&id).filter(|w| w.run_id == run_id) {
            worker.listener_running = false;
        }
    });
}
