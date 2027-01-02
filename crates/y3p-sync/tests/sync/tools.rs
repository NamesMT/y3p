//! Devices, storage and a network that can fail.

use std::cell::Cell;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use std::{env, fs, thread};

use serde_json::Value;
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;
use y3p_client::{Client, Problem, S3Settings, Store, Typed};
use y3p_core::crypto::{HashSetting, RecoveryCode};
use y3p_core::test_tools::skip_argon2id;
use y3p_core::{
    ClockReport, Credential, DeviceId, Edit, EntryId, EntryType, Env, HistoryField, Kit, KitKind,
    NewVault, Vault, VaultId,
};
use y3p_server::{App as Served, Limits, Store as ServerStore, serve};
use y3p_sync::{
    Account, Answer, App, Cloud, Code, Error, Http, Logins, Made, NewPlace, NoAnswer, Request,
    Stop, Synced, Syncing, Wish,
};
use zeroize::Zeroizing;

pub const PASSWORD: &str = "invented words for a test";
pub const TYPED: Typed<'_> = Typed::Password(PASSWORD);
pub const NOW: Wish = Wish {
    upload: true,
    only_others: false,
};

pub fn text(text: &str) -> Zeroizing<String> {
    Zeroizing::new(text.to_owned())
}

thread_local! {
    static IS_REAL: Cell<bool> = const { Cell::new(false) };
}

/// From now on, this thread hashes passwords as others do, for files that others open.
pub fn hash_slowly() {
    IS_REAL.set(true);
}

pub fn hash_quickly() {
    skip_argon2id(!IS_REAL.get());
}

/// The clock of a test, for its devices and its server.
#[derive(Clone, Default)]
pub struct Clock(Arc<AtomicI64>);

impl Clock {
    pub fn advance(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Env for Clock {
    fn now_ms(&self) -> u64 {
        let ahead = self.0.load(Ordering::SeqCst);
        y3p_client::System.now_ms().saturating_add_signed(ahead)
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), y3p_core::Error> {
        y3p_client::System.fill_random(out)
    }
}

impl y3p_server::Env for Clock {
    fn now(&self) -> i64 {
        self.now_ms().try_into().unwrap()
    }

    fn random(&self, out: &mut [u8]) -> Result<(), y3p_server::Error> {
        y3p_server::System.random(out)
    }
}

/// A folder that is gone after the test.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn name(&self) -> &str {
        self.0.file_name().unwrap().to_str().unwrap()
    }

    pub fn new() -> Self {
        let mut name = [0; 8];
        y3p_client::System.fill_random(&mut name).unwrap();
        let path = env::temp_dir().join(format!("y3p-sync-{}", u64::from_le_bytes(name)));
        let mut folder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
        folder.create(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| Runtime::new().unwrap())
}

/// Our real server.
pub struct Server {
    pub address: String,
    folder: Folder,
    clock: Clock,
    task: Option<JoinHandle<()>>,
}

impl Server {
    pub fn start(clock: &Clock) -> Self {
        let mut server = Self {
            address: "http://127.0.0.1:0".to_owned(),
            folder: Folder::new(),
            clock: clock.clone(),
            task: None,
        };
        server.run();
        server
    }

    fn store(&self) -> ServerStore {
        // So many requests in so little time are no attack.
        let mut limits = Limits::default();
        limits.requests = 1_000_000;
        limits.joins = 1_000_000;
        limits.strangers = 1_000_000;
        let path = self.folder.0.join("y3p.sqlite");
        let store = ServerStore::open(&path, Arc::new(self.clock.clone()), limits);
        store.map_err(|_| "the server did not start").unwrap()
    }

    /// Also again after [`Server::kill`], at the same address.
    pub fn run(&mut self) {
        let app = Arc::new(Served::new(self.store(), vec![]));
        let address = self.address.strip_prefix("http://").unwrap().to_owned();
        let listener = runtime().block_on(async {
            loop {
                match tokio::net::TcpListener::bind(&address).await {
                    Ok(listener) => return listener,
                    Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
                }
            }
        });
        self.address = format!("http://{}", listener.local_addr().unwrap());
        self.task = Some(runtime().spawn(serve(listener, app, std::future::pending())));
    }

    /// Ends it in the middle of what it does.
    pub fn kill(&mut self) {
        let task = self.task.take().unwrap();
        task.abort();
        let _ = runtime().block_on(task);
    }

    pub fn invite(&self) -> Zeroizing<String> {
        let invite = self.store().invite().map_err(|_| "no invite").unwrap();
        text(&invite.0)
    }

    pub fn place(&self) -> NewPlace<'static> {
        NewPlace::Server {
            address: self.address.clone(),
            invite: self.invite(),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// The small S3, Google Drive and OneDrive of `tools/sync-lab`, in one process for all tests in this one.
pub struct Lab {
    pub s3: String,
    drive: String,
    one_drive: String,
    control: String,
    child: Child,
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Lab {
    pub fn start() -> Self {
        let script = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/sync-lab/src/run.ts"
        );
        let mut child = Command::new("node")
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("these tests need Node");
        let mut line = String::new();
        let out = child.stdout.take().unwrap();
        BufReader::new(out).read_line(&mut line).unwrap();
        let said: Value = serde_json::from_str(&line).unwrap();
        let address = |name: &str| said[name].as_str().unwrap().to_owned();
        Self {
            s3: address("s3"),
            drive: address("drive"),
            one_drive: address("oneDrive"),
            control: address("control"),
            child,
        }
    }

    pub fn settings(&self, folder: &str) -> S3Settings {
        S3Settings {
            address: text(&self.s3),
            region: text("eu-1"),
            bucket: text("vaults"),
            folder: text(folder),
            key_id: text("key"),
            secret: text("secret"),
            path_style: true,
        }
    }

    fn ask(&self, method: &'static str, path: &str, body: &[u8]) -> Value {
        let request = Request {
            method,
            url: &format!("{}/{path}", self.control),
            headers: vec![],
            body,
            most: 10_000_000,
            wait: Duration::from_secs(10),
            longest: Duration::from_secs(10),
        };
        let answer = send(&request).unwrap();
        serde_json::from_slice(&answer.body).unwrap()
    }

    /// The names of the objects in the S3.
    pub fn objects(&self, start: &str) -> Vec<String> {
        serde_json::from_value(self.ask("GET", start, b"")).unwrap()
    }

    pub fn object(&self, name: &str) -> Vec<u8> {
        let request = Request {
            method: "GET",
            url: &format!("{}/vaults/{name}", self.s3),
            headers: vec![],
            body: b"",
            most: 10_000_000,
            wait: Duration::from_secs(10),
            longest: Duration::from_secs(10),
        };
        send(&request).unwrap().body
    }

    pub fn put(&self, name: &str, bytes: &[u8]) {
        send(&Request {
            method: "PUT",
            url: &format!("{}/vaults/{name}", self.s3),
            headers: vec![],
            body: bytes,
            most: 1000,
            wait: Duration::from_secs(10),
            longest: Duration::from_secs(10),
        })
        .unwrap();
    }

    pub fn lose(&self, name: &str) -> bool {
        self.ask("DELETE", name, b"") == true
    }

    /// Settings of the fake S3, or `tokens`.
    pub fn set(&self, settings: &Value) {
        self.ask("POST", "", settings.to_string().as_bytes());
    }
}

/// What happens to a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    None,
    Busy,
    /// It never arrives.
    CutBefore,
    /// Only the answer gets lost.
    CutAfter,
    /// The device has given up, and it arrives later all the same.
    Late(Duration),
    /// The last answer to the same question.
    Old,
}

type Faults = Box<dyn FnMut(&Request<'_>) -> Fault + Send>;

/// Between the devices and every storage.
pub struct Wire {
    faults: Mutex<Faults>,
    /// Google and Microsoft, if there are any.
    clouds: Option<(String, String)>,
    before: Mutex<Vec<(String, Answer)>>,
    /// Those on their way that nobody waits for any more.
    pub late: Arc<AtomicUsize>,
    /// The token that counts, and how often somebody wanted a new one.
    pub token: Mutex<(String, usize)>,
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .max_idle_connections(0)
            .allow_non_standard_methods(true)
            .timeout_global(Some(Duration::from_secs(60)));
        config.build().new_agent()
    })
}

fn send(request: &Request<'_>) -> Result<Answer, NoAnswer> {
    let mut asked = ureq::http::Request::builder()
        .method(request.method)
        .uri(request.url);
    for (name, value) in &request.headers {
        asked = asked.header(*name, value.as_str());
    }
    let answered = if request.body.is_empty() && request.method == "GET" {
        agent().run(asked.body(()).unwrap())
    } else {
        agent().run(asked.body(request.body).unwrap())
    };
    let answer = answered.map_err(|error| match error {
        ureq::Error::Timeout(_) => NoAnswer::Slow,
        _ => NoAnswer::Offline,
    })?;
    let (parts, body) = answer.into_parts();
    let headers = parts.headers.iter().map(|(name, value)| {
        let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
        (name.to_string(), value)
    });
    let headers = headers.collect();
    let mut bytes = vec![];
    let most = request.most.try_into().unwrap();
    body.into_reader()
        .take(most)
        .read_to_end(&mut bytes)
        .map_err(|_| NoAnswer::Offline)?;
    Ok(Answer {
        status: parts.status.as_u16(),
        headers,
        body: bytes,
    })
}

impl Wire {
    pub fn new() -> Self {
        Self {
            faults: Mutex::new(Box::new(|_| Fault::None)),
            clouds: None,
            before: Mutex::default(),
            late: Arc::default(),
            token: Mutex::new(("token-1".to_owned(), 0)),
        }
    }

    pub fn with_clouds(lab: &Lab) -> Self {
        Self {
            clouds: Some((lab.drive.clone(), lab.one_drive.clone())),
            ..Self::new()
        }
    }

    /// From now on.
    pub fn fault(&self, faults: impl FnMut(&Request<'_>) -> Fault + Send + 'static) {
        *self.faults.lock().unwrap() = Box::new(faults);
    }

    pub fn heal(&self) {
        self.fault(|_| Fault::None);
    }

    /// Only the request with this number from now on, from 0. Gives how many there were.
    pub fn fault_at(&self, number: usize, fault: Fault) -> Arc<AtomicUsize> {
        let count = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&count);
        self.fault(move |_| {
            if counted.fetch_add(1, Ordering::SeqCst) == number {
                fault
            } else {
                Fault::None
            }
        });
        count
    }

    fn pass(&self, request: &Request<'_>) -> Result<Answer, NoAnswer> {
        let Some((drive, one_drive)) = &self.clouds else {
            return send(request);
        };
        let google = request.url.strip_prefix("https://www.googleapis.com");
        let (url, host) = if let Some(path) = google {
            (format!("{drive}{path}"), None)
        } else if let Some(rest) = request.url.strip_prefix("https://") {
            let (host, path) = rest.split_once('/').unwrap();
            (format!("{one_drive}/{path}"), Some(text(host)))
        } else {
            return send(request);
        };
        let host = host.map(|host| ("x-host", host));
        let headers = request.headers.iter().cloned().chain(host).collect();
        send(&Request {
            url: &url,
            headers,
            ..*request
        })
    }
}

impl Http for Wire {
    fn send(&self, request: &Request<'_>, _: &Stop) -> Result<Answer, NoAnswer> {
        let fault = (self.faults.lock().unwrap())(request);
        let question = format!("{} {}", request.method, request.url);
        match fault {
            Fault::Busy => {
                return Ok(Answer {
                    status: 503,
                    headers: vec![],
                    body: vec![],
                });
            }
            Fault::CutBefore => return Err(NoAnswer::Offline),
            Fault::Old if request.method == "GET" => {
                let before = self.before.lock().unwrap();
                let old = before.iter().find(|(asked, _)| *asked == question);
                if let Some((_, answer)) = old {
                    return Ok(answer.clone());
                }
            }
            Fault::Late(wait) => {
                let (method, url) = (request.method, request.url.to_owned());
                let (headers, body) = (request.headers.clone(), request.body.to_vec());
                let (late, most) = (Arc::clone(&self.late), request.most);
                late.fetch_add(1, Ordering::SeqCst);
                thread::spawn(move || {
                    thread::sleep(wait);
                    let _ = send(&Request {
                        method,
                        url: &url,
                        headers,
                        body: &body,
                        most,
                        wait: Duration::from_secs(10),
                        longest: Duration::from_secs(10),
                    });
                    late.fetch_sub(1, Ordering::SeqCst);
                });
                return Err(NoAnswer::Slow);
            }
            _ => {}
        }
        let answer = self.pass(request)?;
        let mut before = self.before.lock().unwrap();
        before.retain(|(asked, _)| *asked != question);
        before.push((question, answer.clone()));
        if fault == Fault::CutAfter {
            return Err(NoAnswer::Offline);
        }
        Ok(answer)
    }
}

impl Logins for Wire {
    fn token(&self, _: &Account, ended: Option<&str>) -> Result<Zeroizing<String>, Problem> {
        let mut token = self.token.lock().unwrap();
        if ended.is_some() {
            token.1 += 1;
        }
        Ok(text(&token.0))
    }
}

pub fn account(cloud: Cloud) -> Account {
    let id = match cloud {
        Cloud::GoogleDrive => "1234",
        Cloud::OneDrive => "tenant.1234",
    };
    Account {
        cloud,
        id: text(id),
        name: text("ana@mail.example"),
    }
}

pub type Vaults = (Mutex<Client<Clock>>, Clock);

/// One device with a vault that is open.
pub struct Device {
    pub vaults: Arc<Vaults>,
    pub wire: Arc<Wire>,
    pub id: VaultId,
    pub folder: Folder,
    pub clock: Clock,
}

pub fn new_vault(clock: &Clock, name: &str) -> (Vault, Kit) {
    hash_quickly();
    let new = NewVault {
        password: PASSWORD,
        setting: HashSetting::LowMemory,
        vault_name: "Home",
        device_name: name,
        kit: Some(KitKind::Normal),
    };
    let made = Vault::create(&mut clock.clone(), &new, ClockReport::default());
    let (vault, kit) = made.unwrap();
    (vault, kit.unwrap().kit)
}

/// A device without a vault.
pub fn empty(clock: &Clock) -> (Folder, Arc<Vaults>) {
    hash_quickly();
    let folder = Folder::new();
    let store = Store::create(&folder.0.join("vaults.db")).unwrap();
    let client = Client::new(store, clock.clone());
    (folder, Arc::new((Mutex::new(client), clock.clone())))
}

impl Device {
    /// With a new vault, and its kit.
    pub fn first(wire: &Arc<Wire>, clock: &Clock) -> (Self, Kit) {
        let (vault, kit) = new_vault(clock, "First");
        (Self::with(wire, clock, vault), kit)
    }

    pub fn with(wire: &Arc<Wire>, clock: &Clock, vault: Vault) -> Self {
        let (folder, vaults) = empty(clock);
        let id = vaults.0.lock().unwrap().keep(vault).unwrap();
        Self {
            vaults,
            wire: Arc::clone(wire),
            id,
            folder,
            clock: clock.clone(),
        }
    }

    pub fn app(&self) -> App<'_, Vaults> {
        App {
            vaults: &*self.vaults,
            http: &*self.wire,
            logins: &*self.wire,
        }
    }

    pub fn on<T>(&self, work: impl FnOnce(&Syncing<'_, Vaults>) -> T) -> T {
        hash_quickly();
        let stop = Stop::default();
        work(&Syncing::new(self.app(), self.id, &stop).unwrap())
    }

    pub fn sync(&self) -> Result<Synced, Error> {
        self.on(|syncing| syncing.sync(NOW))
    }

    /// It came to its end, and all is uploaded.
    pub fn synced(&self) {
        let synced = self.sync();
        assert!(is_whole(&synced), "{synced:?}");
    }

    pub fn change<T>(
        &self,
        work: impl FnOnce(&mut Vault, &mut Clock) -> Result<T, y3p_core::Error>,
    ) -> T {
        let mut client = self.vaults.0.lock().unwrap();
        client.change(self.id, None, work).unwrap()
    }

    pub fn add(&self, name: &str) -> EntryId {
        self.change(|vault, env| {
            let name = Edit::Name(text(name));
            vault.add_entry(
                env,
                EntryType::Password,
                vec![name, Edit::Password(text("one"))],
            )
        })
    }

    pub fn edit(&self, entry: EntryId, password: &str) {
        self.change(|vault, env| vault.edit(env, entry, vec![Edit::Password(text(password))]));
    }

    pub fn password(&self, entry: EntryId) -> String {
        self.change(|vault, _| {
            let versions = vault.reveal(entry, HistoryField::Password)?;
            let now = versions.iter().find(|version| version.current).unwrap();
            Ok(now.value.to_string())
        })
    }

    pub fn names(&self) -> Vec<String> {
        let list = self.change(|vault, _| Ok(vault.list()));
        let list = list.iter().filter(|entry| entry.in_trash.is_none());
        let mut names: Vec<_> = list.map(|entry| entry.name.to_string()).collect();
        names.sort();
        names
    }

    pub fn device(&self) -> DeviceId {
        self.change(|vault, _| Ok(vault.device()))
    }

    pub fn pairing(&self) -> Code {
        let code = self.on(|syncing| syncing.pairing(TYPED)).unwrap();
        done(code)
    }

    /// Another device that joins with a code of this one.
    pub fn next(&self, name: &str) -> Self {
        let code = self.pairing();
        let from = y3p_sync::JoinFrom::Pairing {
            code: &code.code,
            password: &code.password,
        };
        Self::join(&self.wire, &self.clock, from, TYPED, name).unwrap()
    }

    pub fn join(
        wire: &Arc<Wire>,
        clock: &Clock,
        from: y3p_sync::JoinFrom<'_>,
        typed: Typed<'_>,
        name: &str,
    ) -> Result<Self, Error> {
        let (folder, vaults) = empty(clock);
        let app = App {
            vaults: &*vaults,
            http: &**wire,
            logins: &**wire,
        };
        let mut joining = y3p_sync::Joining::new(app, from)?;
        let joined = joining.join(typed, name, &Stop::default())?;
        let id = joining.keep(joined)?;
        Ok(Self {
            vaults,
            wire: Arc::clone(wire),
            id,
            folder,
            clock: clock.clone(),
        })
    }

    pub fn lock(&self) {
        self.vaults.0.lock().unwrap().lock(self.id);
    }

    pub fn unlock(&self, typed: Typed<'_>) -> Result<(), y3p_client::Error> {
        hash_quickly();
        let mut client = self.vaults.0.lock().unwrap();
        let mut clock = self.clock.clone();
        let opened = client.closed(self.id)?.open(&mut clock, typed)?;
        client.enter(opened)
    }

    pub fn saved(&self) -> Vec<u8> {
        let mut client = self.vaults.0.lock().unwrap();
        let file = client.save_synced(self.id, |saving| {
            Ok::<_, y3p_client::Error>(saving.saved.file.clone())
        });
        file.unwrap()
    }

    /// As a computer that was copied with all its files.
    pub fn copy(&self) -> Self {
        let folder = Folder::new();
        for file in fs::read_dir(&self.folder.0).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), folder.0.join(file.file_name())).unwrap();
        }
        let store = Store::open(&folder.0.join("vaults.db")).unwrap();
        let client = Client::new(store, self.clock.clone());
        let copy = Self {
            vaults: Arc::new((Mutex::new(client), self.clock.clone())),
            wire: Arc::clone(&self.wire),
            id: self.id,
            folder,
            clock: self.clock.clone(),
        };
        copy.unlock(TYPED).unwrap();
        copy
    }
}

pub fn is_whole(synced: &Result<Synced, Error>) -> bool {
    matches!(
        synced,
        Ok(Synced::Synced {
            is_uploaded: true,
            is_lost: false,
            unread,
            ..
        }) if unread.is_empty()
    )
}

pub fn done<T>(made: Made<T>) -> T {
    match made {
        Made::Done(done) => done,
        Made::Not(synced) => panic!("{synced:?}"),
    }
}

/// A backup, restored on a new device with the kit of its time.
pub fn restored(wire: &Arc<Wire>, clock: &Clock, backup: &[u8], kit: &Kit) -> Device {
    hash_quickly();
    let restored = Vault::restore_backup(
        &mut clock.clone(),
        backup,
        Credential::Recovery(code_of(kit)),
        "Restored",
        ClockReport::default(),
    );
    let y3p_core::Restored::New(new) = restored.unwrap() else {
        panic!();
    };
    Device::with(wire, clock, new.vault)
}

pub fn code_of(kit: &Kit) -> &RecoveryCode {
    let Kit::Normal(code) = kit else {
        panic!("a strict kit");
    };
    code
}
