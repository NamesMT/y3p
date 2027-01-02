//! OneDrive: `spec/sync.md`, section 7. Whose account a login belongs to, only the sign-in knows.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use y3p_client::Problem;
use y3p_core::{DeviceId, VaultId};

use crate::cloud::{Json, MOST_JSON, MOST_NAMES, MOST_PAGES, MOST_VAULTS, Session, id, text};
use crate::http::{Account, Answer, Ask, MAX_FILE, Net, Result, secret};
use crate::names::{self, GRAPH, device_in, file_name, read_vault, vault_name};
use crate::storage::{Expected, Info, List, Storage, Stored, whole};
use crate::time;

const WRONG: Problem = Problem::NotStorage;
/// What an id can have beside letters and digits
const ID: &str = "!-_";
/// The folder of y3p, whatever its name is, and wherever the user moves it.
const ROOT: &str = "/v1.0/me/drive/special/approot";
const ITEMS: &str = "/v1.0/me/drive/items";

fn folder_url(vault: VaultId) -> String {
    format!("{GRAPH}{ROOT}:/{}", vault_name(vault))
}

fn problem_of(answer: &Answer, net: &Net<'_>) -> crate::Error {
    let json = answer.json();
    let code = json
        .as_ref()
        .and_then(|json| json.get("error")?.get("code")?.as_str());
    let problem = match (answer.status, code) {
        (507, _) | (_, Some("quotaLimitReached")) => Problem::Full,
        (423 | 429 | 500.., _) | (_, Some("activityLimitReached")) => Problem::Busy,
        (401 | 403, _) => Problem::Refused,
        _ => WRONG,
    };
    answer.problem(problem, net)
}

/// Whether OneDrive itself says so, and not somebody on the way.
fn is_missing(answer: &Answer) -> bool {
    let json = || answer.json();
    answer.status == 404
        && json().is_some_and(|json| json.get("error").is_some_and(Value::is_object))
}

fn info_of(device: DeviceId, item: &Json) -> Result<Info> {
    let tag = text(item, "eTag");
    // The tag goes into a header.
    let is_tag = (1..=200).contains(&tag.len()) && tag.bytes().all(|byte| byte.is_ascii_graphic());
    let is_file = item.get("file").is_some_and(Value::is_object);
    let size = item.get("size").and_then(Value::as_u64);
    Ok(Info {
        device,
        size: size.filter(|_| is_tag && is_file).ok_or(WRONG)?,
        tag: tag.to_owned(),
        saved_ms: time::read_iso(text(item, "lastModifiedDateTime")),
    })
}

struct Requests<'a>(Session<'a>);

impl Requests<'_> {
    fn ask(&self, method: &'static str, url: &str) -> Result<Answer> {
        self.send(method, url, vec![], &[])
    }

    fn send(
        &self,
        method: &'static str,
        url: &str,
        headers: Vec<(&'static str, &str)>,
        body: &[u8],
    ) -> Result<Answer> {
        let headers = headers.into_iter();
        let ask = Ask {
            headers: headers.map(|(name, value)| (name, secret(value))).collect(),
            body,
            most: MOST_JSON,
            wait: None,
        };
        self.0.send(method, url, &ask)
    }

    /// `None` if nothing is there.
    fn item(&self, url: &str) -> Result<Option<Json>> {
        let answer = self.ask("GET", url)?;
        if is_missing(&answer) {
            return Ok(None);
        }
        if answer.status != 200 {
            return Err(problem_of(&answer, &self.0.net));
        }
        Ok(Some(answer.json().ok_or(WRONG)?))
    }

    /// Everything in a folder, by name.
    fn children(&self, folder: &str) -> Result<(BTreeMap<String, Json>, Option<u64>)> {
        let list = format!("{folder}/children");
        let mut url = format!("{list}?$select=name,size,eTag,lastModifiedDateTime,file,folder");
        let mut items = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for _ in 0..MOST_PAGES {
            let answer = self.ask("GET", &url)?;
            seen.insert(url.clone());
            if is_missing(&answer) {
                return Err(Problem::Gone.into());
            }
            if answer.status != 200 {
                return Err(problem_of(&answer, &self.0.net));
            }
            let time_ms = answer.time_ms();
            let page = answer.json().ok_or(WRONG)?;
            for item in page.get("value").and_then(Value::as_array).ok_or(WRONG)? {
                let item = item.as_object().ok_or(WRONG)?;
                let name = item.get("name").and_then(Value::as_str).ok_or(WRONG)?;
                if items.len() >= MOST_NAMES
                    || items.insert(name.to_owned(), item.clone()).is_some()
                {
                    return Err(WRONG.into());
                }
            }
            let Some(next) = page.get("@odata.nextLink") else {
                return Ok((items, time_ms));
            };
            let next = next.as_str().ok_or(WRONG)?;
            // The login goes only to the same list.
            let is_same = next.split_once('?').is_some_and(|(place, query)| {
                place == list
                    && query
                        .bytes()
                        .all(|byte| byte.is_ascii_graphic() && byte != b'#')
            });
            if !is_same || seen.contains(next) {
                return Err(WRONG.into());
            }
            next.clone_into(&mut url);
        }
        Err(WRONG.into())
    }

    /// The id of the folder at this address. `Gone` if no folder is there.
    fn folder(&self, url: &str) -> Result<String> {
        let found = self.item(url)?;
        let found = found.filter(|found| found.get("folder").is_some_and(Value::is_object));
        Ok(id(&found.ok_or(Problem::Gone)?, "id", ID)?.to_owned())
    }

    /// `None` if the file went meanwhile. `given`: what OneDrive says is the address of its bytes.
    fn download(&self, file: &str, given: &str) -> Result<Option<Vec<u8>>> {
        let most = MAX_FILE.saturating_add(1);
        let net = &self.0.net;
        let mut problem = None;
        // It is a login by itself, so ours never goes along.
        let host = names::split(given).filter(|given| given.scheme == "https");
        if host.is_some_and(|given| !given.host.is_empty() && !given.host.contains('@')) {
            let ask = Ask {
                most,
                ..Ask::default()
            };
            match net.send("GET", given, ask) {
                Ok(answer) if answer.status == 200 => return Ok(Some(answer.body)),
                // Not our login was refused.
                Ok(answer) if matches!(answer.status, 429 | 500..) => {
                    problem = Some(answer.problem(Problem::Busy, net));
                }
                Ok(_) => problem = Some(WRONG.into()),
                Err(crate::Error::Stopped) => return Err(crate::Error::Stopped),
                Err(error) => problem = Some(error),
            }
        }
        // Until now, this is a redirect, which nobody follows. Microsoft ends the addresses above from
        // April 2027 on, and then it gives the file here.
        let ask = Ask {
            most,
            ..Ask::default()
        };
        let answer = match self.0.send("GET", &format!("{file}:/content"), &ask) {
            Err(crate::Error::Stopped) => return Err(crate::Error::Stopped),
            answer => answer.map_err(|error| problem.unwrap_or(error))?,
        };
        if is_missing(&answer) {
            return Ok(None);
        }
        if answer.status != 200 {
            return Err(problem_of(&answer, net));
        }
        Ok(Some(answer.body))
    }
}

/// Makes the folder of this vault, if there is none. Only for whoever connects it.
pub(crate) fn new_folder(account: &Account, vault: VaultId, net: Net<'_>) -> Result<()> {
    let drive = Requests(Session::new(account.clone(), net));
    // Asking for the folder of y3p makes it. OneDrive makes others only in a folder with an id: 400
    // with its name.
    let root = drive.folder(&format!("{GRAPH}{ROOT}"))?;
    let url = format!("{GRAPH}{ITEMS}/{root}/children");
    let about = json!({
        "name": vault_name(vault),
        "folder": {},
        "@microsoft.graph.conflictBehavior": "fail",
    });
    let kind = ("content-type", "application/json");
    let answer = drive.send("POST", &url, vec![kind], about.to_string().as_bytes())?;
    // 409: it is there already.
    if !matches!(answer.status, 200 | 201 | 409) {
        return Err(problem_of(&answer, &net));
    }
    drive.folder(&folder_url(vault)).map(drop)
}

/// The vaults in the account, for somebody who has only the kit.
pub(crate) fn vaults(account: &Account, net: Net<'_>) -> Result<Vec<VaultId>> {
    let drive = Requests(Session::new(account.clone(), net));
    let (items, _) = drive.children(&format!("{GRAPH}{ROOT}"))?;
    let folders = items
        .iter()
        .filter(|(_, item)| item.get("folder").is_some_and(Value::is_object));
    let vaults = folders.filter_map(|(name, _)| read_vault(name));
    Ok(vaults.take(MOST_VAULTS).collect())
}

pub(crate) struct OneDrive<'a> {
    drive: Requests<'a>,
    folder: String,
}

impl<'a> OneDrive<'a> {
    pub fn new(account: Account, vault: VaultId, net: Net<'a>) -> Self {
        Self {
            drive: Requests(Session::new(account, net)),
            folder: folder_url(vault),
        }
    }

    fn url(&self, device: DeviceId) -> String {
        format!("{}/{}", self.folder, file_name(device))
    }

    /// With the address of its bytes. `None` if there is no file, or no folder.
    fn look(&self, device: DeviceId) -> Result<Option<(Info, String)>> {
        let Some(item) = self.drive.item(&self.url(device))? else {
            return Ok(None);
        };
        // OneDrive takes a name in upper case for the same one.
        if text(&item, "name") != file_name(device) {
            return Err(WRONG.into());
        }
        let given = text(&item, "@microsoft.graph.downloadUrl").to_owned();
        Ok(Some((info_of(device, &item)?, given)))
    }
}

impl Storage for OneDrive<'_> {
    fn list(&self) -> Result<List> {
        let (items, time_ms) = self.drive.children(&format!("{}:", self.folder))?;
        let files = items
            .iter()
            .filter_map(|(name, item)| Some(info_of(device_in(name)?, item)));
        whole(files.collect::<Result<_>>()?, time_ms)
    }

    fn unknown(&self) -> Result<usize> {
        let (items, _) = self.drive.children(&format!("{}:", self.folder))?;
        Ok(items
            .keys()
            .filter(|name| device_in(name).is_none())
            .count())
    }

    fn get(&self, device: DeviceId) -> Result<Option<Stored>> {
        for _ in 0..2 {
            let Some((file, given)) = self.look(device)? else {
                self.drive.folder(&self.folder)?;
                return Ok(None);
            };
            let bytes = self.drive.download(&self.url(device), &given)?;
            let size = usize::try_from(file.size).unwrap_or(usize::MAX);
            let size = size.min(MAX_FILE.saturating_add(1));
            if let Some(bytes) = bytes.filter(|bytes| bytes.len() == size) {
                return Ok(Some(Stored {
                    bytes,
                    tag: file.tag,
                }));
            }
            // Its device can have saved it in between. Otherwise it was cut off.
        }
        Err(WRONG.into())
    }

    fn put(&self, device: DeviceId, bytes: &[u8], expected: Expected<'_>) -> Result<()> {
        if bytes.len() > MAX_FILE {
            return Err(Problem::TooLarge.into());
        }
        let file = self.look(device)?.map(|(file, _)| file);
        let is_expected = match (expected, &file) {
            (Expected::Nothing, None) => true,
            (Expected::Tag(tag), Some(file)) => file.tag == tag,
            _ => false,
        };
        if !is_expected {
            // Not if the folder is gone.
            if file.is_none() {
                self.drive.folder(&self.folder)?;
            }
            return Err(Problem::Conflict.into());
        }
        let kind = ("content-type", "application/octet-stream");
        let answer = if let Some(Info { tag, .. }) = &file {
            // Without the condition, a write would make a file again that went, and its folder.
            let url = format!("{}:/content", self.url(device));
            self.drive
                .send("PUT", &url, vec![kind, ("if-match", tag)], bytes)?
        } else {
            // In the folder with this id: a path would make the folder again if it went.
            let folder = self.drive.folder(&self.folder)?;
            let name = file_name(device);
            let url = format!(
                "{GRAPH}{ITEMS}/{folder}:/{name}:/content?@microsoft.graph.conflictBehavior=fail"
            );
            self.drive.send("PUT", &url, vec![kind], bytes)?
        };
        if is_missing(&answer) || matches!(answer.status, 409 | 412) {
            return Err(Problem::Conflict.into());
        }
        if !matches!(answer.status, 200 | 201) {
            return Err(problem_of(&answer, &self.drive.0.net));
        }
        let given = answer.json().ok_or(WRONG)?;
        let size = given.get("size").and_then(Value::as_u64);
        let is_it = text(&given, "name") == file_name(device)
            && size.and_then(|size| usize::try_from(size).ok()) == Some(bytes.len());
        // OneDrive has only a checksum of its own, so this looks at the file itself.
        let is_kept = is_it
            && self
                .get(device)?
                .is_some_and(|stored| stored.bytes == bytes);
        if is_kept {
            Ok(())
        } else {
            Err(Problem::Conflict.into())
        }
    }

    fn delete(&self, device: DeviceId, tag: &str) -> Result<()> {
        let condition = (!tag.is_empty()).then_some(("if-match", tag));
        let headers = condition.into_iter().collect();
        let answer = self.drive.send("DELETE", &self.url(device), headers, &[])?;
        if is_missing(&answer) {
            return self.drive.folder(&self.folder).map(drop);
        }
        match answer.status {
            200 | 204 => Ok(()),
            412 => Err(Problem::Conflict.into()),
            _ => Err(problem_of(&answer, &self.drive.0.net)),
        }
    }
}
