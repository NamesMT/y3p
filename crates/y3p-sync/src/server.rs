//! Our own server: `spec/sync.md`, section 3.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use serde_json::{Map, Value, json};
use y3p_client::Problem;
use y3p_core::{DeviceId, VaultId};

use crate::http::{Answer, Ask, MAX_FILE, Net, Result, base64url, bearer, secret, sum};
use crate::names::{device_name, encode, read_address, read_device, read_vault, vault_name};
use crate::storage::{Expected, Info, List, Storage, Stored, whole};

const MOST_JSON: usize = 1024 * 1024;
const MOST_ROWS: usize = 2000;
/// The server answers after 25 seconds at the latest.
const WAITING: Duration = Duration::from_secs(40);
/// More than anybody has. Whoever adds devices without an end must not keep this going.
pub(crate) const MOST_ENDINGS: usize = 20;

const WRONG: Problem = Problem::NotStorage;

/// A device with access.
#[derive(Clone, Debug)]
pub(crate) struct Member {
    pub device: DeviceId,
    pub added_by: Option<DeviceId>,
    pub added_ms: u64,
    pub seen_ms: u64,
}

pub(crate) struct ServerList {
    pub list: List,
    pub members: Vec<Member>,
    pub cursor: String,
}

/// One vault on the server, as one of its devices sees it.
pub(crate) struct Server<'a> {
    pub address: &'a str,
    pub token: &'a str,
    pub vault: VaultId,
    pub net: Net<'a>,
}

fn problem_of(answer: &Answer, net: &Net<'_>) -> crate::Error {
    let said = answer.json();
    let word = said.as_ref().and_then(|said| said.get("error")?.as_str());
    let problem = match (answer.status, word) {
        // A proxy in front of the server answers for it when it is down.
        (502 | 504, _) => Problem::Offline,
        (429 | 503, _) if said.is_none() => Problem::Busy,
        (403, Some("code")) => Problem::Code,
        (409, Some("taken")) => Problem::Taken,
        (401, Some("unauthorized")) => Problem::Refused,
        (404, Some("notFound")) => Problem::Gone,
        (412, Some("changed")) => Problem::Conflict,
        (413, Some("tooLarge")) => Problem::TooLarge,
        (429, Some("busy")) | (503, Some("unavailable")) => Problem::Busy,
        (507, Some("full")) => Problem::Full,
        _ => WRONG,
    };
    answer.problem(problem, net)
}

/// A request with JSON, and the JSON of the answer.
fn ask(
    net: &Net<'_>,
    (address, token): (&str, Option<&str>),
    method: &'static str,
    path: &str,
    body: Option<&Value>,
    wait: Option<Duration>,
) -> Result<Map<String, Value>> {
    let mut headers: Vec<_> = token.map(bearer).into_iter().collect();
    // It can have a token.
    let body = body.map(|body| secret(body.to_string()));
    if body.is_some() {
        headers.push(("content-type", secret("application/json")));
    }
    let asked = Ask {
        headers,
        body: body.as_ref().map_or(&[], |body| body.as_bytes()),
        most: MOST_JSON,
        wait,
    };
    let answer = net.send(method, &url(address, path)?, asked)?;
    if answer.status != 200 {
        return Err(problem_of(&answer, net));
    }
    Ok(answer.json().ok_or(WRONG)?)
}

fn url(address: &str, path: &str) -> Result<String> {
    if read_address(address).as_deref() != Some(address) {
        return Err(WRONG.into());
    }
    Ok(format!("{address}/v1/{path}"))
}

fn text<'a>(from: &'a Map<String, Value>, key: &str) -> Result<&'a str> {
    let text = from.get(key).and_then(Value::as_str);
    Ok(text.filter(|text| text.len() <= 200).ok_or(WRONG)?)
}

fn number(from: &Map<String, Value>, key: &str) -> Result<u64> {
    Ok(from.get(key).and_then(Value::as_u64).ok_or(WRONG)?)
}

fn device(from: &Map<String, Value>, key: &str) -> Result<DeviceId> {
    Ok(read_device(text(from, key)?).ok_or(WRONG)?)
}

fn rows<'a>(
    from: &'a Map<String, Value>,
    key: &str,
) -> Result<impl Iterator<Item = Result<&'a Map<String, Value>>>> {
    let rows = from.get(key).and_then(Value::as_array);
    let rows = rows.filter(|rows| rows.len() <= MOST_ROWS).ok_or(WRONG)?;
    Ok(rows
        .iter()
        .map(|row| row.as_object().ok_or_else(|| WRONG.into())))
}

impl Server<'_> {
    fn ask(
        &self,
        method: &'static str,
        path: &str,
        body: Option<&Value>,
        wait: Option<Duration>,
    ) -> Result<Map<String, Value>> {
        let login = (self.address, Some(self.token));
        ask(&self.net, login, method, path, body, wait)
    }

    fn path(&self) -> String {
        format!("vaults/{}", vault_name(self.vault))
    }

    fn file_url(&self, device: DeviceId) -> Result<String> {
        let path = format!("{}/files/{}", self.path(), device_name(device));
        url(self.address, &path)
    }

    pub fn look(&self) -> Result<ServerList> {
        let found = self.ask("GET", &self.path(), None, None)?;
        let files = rows(&found, "files")?.map(|row| {
            let row = row?;
            Ok(Info {
                device: device(row, "device")?,
                size: number(row, "size")?,
                tag: text(row, "hash")?.to_owned(),
                saved_ms: Some(number(row, "time")?),
            })
        });
        let members = rows(&found, "devices")?.map(|row| {
            let row = row?;
            let added_by = match row.get("addedBy") {
                Some(Value::Null) => None,
                _ => Some(device(row, "addedBy")?),
            };
            Ok(Member {
                device: device(row, "device")?,
                added_by,
                added_ms: number(row, "added")?,
                seen_ms: number(row, "seen")?,
            })
        });
        Ok(ServerList {
            list: whole(files.collect::<Result<_>>()?, Some(number(&found, "time")?))?,
            members: members.collect::<Result<_>>()?,
            cursor: text(&found, "cursor")?.to_owned(),
        })
    }

    /// Gives the new cursor as soon as something changed, or after some time the same one.
    pub fn wait(&self, cursor: &str) -> Result<String> {
        let path = format!("{}/changes?after={}", self.path(), encode(cursor));
        let found = self.ask("GET", &path, None, Some(WAITING))?;
        Ok(text(&found, "cursor")?.to_owned())
    }

    /// `device`: only this one can use the code. Gives when it ends, by the clock of the server.
    pub fn add_code(&self, code: &str, device: Option<DeviceId>) -> Result<u64> {
        let mut body = json!({ "code": code });
        if let (Some(device), Some(body)) = (device, body.as_object_mut()) {
            body.insert("device".to_owned(), device_name(device).into());
        }
        let path = format!("{}/device-codes", self.path());
        number(&self.ask("POST", &path, Some(&body), None)?, "ends")
    }

    /// Without a device, everybody but this one. Gives whose access ended.
    pub fn end_access(&self, device: Option<DeviceId>) -> Result<Vec<DeviceId>> {
        let one = device.map(|device| format!("/{}", device_name(device)));
        let path = format!("{}/devices{}", self.path(), one.unwrap_or_default());
        let found = self.ask("DELETE", &path, None, None)?;
        let ended = found.get("ended").and_then(Value::as_array).ok_or(WRONG)?;
        let ended = ended.iter().map(|id| read_device(id.as_str()?));
        Ok(ended.collect::<Option<_>>().ok_or(WRONG)?)
    }

    /// The same for one that the server may not know, such as one that has not followed the vault there.
    pub fn end_access_if_there(&self, device: DeviceId) -> Result<()> {
        match self.end_access(Some(device)) {
            Err(error) if !error.is(Problem::Gone) => Err(error),
            _ => Ok(()),
        }
    }

    /// Ends the access of the devices that the vault has removed, and of those that somebody added who
    /// is not one of the others. `in_vault`: whether each device was removed. `leave_out` gets these
    /// before that: nobody may read what they saved, and later the server does not say who they were.
    /// Gives the devices that still have access: nobody else can add one.
    pub fn end_access_of_removed(
        &self,
        in_vault: &BTreeMap<DeviceId, bool>,
        mut leave_out: impl FnMut(BTreeSet<DeviceId>) -> Result<()>,
    ) -> Result<BTreeSet<DeviceId>> {
        for _ in 0..MOST_ENDINGS {
            let members = self.look()?.members;
            let added_by: BTreeMap<_, _> = members
                .iter()
                .map(|member| (member.device, member.added_by))
                .collect();
            let is_trusted = |device: DeviceId| {
                let mut next = Some(device);
                let mut seen = BTreeSet::new();
                while let Some(id) = next {
                    if let Some(is_removed) = in_vault.get(&id) {
                        return !is_removed;
                    }
                    match added_by.get(&id) {
                        Some(by) if seen.insert(id) => next = *by,
                        _ => return false,
                    }
                }
                // With a code of the owner of the server
                true
            };
            let ending: BTreeSet<_> = added_by
                .keys()
                .copied()
                .filter(|device| !is_trusted(*device))
                .collect();
            if ending.is_empty() {
                return Ok(added_by.into_keys().collect());
            }
            let strangers = ending.iter().filter(|id| !in_vault.contains_key(id));
            let strangers: BTreeSet<_> = strangers.copied().collect();
            if !strangers.is_empty() {
                leave_out(strangers)?;
            }
            for device in ending {
                self.end_access_if_there(device)?;
            }
            // One of them can have added another one since the list was made.
        }
        Err(Problem::Busy.into())
    }

    pub fn delete_vault(&self) -> Result<()> {
        let body = json!({ "confirm": vault_name(self.vault) });
        self.ask("DELETE", &self.path(), Some(&body), None)?;
        Ok(())
    }
}

/// The hash as it stands in a header.
fn quoted(hash: &str) -> String {
    format!("\"{hash}\"")
}

impl Storage for Server<'_> {
    fn list(&self) -> Result<List> {
        Ok(self.look()?.list)
    }

    fn unknown(&self) -> Result<usize> {
        let count = number(&self.ask("GET", &self.path(), None, None)?, "objects")?;
        Ok(usize::try_from(count).unwrap_or(usize::MAX))
    }

    fn get(&self, device: DeviceId) -> Result<Option<Stored>> {
        let ask = Ask {
            headers: vec![bearer(self.token)],
            most: MAX_FILE.saturating_add(1),
            ..Ask::default()
        };
        let answer = self.net.send("GET", &self.file_url(device)?, ask)?;
        if answer.status != 200 {
            return match problem_of(&answer, &self.net) {
                error if error.is(Problem::Gone) => Ok(None),
                error => Err(error),
            };
        }
        let tag = answer.header("etag").unwrap_or_default();
        // A proxy that compresses makes it weak.
        let tag = tag.strip_prefix("W/").unwrap_or(tag).trim_matches('"');
        Ok(Some(Stored {
            tag: tag.to_owned(),
            bytes: answer.body,
        }))
    }

    fn put(&self, device: DeviceId, bytes: &[u8], expected: Expected<'_>) -> Result<()> {
        if bytes.len() > MAX_FILE {
            return Err(Problem::TooLarge.into());
        }
        let condition = match expected {
            Expected::Nothing => ("if-none-match", secret("*")),
            Expected::Tag(tag) => ("if-match", secret(quoted(tag))),
        };
        let kind = ("content-type", secret("application/octet-stream"));
        let ask = Ask {
            headers: vec![bearer(self.token), kind, condition],
            body: bytes,
            most: MOST_JSON,
            wait: None,
        };
        let answer = self.net.send("PUT", &self.file_url(device)?, ask)?;
        if answer.status != 200 {
            return Err(problem_of(&answer, &self.net));
        }
        let given = answer.json().ok_or(WRONG)?;
        if text(&given, "hash")? != base64url(&sum(bytes)) {
            return Err(WRONG.into());
        }
        Ok(())
    }

    fn delete(&self, device: DeviceId, tag: &str) -> Result<()> {
        let ask = Ask {
            headers: vec![bearer(self.token), ("if-match", secret(quoted(tag)))],
            most: MOST_JSON,
            ..Ask::default()
        };
        let answer = self.net.send("DELETE", &self.file_url(device)?, ask)?;
        if answer.status == 200 {
            return answer.json().map(drop).ok_or_else(|| WRONG.into());
        }
        match problem_of(&answer, &self.net) {
            error if error.is(Problem::Gone) => Ok(()),
            error => Err(error),
        }
    }
}

// Access. What is in these requests is saved before they are sent, and they can be sent again.

/// An error unless a y3p server is at this address. Asked before a secret goes to one that somebody
/// typed.
pub(crate) fn find(net: &Net<'_>, address: &str) -> Result<()> {
    let found = match ask(net, (address, None), "GET", "info", None, None) {
        // Another path of the same server says so.
        Err(error) if error.is(Problem::Gone) => return Err(WRONG.into()),
        found => found?,
    };
    if text(&found, "name")? == "y3p" {
        Ok(())
    } else {
        Err(WRONG.into())
    }
}

/// With an invite, `vault` is the new one. A device code belongs to a vault, and the answer says which.
pub(crate) fn join(
    net: &Net<'_>,
    address: &str,
    code: &str,
    (device, token): (DeviceId, &str),
    vault: Option<VaultId>,
) -> Result<VaultId> {
    let is_code = code.len() == 43
        && code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte));
    // The server would only say that the request is wrong.
    if !is_code {
        return Err(Problem::Code.into());
    }
    let mut body = json!({ "code": code, "device": device_name(device), "token": token });
    if let (Some(vault), Some(body)) = (vault, body.as_object_mut()) {
        body.insert("vault".to_owned(), vault_name(vault).into());
    }
    let found = ask(net, (address, None), "POST", "join", Some(&body), None)?;
    let joined = read_vault(text(&found, "vault")?).ok_or(WRONG)?;
    if vault.is_some_and(|vault| vault != joined) {
        return Err(WRONG.into());
    }
    Ok(joined)
}

/// Another vault of the person with the token of `login`.
pub(crate) fn add_vault(
    login: &Server<'_>,
    vault: VaultId,
    (device, token): (DeviceId, &str),
) -> Result<()> {
    let body = json!({ "vault": vault_name(vault), "device": device_name(device), "token": token });
    login.ask("POST", "vaults", Some(&body), None).map(drop)
}

/// For this device under its new id. `login` has the token of the old one.
pub(crate) fn add_device(login: &Server<'_>, (device, token): (DeviceId, &str)) -> Result<()> {
    let body = json!({ "device": device_name(device), "token": token });
    let path = format!("{}/devices", login.path());
    login.ask("POST", &path, Some(&body), None).map(drop)
}
