//! The requests of `spec/sync.md`, section 3.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, OnceLock};

use axum::Router;
use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Request, Response, StatusCode, header};
use axum::routing::any;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant, sleep_until, timeout};

use crate::address::{Network, client, group};
use crate::body::{drop_rest, json, read, there};
use crate::places::{Place, Places};
use crate::rates::{Known, Rates};
use crate::store::{Access, Account, Expected, Store};
use crate::values::{DeviceId, Hash, VaultId};
use crate::waits::Waits;
use crate::{Env, Error, Limits, log};

const JSON: usize = 4 * 1024;
const FILE: usize = 4 * 1024 * 1024;

/// How long a client waits if too many requests wait for a change already.
const LATER: u64 = 5;
/// How long the rest of a refused body can take.
const REST: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
enum Kind {
    Info,
    Join,
    AddVault,
    List,
    DeleteVault,
    Changes,
    AddCode,
    AddDevice,
    EndOthers,
    EndDevice,
    ReadFile,
    WriteFile,
    DeleteFile,
}

struct Path {
    path: &'static str,
    headers: &'static str,
    allow: &'static str,
    methods: &'static [(&'static str, Kind)],
}

const PATHS: &[Path] = &[
    Path {
        path: "/v1/info",
        headers: "",
        allow: "GET",
        methods: &[("GET", Kind::Info)],
    },
    Path {
        path: "/v1/join",
        headers: "Content-Type",
        allow: "POST",
        methods: &[("POST", Kind::Join)],
    },
    Path {
        path: "/v1/vaults",
        headers: "Authorization, Content-Type",
        allow: "POST",
        methods: &[("POST", Kind::AddVault)],
    },
    Path {
        path: "/v1/vaults/{vault}",
        headers: "Authorization, Content-Type",
        allow: "GET, DELETE",
        methods: &[("GET", Kind::List), ("DELETE", Kind::DeleteVault)],
    },
    Path {
        path: "/v1/vaults/{vault}/changes",
        headers: "Authorization",
        allow: "GET",
        methods: &[("GET", Kind::Changes)],
    },
    Path {
        path: "/v1/vaults/{vault}/device-codes",
        headers: "Authorization, Content-Type",
        allow: "POST",
        methods: &[("POST", Kind::AddCode)],
    },
    Path {
        path: "/v1/vaults/{vault}/devices",
        headers: "Authorization, Content-Type",
        allow: "POST, DELETE",
        methods: &[("POST", Kind::AddDevice), ("DELETE", Kind::EndOthers)],
    },
    Path {
        path: "/v1/vaults/{vault}/devices/{device}",
        headers: "Authorization",
        allow: "DELETE",
        methods: &[("DELETE", Kind::EndDevice)],
    },
    Path {
        path: "/v1/vaults/{vault}/files/{device}",
        headers: "Authorization, Content-Type, If-Match, If-None-Match",
        allow: "GET, PUT, DELETE",
        methods: &[
            ("GET", Kind::ReadFile),
            ("PUT", Kind::WriteFile),
            ("DELETE", Kind::DeleteFile),
        ],
    },
];

/// The method and path of every request that there is, for the tests.
pub fn all_requests() -> impl Iterator<Item = (&'static str, &'static str)> {
    let paths = PATHS.iter();
    paths.flat_map(|path| path.methods.iter().map(|(method, _)| (*method, path.path)))
}

/// Where a connection comes from, and what is free again when it ends.
#[derive(Clone)]
pub(crate) struct Peer {
    address: IpAddr,
    file: Arc<OnceLock<(Place<i64>, Place<Account>)>>,
}

impl Peer {
    pub fn new(address: IpAddr) -> Self {
        Self {
            address,
            file: Arc::default(),
        }
    }
}

/// Everything that requests share.
pub struct App {
    store: Arc<Mutex<Store>>,
    env: Arc<dyn Env>,
    pub(crate) limits: Limits,
    proxies: Vec<Network>,
    /// The log says whose requests these are.
    pub(crate) logs_ids: bool,
    pub(crate) origins: Vec<HeaderValue>,
    pub(crate) waits: Arc<Waits>,
    requests: Rates<[u8; 32]>,
    joins: Rates<(bool, u128)>,
    strangers: Rates<(bool, u128)>,
    /// Tokens that gave access.
    known: Known<[u8; 32]>,
    /// Joins and requests with an unknown token.
    asking: Arc<Places<(bool, u128)>>,
    files: Arc<Places<i64>>,
    files_of_accounts: Arc<Places<Account>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JoinBody {
    code: String,
    device: String,
    token: String,
    #[serde(default, deserialize_with = "there")]
    vault: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VaultBody {
    vault: String,
    device: String,
    token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodeBody {
    code: String,
    #[serde(default, deserialize_with = "there")]
    device: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceBody {
    device: String,
    token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmBody {
    confirm: String,
}

impl App {
    #[must_use]
    pub fn new(store: Store, proxies: Vec<Network>) -> Self {
        let limits = store.limits.clone();
        Self {
            waits: Arc::clone(&store.waits),
            env: Arc::clone(&store.env),
            store: Arc::new(Mutex::new(store)),
            requests: Rates::new(limits.requests),
            joins: Rates::new(limits.joins),
            strangers: Rates::new(limits.strangers),
            known: Known::new(),
            asking: Places::new(limits.asking, limits.asking_in_all),
            files: Places::new(limits.files, limits.files_in_all),
            files_of_accounts: Places::new(limits.files_each, usize::MAX),
            limits,
            proxies,
            logs_ids: false,
            origins: vec![HeaderValue::from_static("https://web.y3p.app")],
        }
    }

    fn web_origin<'a>(&'a self, headers: &HeaderMap) -> Result<Option<&'a HeaderValue>, Error> {
        let Some(origin) = one(headers, &header::ORIGIN).map_err(|_| Error::Origin)? else {
            return Ok(None);
        };
        if origin
            .strip_prefix("chrome-extension://")
            .is_some_and(|id| {
                id.len() == 32 && id.bytes().all(|byte| (b'a'..=b'p').contains(&byte))
            })
            || origin.strip_prefix("moz-extension://").is_some_and(|id| {
                id.len() == 36
                    && id.bytes().enumerate().all(|(at, byte)| match at {
                        8 | 13 | 18 | 23 => byte == b'-',
                        _ => byte.is_ascii_hexdigit(),
                    })
            })
        {
            return Ok(None);
        }
        self.origins
            .iter()
            .find(|allowed| *allowed == origin)
            .map(Some)
            .ok_or(Error::Origin)
    }

    pub(crate) fn is_proxy(&self, address: IpAddr) -> bool {
        let address = address.to_canonical();
        self.proxies.iter().any(|proxy| proxy.has(address))
    }

    pub(crate) fn router(self: &Arc<Self>) -> Router {
        let mut router = Router::new();
        for path in PATHS {
            let app = Arc::clone(self);
            router = router.route(
                path.path,
                any(move |request| async move { app.answer(Some(path), request).await }),
            );
        }
        let app = Arc::clone(self);
        router.fallback(move |request| async move { app.answer(None, request).await })
    }

    /// Answers one request, and writes a line about it.
    async fn answer(&self, path: Option<&Path>, request: Request<Body>) -> Response<Body> {
        let start = Instant::now();
        let (parts, mut body) = request.into_parts();
        let found = path.and_then(|path| {
            let mut methods = path.methods.iter();
            methods.find(|(method, _)| *method == parts.method.as_str())
        });
        let mut from = None;
        let origin = self.web_origin(&parts.headers);
        let result = match (origin, path, found) {
            (Err(error), _, _) => Err(error),
            (_, None, _) => Err(Error::NotFound),
            (Ok(Some(_)), Some(path), None) if parts.method == "OPTIONS" => {
                let mut response = Response::new(Body::empty());
                *response.status_mut() = StatusCode::NO_CONTENT;
                let headers = response.headers_mut();
                headers.insert(
                    header::ACCESS_CONTROL_ALLOW_METHODS,
                    HeaderValue::from_static(path.allow),
                );
                // Without it, browsers ask again before nearly every request.
                headers.insert(
                    header::ACCESS_CONTROL_MAX_AGE,
                    HeaderValue::from_static("7200"),
                );
                if !path.headers.is_empty() {
                    headers.insert(
                        header::ACCESS_CONTROL_ALLOW_HEADERS,
                        HeaderValue::from_static(path.headers),
                    );
                }
                Ok(response)
            }
            (_, Some(path), None) => Err(Error::Method(path.allow)),
            (_, Some(path), Some((_, kind))) => {
                self.handle(*kind, path, &parts, &mut body, &mut from).await
            }
        };
        // A client that asked first whether to send the body has not sent it.
        if result.is_err() && !parts.headers.contains_key(header::EXPECT) {
            let _ = timeout(REST, drop_rest(&mut body)).await;
        }
        let mut response = result.unwrap_or_else(|error| refusal(&error));
        let headers = response.headers_mut();
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(header::VARY, HeaderValue::from_static("Origin"));
        if let Ok(Some(origin)) = origin {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
            headers.insert(
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                HeaderValue::from_static("ETag, Retry-After, Date"),
            );
        }

        let took = start.elapsed();
        let took = if matches!(found, Some((_, Kind::Changes))) && response.status().is_success() {
            format!("waited {:.1} s", took.as_secs_f64())
        } else {
            format!("{} ms", took.as_millis())
        };
        let ids = from.filter(|_| self.logs_ids);
        let ids = ids.map_or_else(String::new, |(vault, device): (VaultId, DeviceId)| {
            format!(" vault {:.4} device {:.4}", vault.text(), device.text())
        });
        // Only words from the table above: a path has ids, and a client can write anything.
        log::line(&format!(
            "{} {} {} {} {took}{ids}",
            log::moment(self.env.now()),
            found.map_or("-", |(method, _)| method),
            path.map_or("-", |path| path.path),
            response.status().as_u16(),
        ));
        response
    }

    /// `from`: the vault and device that ask, once they are known.
    async fn handle(
        &self,
        kind: Kind,
        path: &Path,
        parts: &Parts,
        body: &mut Body,
        from: &mut Option<(VaultId, DeviceId)>,
    ) -> Result<Response<Body>, Error> {
        let token = match kind {
            Kind::Info => None,
            Kind::Join => {
                self.joins
                    .count(self.group_of(parts), self.env.now())
                    .map_err(Error::Busy)?;
                None
            }
            _ => {
                let (token, access) = self.ask(parts).await?;
                *from = Some((access.vault, access.device));
                Some((token, access.number, access.account()))
            }
        };
        if let (Kind::ReadFile | Kind::WriteFile, Some((_, number, account))) = (kind, token) {
            // Until the connection ends: only then is the file out of the memory.
            let of_all = self.files_of_accounts.enter(account);
            let places = self.files.enter(number).zip(of_all);
            let places = places.ok_or(Error::Busy(LATER))?;
            if let Some(peer) = parts.extensions.get::<Peer>() {
                let _ = peer.file.set(places);
            }
        }

        let limit = if matches!(kind, Kind::WriteFile) {
            FILE
        } else {
            JSON
        };
        let bytes = read(body, limit).await?;
        check_type(kind, &parts.headers, &bytes)?;
        if !matches!(kind, Kind::Changes) && parts.uri.query().is_some() {
            return Err(Error::Invalid);
        }

        let Some((token, number, account)) = token else {
            return match kind {
                Kind::Info => Ok(self.info()),
                _ => self.join(parts, &bytes).await,
            };
        };
        if matches!(kind, Kind::AddVault) {
            let VaultBody {
                vault,
                device,
                token: new,
            } = json(&bytes)?;
            let (vault, device, new) = (id(&vault)?, id(&device)?, secret(&new)?);
            self.store(move |store| store.add_vault(token, vault, device, new))
                .await?;
            return Ok(answer(&json!({})));
        }

        let vault = id(value(path, parts, "{vault}")?)?;
        match kind {
            Kind::List => {
                let list = self.store(move |store| store.list(token, vault)).await?;
                let devices: Vec<Value> = list
                    .devices
                    .iter()
                    .map(|device| {
                        json!({
                            "device": device.device.text(),
                            "addedBy": device.added_by.map(|id| id.text()),
                            "added": device.added,
                            "seen": device.seen,
                        })
                    })
                    .collect();
                let files: Vec<Value> = list
                    .files
                    .iter()
                    .map(|file| {
                        json!({
                            "device": file.device.text(),
                            "size": file.size,
                            "time": file.time,
                            "hash": file.hash.text(),
                        })
                    })
                    .collect();
                Ok(answer(&json!({
                    "cursor": list.cursor,
                    "time": list.time,
                    "devices": devices,
                    "files": files,
                    "objects": 0,
                })))
            }
            Kind::DeleteVault => {
                let ConfirmBody { confirm } = json(&bytes)?;
                if id(&confirm)? != vault {
                    return Err(Error::Invalid);
                }
                self.store(move |store| store.delete_vault(token, vault))
                    .await?;
                Ok(answer(&json!({})))
            }
            Kind::Changes => {
                let after = parts.uri.query().and_then(|query| {
                    let after = query.strip_prefix("after=")?;
                    (!after.contains('&')).then_some(after)
                });
                let after = after.ok_or(Error::Invalid)?;
                let cursor = self.wait(token, (number, account), vault, after).await?;
                Ok(answer(&json!({ "cursor": cursor })))
            }
            Kind::AddCode => {
                let CodeBody { code, device } = json(&bytes)?;
                let code = secret(&code)?;
                let device = device.as_deref().map(id).transpose()?;
                let ends = self
                    .store(move |store| store.add_code(token, vault, code, device))
                    .await?;
                Ok(answer(&json!({ "ends": ends })))
            }
            Kind::AddDevice => {
                let DeviceBody { device, token: new } = json(&bytes)?;
                let (device, new) = (id(&device)?, secret(&new)?);
                self.store(move |store| store.add_device(token, vault, device, new))
                    .await?;
                Ok(answer(&json!({})))
            }
            Kind::EndOthers => {
                let ended = self
                    .store(move |store| store.end_others(token, vault))
                    .await?;
                Ok(answer(&ended_devices(&ended)))
            }
            Kind::EndDevice => {
                let device = id(value(path, parts, "{device}")?)?;
                let ended = self
                    .store(move |store| store.end_device(token, vault, device))
                    .await?;
                Ok(answer(&ended_devices(&ended)))
            }
            Kind::ReadFile => {
                let device = id(value(path, parts, "{device}")?)?;
                let (hash, data) = self
                    .store(move |store| store.read_file(token, vault, device))
                    .await?;
                let mut response = Response::new(Body::from(data));
                response.headers_mut().insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/octet-stream"),
                );
                set_tag(&mut response, hash);
                Ok(response)
            }
            Kind::WriteFile => {
                let device = id(value(path, parts, "{device}")?)?;
                let expected = expected(&parts.headers)?;
                begins_as_file_of(&bytes, vault, device)?;
                let hash = self
                    .store(move |store| {
                        let hash = Hash::of(&bytes);
                        let expected = expected.as_ref();
                        store
                            .write_file(token, vault, device, expected, hash, &bytes)
                            .map(|()| hash)
                    })
                    .await?;
                let mut response = answer(&json!({ "hash": hash.text() }));
                set_tag(&mut response, hash);
                Ok(response)
            }
            Kind::DeleteFile => {
                let device = id(value(path, parts, "{device}")?)?;
                // A file that is not there cannot be deleted.
                let expected = expected(&parts.headers)?
                    .filter(|expected| matches!(expected, Expected::File(_)));
                self.store(move |store| store.delete_file(token, vault, device, expected.as_ref()))
                    .await?;
                Ok(answer(&json!({})))
            }
            // Answered above
            Kind::Info | Kind::Join | Kind::AddVault => Err(Error::NotFound),
        }
    }

    /// Runs `work` with the database, on a thread that can block. If the request ends before,
    /// the work is still done or not done as a whole.
    async fn store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, Error> + Send + 'static,
    ) -> Result<T, Error> {
        // Requests wait here and not on that thread, so that they cannot use up all threads.
        let mut store = Arc::clone(&self.store).lock_owned().await;
        tokio::task::spawn_blocking(move || work(&mut store))
            .await
            .unwrap_or(Err(Error::Unavailable))
    }

    /// Looks once whether another process changed the database.
    pub(crate) async fn look(&self) {
        let _ = self
            .store(|store| {
                store.look();
                Ok(())
            })
            .await;
    }

    fn info(&self) -> Response<Body> {
        answer(&json!({
            "name": "y3p",
            "version": env!("CARGO_PKG_VERSION"),
            "features": [],
            "time": self.env.now(),
        }))
    }

    /// What stands for the address from which a request comes.
    fn group_of(&self, parts: &Parts) -> (bool, u128) {
        let peer = parts
            .extensions
            .get::<Peer>()
            .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |peer| peer.address);
        let forwarded: Vec<&str> = parts
            .headers
            .get_all("x-forwarded-for")
            .iter()
            // Text that cannot be read is no address, and ends the search there.
            .map(|line| line.to_str().unwrap_or(""))
            .collect();
        group(client(peer, &self.proxies, forwarded.into_iter()))
    }

    async fn join(&self, parts: &Parts, bytes: &[u8]) -> Result<Response<Body>, Error> {
        let JoinBody {
            code,
            device,
            token,
            vault,
        } = json(bytes)?;
        let (code, device, token) = (secret(&code)?, id(&device)?, secret(&token)?);
        let vault = vault.as_deref().map(id).transpose()?;
        let _place = self
            .asking
            .enter(self.group_of(parts))
            .ok_or(Error::Busy(1))?;
        let vault = self
            .store(move |store| store.join(code, device, token, vault))
            .await?;
        Ok(answer(&json!({ "vault": vault.text() })))
    }

    /// Finds the token of a request, and whose it is. Counts the request.
    async fn ask(&self, parts: &Parts) -> Result<(Hash, Access), Error> {
        let token = one(&parts.headers, &header::AUTHORIZATION)
            .ok()
            .flatten()
            .and_then(|text| text.strip_prefix("Bearer "))
            .and_then(Hash::of_secret)
            .ok_or(Error::Unauthorized)?;
        // Before the database is asked: it has only one connection for all.
        let (from, now) = (self.group_of(parts), self.env.now());
        let key = token.key();
        // Wrong tokens from the same address must not stop somebody with a right one.
        let _place = if self.known.has(&key, now) {
            None
        } else {
            self.strangers.check(&from, now).map_err(Error::Busy)?;
            Some(self.asking.enter(from).ok_or(Error::Busy(1))?)
        };
        self.requests.check(&key, now).map_err(Error::Busy)?;
        let access = self.store(move |store| store.ask(token)).await;
        if matches!(access, Err(Error::Unauthorized)) {
            self.known.remove(&key);
            let _ = self.strangers.count(from, now);
        }
        let access = access?;
        self.known.add(key, now);
        self.requests.count(key, now).map_err(Error::Busy)?;
        Ok((token, access))
    }

    /// Gives the cursor of a vault, as soon as it is another one or the time is over.
    async fn wait(
        &self,
        token: Hash,
        (number, account): (i64, Account),
        vault: VaultId,
        after: &str,
    ) -> Result<String, Error> {
        let cursor = move |store: &mut Store| store.cursor(token, vault);
        let first = self.store(cursor).await?;
        if first != after {
            return Ok(first);
        }
        let end = Instant::now()
            .checked_add(self.limits.wait)
            .unwrap_or_else(Instant::now);
        // Before the next look at the database, so that no change gets lost between the two.
        let place = self
            .waits
            .enter(number, account, vault)
            .ok_or(Error::Busy(LATER))?;
        loop {
            let now = self.store(cursor).await?;
            if now != after || place.over() || end <= Instant::now() {
                return Ok(now);
            }
            tokio::select! {
                () = place.changed() => {}
                () = sleep_until(end) => {}
            }
        }
    }
}

fn ended_devices(devices: &[DeviceId]) -> Value {
    let devices: Vec<String> = devices.iter().map(DeviceId::text).collect();
    json!({ "ended": devices })
}

/// The part of the address that stands for `name` in the path.
fn value<'a>(path: &Path, parts: &'a Parts, name: &str) -> Result<&'a str, Error> {
    let mut both = path.path.split('/').zip(parts.uri.path().split('/'));
    both.find(|(part, _)| *part == name)
        .map(|(_, value)| value)
        .ok_or(Error::Invalid)
}

fn id<const N: usize>(text: &str) -> Result<crate::values::Id<N>, Error> {
    crate::values::Id::parse(text).ok_or(Error::Invalid)
}

fn secret(text: &str) -> Result<Hash, Error> {
    Hash::of_secret(text).ok_or(Error::Invalid)
}

/// The text of a header that can be there once.
fn one<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Result<Option<&'a str>, Error> {
    let mut all = headers.get_all(name).iter();
    match (all.next(), all.next()) {
        (None, _) => Ok(None),
        (Some(text), None) => text.to_str().map(Some).map_err(|_| Error::Invalid),
        _ => Err(Error::Invalid),
    }
}

/// Whether the body has the type that this request needs, or is not there.
fn check_type(kind: Kind, headers: &HeaderMap, body: &[u8]) -> Result<(), Error> {
    let expected = match kind {
        Kind::WriteFile => "application/octet-stream",
        Kind::Join | Kind::AddVault | Kind::AddCode | Kind::AddDevice | Kind::DeleteVault => {
            "application/json"
        }
        _ if body.is_empty() => return Ok(()),
        _ => return Err(Error::Invalid),
    };
    let given = one(headers, &header::CONTENT_TYPE)?.ok_or(Error::Invalid)?;
    let (given, more) = given.split_once(';').unwrap_or((given, "charset=utf-8"));
    let right = given.trim().eq_ignore_ascii_case(expected)
        && more.trim().eq_ignore_ascii_case("charset=utf-8");
    if right { Ok(()) } else { Err(Error::Invalid) }
}

/// The condition of a request, if there is exactly one.
fn expected(headers: &HeaderMap) -> Result<Option<Expected>, Error> {
    let same = one(headers, &header::IF_MATCH)?;
    let none = one(headers, &header::IF_NONE_MATCH)?;
    match (same, none) {
        (Some(same), None) => same
            .strip_prefix('"')
            .and_then(|same| same.strip_suffix('"'))
            .and_then(Hash::parse)
            .map(|hash| Some(Expected::File(hash)))
            .ok_or(Error::Invalid),
        (None, Some("*")) => Ok(Some(Expected::Nothing)),
        (None, Some(_)) => Err(Error::Invalid),
        _ => Ok(None),
    }
}

/// Whether a file begins like one of this device: `spec/format.md`, section 3. The two bytes
/// of the version and that of the type can be anything.
fn begins_as_file_of(file: &[u8], vault: VaultId, device: DeviceId) -> Result<(), Error> {
    let right = file.starts_with(b"Y3PV")
        && file.get(7..23) == Some(vault.bytes())
        && file.get(23..31) == Some(device.bytes());
    if right { Ok(()) } else { Err(Error::Invalid) }
}

fn answer(value: &Value) -> Response<Body> {
    let mut response = Response::new(Body::from(value.to_string()));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    response
}

fn set_tag(response: &mut Response<Body>, hash: Hash) {
    if let Ok(tag) = HeaderValue::try_from(format!("\"{}\"", hash.text())) {
        response.headers_mut().insert(header::ETAG, tag);
    }
}

fn refusal(error: &Error) -> Response<Body> {
    let (status, word) = error.parts();
    let mut response = answer(&json!({ "error": word }));
    *response.status_mut() =
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    match error {
        Error::Method(allow) => {
            let allow = HeaderValue::from_static(allow);
            response.headers_mut().insert(header::ALLOW, allow);
        }
        Error::Busy(seconds) => {
            let seconds = HeaderValue::from(*seconds);
            response.headers_mut().insert(header::RETRY_AFTER, seconds);
        }
        Error::Changed(Some(hash)) => set_tag(&mut response, *hash),
        _ => {}
    }
    response
}
