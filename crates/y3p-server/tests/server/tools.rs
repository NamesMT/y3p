//! A server for each test, and a small client.

use std::net::SocketAddr;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use base64ct::{Base64UrlUnpadded, Encoding};
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use y3p_server::{App, Env, Error, Limits, Network, Store, System, serve};

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;
pub const START: i64 = 1_798_531_200_000;

/// A code or token with this name.
pub fn secret(name: &str) -> String {
    base64(&Sha256::digest(name))
}

pub fn base64(bytes: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(bytes)
}

pub fn hash(bytes: &[u8]) -> String {
    base64(&Sha256::digest(bytes))
}

fn hex(name: &str, bytes: usize) -> String {
    let hash = Sha256::digest(name);
    hash[..bytes].iter().map(|b| format!("{b:02x}")).collect()
}

pub fn vault(name: &str) -> String {
    hex(name, 16)
}

pub fn device(name: &str) -> String {
    hex(name, 8)
}

/// A file of a device, as long as its header and this text.
pub fn file(of: &str, by: &str, text: &str) -> Vec<u8> {
    let mut file = b"Y3PV\0\x01\x01".to_vec();
    file.extend(&Sha256::digest(of)[..16]);
    file.extend(&Sha256::digest(by)[..8]);
    file.extend(text.as_bytes());
    file
}

/// A folder that goes with the test.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        let mut name = [0; 8];
        assert!(System.random(&mut name).is_ok());
        let path = std::env::temp_dir().join(format!("y3p-server-{}", base64(&name)));
        let mut folder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
        folder.create(&path).unwrap();
        Self(path)
    }

    pub fn database(&self) -> PathBuf {
        self.0.join("y3p.sqlite")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A clock that only the test moves.
pub struct Clock(AtomicI64);

impl Env for Clock {
    fn now(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }

    fn random(&self, out: &mut [u8]) -> Result<(), Error> {
        System.random(out)
    }
}

/// The requests to a server at this address.
pub struct Client {
    pub address: SocketAddr,
}

pub struct Server {
    client: Client,
    pub folder: Folder,
    clock: Arc<Clock>,
    pub stop: Option<oneshot::Sender<()>>,
    pub task: JoinHandle<()>,
}

impl Deref for Server {
    type Target = Client;

    fn deref(&self) -> &Client {
        &self.client
    }
}

impl Server {
    pub async fn start() -> Self {
        Self::with(Limits::default()).await
    }

    pub async fn with(limits: Limits) -> Self {
        Self::on(Folder::new(), START, limits, &[]).await
    }

    pub async fn on(folder: Folder, now: i64, limits: Limits, proxies: &[&str]) -> Self {
        let clock = Arc::new(Clock(AtomicI64::new(now)));
        let store = open(&folder.database(), clock.clone(), limits);
        let proxies = proxies.iter().map(|text| Network::parse(text).unwrap());
        let app = App::new(store, proxies.collect());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(serve(listener, Arc::new(app), async {
            let _ = stopped.await;
        }));
        Self {
            client: Client { address },
            folder,
            clock,
            stop: Some(stop),
            task,
        }
    }

    pub fn now(&self) -> i64 {
        self.clock.now()
    }

    pub fn advance(&self, by: i64) {
        self.clock.0.fetch_add(by, Ordering::SeqCst);
    }

    /// An invite, made as the command line does it: beside the running server.
    pub fn invite(&self) -> String {
        let mut store = open(
            &self.folder.database(),
            self.clock.clone(),
            Limits::default(),
        );
        store.invite().map_err(|error| error.parts()).unwrap().0
    }

    pub fn database(&self) -> Connection {
        Connection::open(self.folder.database()).unwrap()
    }

    /// Everything that is stored, except the time of the last requests.
    pub fn everything(&self) -> Vec<String> {
        let database = self.database();
        let mut all = Vec::new();
        for table in ["people", "vaults", "devices", "tokens", "codes", "files"] {
            let mut statement = database
                .prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2"))
                .unwrap();
            let names: Vec<String> = statement.column_names().map(ToString::to_string).collect();
            let mut rows = statement.query([]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                let mut line = table.to_owned();
                for (at, name) in names.iter().enumerate().filter(|(_, name)| *name != "seen") {
                    let value = match row.get_ref(at).unwrap() {
                        ValueRef::Blob(bytes) => hash(bytes),
                        value => format!("{value:?}"),
                    };
                    line += &format!(" {name}={value}");
                }
                all.push(line);
            }
        }
        all
    }

    /// A new person with this vault and this device, whose token has the name of the device.
    pub async fn person(&self, of: &str, name: &str) {
        self.join(&self.invite(), Some(of), name).await.ok();
    }
}

impl Client {
    pub fn ask(&self, method: &str, path: &str) -> Ask {
        Ask {
            address: self.address,
            method: method.to_owned(),
            path: path.to_owned(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Joins with a code. `of` is only for an invite.
    pub async fn join(&self, code: &str, of: Option<&str>, name: &str) -> Answer {
        let mut body = json!({ "code": code, "device": device(name), "token": secret(name) });
        if let Some(of) = of {
            body["vault"] = vault(of).into();
        }
        self.ask("POST", "/v1/join").json(&body).send().await
    }

    /// Another vault for the person of `by`, with a first device of the same name.
    pub async fn make(&self, by: &str, name: &str) -> Answer {
        let body = json!({ "vault": vault(name), "device": device(name), "token": secret(name) });
        self.ask("POST", "/v1/vaults")
            .token(by)
            .json(&body)
            .send()
            .await
    }

    /// Makes a code, whose name is that of the new device, and joins with it.
    pub async fn add(&self, of: &str, by: &str, name: &str) {
        self.code(of, by, name, None).await.ok();
        self.join(&secret(name), None, name).await.ok();
    }

    pub async fn code(&self, of: &str, by: &str, code: &str, only: Option<&str>) -> Answer {
        let mut body = json!({ "code": secret(code) });
        if let Some(only) = only {
            body["device"] = device(only).into();
        }
        self.ask("POST", &format!("/v1/vaults/{}/device-codes", vault(of)))
            .token(by)
            .json(&body)
            .send()
            .await
    }

    pub async fn list(&self, of: &str, by: &str) -> Answer {
        self.ask("GET", &format!("/v1/vaults/{}", vault(of)))
            .token(by)
            .send()
            .await
    }

    pub fn changes(&self, of: &str, by: &str, after: &str) -> Ask {
        let path = format!("/v1/vaults/{}/changes?after={after}", vault(of));
        self.ask("GET", &path).token(by)
    }

    pub fn file(&self, method: &str, of: &str, name: &str) -> Ask {
        let path = format!("/v1/vaults/{}/files/{}", vault(of), device(name));
        self.ask(method, &path).token(name)
    }

    /// The first file of a device.
    pub async fn put(&self, of: &str, name: &str, text: &str) -> Answer {
        self.file("PUT", of, name)
            .header("If-None-Match", "*")
            .bytes(file(of, name, text))
            .send()
            .await
    }

    pub async fn end(&self, of: &str, by: &str, path: &str) -> Answer {
        self.ask("DELETE", &format!("/v1/vaults/{}/devices{path}", vault(of)))
            .token(by)
            .send()
            .await
    }

    /// The devices with access, in the order of their ids.
    pub async fn devices(&self, of: &str, by: &str) -> Vec<String> {
        let list = self.list(of, by).await.ok();
        let devices = list["devices"].as_array().unwrap().iter();
        devices
            .map(|device| device["device"].as_str().unwrap().to_owned())
            .collect()
    }
}

/// The ids of these devices, in their order.
pub fn ids(names: &[&str]) -> Vec<String> {
    let mut ids: Vec<String> = names.iter().map(|name| device(name)).collect();
    ids.sort();
    ids
}

fn open(path: &Path, clock: Arc<Clock>, limits: Limits) -> Store {
    Store::open(path, clock, limits)
        .map_err(|error| error.parts())
        .unwrap()
}

/// Closing this connection leaves no port behind that is blocked for a minute: a computer has
/// only a few thousand, and these tests need many.
pub async fn connect(address: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect(address).await.unwrap();
    stream.set_zero_linger().unwrap();
    stream
}

#[derive(Clone)]
pub struct Ask {
    pub address: SocketAddr,
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Ask {
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Asks with the token of this name.
    pub fn token(self, name: &str) -> Self {
        let token = format!("Bearer {}", secret(name));
        self.header("Authorization", &token)
    }

    pub fn json(self, value: &Value) -> Self {
        let mut ask = self.header("Content-Type", "application/json");
        ask.body = value.to_string().into_bytes();
        ask
    }

    pub fn bytes(self, bytes: Vec<u8>) -> Self {
        let mut ask = self.header("Content-Type", "application/octet-stream");
        ask.body = bytes;
        ask
    }

    /// Everything before the body.
    pub fn head(&self) -> String {
        let mut head = format!("{} {} HTTP/1.1\r\nHost: test\r\n", self.method, self.path);
        for (name, value) in &self.headers {
            head += &format!("{name}: {value}\r\n");
        }
        if !self.body.is_empty() {
            head += &format!("Content-Length: {}\r\n", self.body.len());
        }
        head + "\r\n"
    }

    /// Sends all but the last bytes of the body.
    pub async fn begin(&self, without: usize) -> TcpStream {
        let mut stream = connect(self.address).await;
        let sent = &self.body[..self.body.len() - without];
        let bytes = [self.head().as_bytes(), sent].concat();
        // The server can answer and close before it has read everything.
        let _ = stream.write_all(&bytes).await;
        stream
    }

    pub async fn send(&self) -> Answer {
        Answer::read(self.begin(0).await).await.expect("an answer")
    }
}

#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    head: String,
    pub body: Vec<u8>,
}

impl Answer {
    /// Reads until the server closes. `None` if it did that without an answer.
    pub async fn read(mut stream: TcpStream) -> Option<Self> {
        let mut bytes = Vec::new();
        let end = timeout(Duration::from_secs(20), stream.read_to_end(&mut bytes)).await;
        let _ = end.expect("the server closes the connection");
        let at = bytes.windows(4).position(|four| four == b"\r\n\r\n")?;
        let body = bytes.split_off(at + 4);
        let head = String::from_utf8(bytes).unwrap();
        let status = head.split(' ').nth(1)?.parse().ok()?;
        let answer = Self { status, head, body };
        assert_eq!(answer.header("cache-control"), Some("no-store"));
        Some(answer)
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().skip(1).find_map(|line| {
            let (found, value) = line.split_once(": ")?;
            found.eq_ignore_ascii_case(name).then_some(value)
        })
    }

    pub fn value(&self) -> Value {
        assert_eq!(self.header("content-type"), Some("application/json"));
        serde_json::from_slice(&self.body).unwrap()
    }

    /// `ok`, or the word of the error.
    pub fn word(&self) -> String {
        if self.status == 200 {
            return "ok".to_owned();
        }
        let value = self.value();
        assert_eq!(value.as_object().unwrap().len(), 1);
        let word = value["error"].as_str().unwrap();
        assert_eq!(status(word), Some(self.status), "{word}");
        word.to_owned()
    }

    /// The value of an answer that must be good.
    #[track_caller]
    pub fn ok(&self) -> Value {
        assert_eq!(self.word(), "ok");
        self.value()
    }

    #[track_caller]
    pub fn is(&self, word: &str) {
        assert_eq!(self.word(), word);
    }
}

/// The table "Errors" of the spec.
fn status(word: &str) -> Option<u16> {
    let spec = include_str!("../../../../spec/sync.md");
    spec.lines().find_map(|line| {
        let mut cells = line.strip_prefix("| ")?.split(" | ");
        let status = cells.next()?.parse().ok()?;
        (cells.next()? == format!("`{word}`")).then_some(status)
    })
}
