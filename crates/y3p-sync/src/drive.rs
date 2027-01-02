//! Google Drive: `spec/sync.md`, section 6.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use y3p_client::{DriveSettings, Problem};
use y3p_core::{DeviceId, VaultId};

use crate::cloud::{Json, MOST_JSON, MOST_NAMES, MOST_PAGES, MOST_VAULTS, Session, id, text};
use crate::http::{Account, Answer, Ask, Cloud, MAX_FILE, Net, Result, hex, random, secret, sum};
use crate::names::{GOOGLE, device_in, file_name, query, read_vault, vault_name};
use crate::storage::{Expected, Info, List, Storage, Stored, whole};
use crate::time;

const FILES: &str = "/drive/v3/files";
const FOLDER: &str = "application/vnd.google-apps.folder";
const TOP: &str = "y3p";
const WRONG: Problem = Problem::NotStorage;
/// What an id can have beside letters and digits
const ID: &str = "-_";

/// By the order of these, the first one counts, for every client.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct File {
    created_ms: u64,
    id: String,
    name: String,
    size: u64,
    /// Empty if Drive does not say it.
    sum: String,
    modified_ms: Option<u64>,
}

fn problem_of(answer: &Answer, net: &Net<'_>) -> crate::Error {
    let json = answer.json();
    let reason = json.as_ref().and_then(|json| {
        json.get("error")?
            .get("errors")?
            .get(0)?
            .get("reason")?
            .as_str()
    });
    let problem = match (answer.status, reason) {
        (429 | 500.., _)
        | (403, Some("rateLimitExceeded" | "userRateLimitExceeded" | "dailyLimitExceeded")) => {
            Problem::Busy
        }
        (403, Some("storageQuotaExceeded")) => Problem::Full,
        (401 | 403, _) => Problem::Refused,
        _ => WRONG,
    };
    answer.problem(problem, net)
}

fn read_file(file: &Value) -> Result<File> {
    let file = file.as_object().ok_or(WRONG)?;
    let name = file.get("name").and_then(Value::as_str).ok_or(WRONG)?;
    Ok(File {
        created_ms: time::read_iso(text(file, "createdTime")).unwrap_or(0),
        id: id(file, "id", ID)?.to_owned(),
        name: name.to_owned(),
        size: text(file, "size").parse().unwrap_or(0),
        sum: text(file, "sha256Checksum").to_owned(),
        modified_ms: time::read_iso(text(file, "modifiedTime")),
    })
}

struct Requests<'a>(Session<'a>);

/// Either way, what a request sends.
enum Body<'a> {
    None,
    Json(&'a Value),
    Bytes(&'a str, &'a [u8]),
}

impl Requests<'_> {
    fn ask(
        &self,
        method: &'static str,
        path: &str,
        values: &[(&str, &str)],
        body: &Body<'_>,
        most: usize,
    ) -> Result<Answer> {
        let (kind, body) = match body {
            Body::None => (None, vec![]),
            Body::Json(json) => (Some("application/json"), json.to_string().into_bytes()),
            Body::Bytes(kind, bytes) => (Some(*kind), bytes.to_vec()),
        };
        let kind = kind.map(|kind| ("content-type", secret(kind)));
        let ask = Ask {
            headers: kind.into_iter().collect(),
            body: &body,
            most,
            wait: None,
        };
        let url = format!("{GOOGLE}{path}?{}", query(values));
        self.0.send(method, &url, &ask)
    }

    fn json(
        &self,
        method: &'static str,
        path: &str,
        values: &[(&str, &str)],
        body: &Body<'_>,
    ) -> Result<(Json, Option<u64>)> {
        let answer = self.ask(method, path, values, body, MOST_JSON)?;
        if answer.status != 200 {
            return Err(problem_of(&answer, &self.0.net));
        }
        Ok((answer.json().ok_or(WRONG)?, answer.time_ms()))
    }

    /// All that match, the one that counts first. Everything in the trash is left out.
    fn find(&self, question: &str) -> Result<(Vec<File>, Option<u64>)> {
        let question = format!("{question} and trashed = false");
        let fields = "incompleteSearch,nextPageToken,\
            files(id,name,size,sha256Checksum,createdTime,modifiedTime)";
        let mut files: Vec<File> = vec![];
        let mut tokens: Vec<String> = vec![];
        for _ in 0..MOST_PAGES {
            let mut values = vec![("q", &*question), ("fields", fields), ("pageSize", "1000")];
            values.extend(tokens.last().map(|token| ("pageToken", &**token)));
            let (json, time_ms) = self.json("GET", FILES, &values, &Body::None)?;
            let page = json.get("files").and_then(Value::as_array).ok_or(WRONG)?;
            if json.get("incompleteSearch") == Some(&Value::Bool(true)) {
                return Err(WRONG.into());
            }
            for file in page {
                files.push(read_file(file)?);
            }
            let ids: BTreeSet<_> = files.iter().map(|file| &file.id).collect();
            // One of them would be taken for a leftover of the other, and go.
            if files.len() > MOST_NAMES || ids.len() < files.len() {
                return Err(WRONG.into());
            }
            let next = match json.get("nextPageToken") {
                None => "",
                Some(next) => next.as_str().ok_or(WRONG)?,
            };
            if next.is_empty() {
                files.sort();
                return Ok((files, time_ms));
            }
            if tokens.iter().any(|token| token == next) {
                return Err(WRONG.into());
            }
            tokens.push(next.to_owned());
        }
        Err(WRONG.into())
    }

    /// `Gone` if it is not there, in the trash, or something else.
    fn check_folder(&self, folder: &str) -> Result<()> {
        let path = format!("{FILES}/{folder}");
        let fields = [("fields", "id,mimeType,trashed")];
        let answer = self.ask("GET", &path, &fields, &Body::None, MOST_JSON)?;
        if answer.status == 404 {
            return Err(Problem::Gone.into());
        }
        if answer.status != 200 {
            return Err(problem_of(&answer, &self.0.net));
        }
        let found = answer.json().ok_or(WRONG)?;
        if text(&found, "mimeType") == FOLDER && found.get("trashed") == Some(&Value::Bool(false)) {
            Ok(())
        } else {
            Err(Problem::Gone.into())
        }
    }

    /// The oldest folder with this name, wherever the user has put it: every device must find the same
    /// one.
    fn oldest(&self, name: &str) -> Result<Option<String>> {
        let question = format!("name = '{name}' and mimeType = '{FOLDER}'");
        let (files, _) = self.find(&question)?;
        let found = files.into_iter().find(|file| file.name == name);
        Ok(found.map(|file| file.id))
    }

    fn make_folder(&self, name: &str, parent: Option<&str>) -> Result<String> {
        let mut about = json!({ "name": name, "mimeType": FOLDER });
        if let (Some(parent), Some(about)) = (parent, about.as_object_mut()) {
            about.insert("parents".to_owned(), json!([parent]));
        }
        let fields = [("fields", "id,name")];
        let (made, _) = self.json("POST", FILES, &fields, &Body::Json(&about))?;
        Ok(id(&made, "id", ID)?.to_owned())
    }

    fn account(&self) -> Result<Account> {
        let fields = [("fields", "user(permissionId,emailAddress)")];
        let (found, _) = self.json("GET", "/drive/v3/about", &fields, &Body::None)?;
        let user = found.get("user").and_then(Value::as_object).ok_or(WRONG)?;
        let name = text(user, "emailAddress").chars().take(320);
        Ok(Account {
            cloud: Cloud::GoogleDrive,
            id: secret(id(user, "permissionId", ID)?),
            name: secret(name.collect::<String>()),
        })
    }

    /// Into the trash: Drive knows no conditions, so somebody can have saved there a moment ago.
    fn remove(&self, id: &str) -> Result<()> {
        let path = format!("{FILES}/{id}");
        let body = json!({ "trashed": true });
        let answer = self.ask(
            "PATCH",
            &path,
            &[("fields", "id")],
            &Body::Json(&body),
            MOST_JSON,
        )?;
        if matches!(answer.status, 200 | 404) {
            Ok(())
        } else {
            Err(problem_of(&answer, &self.0.net))
        }
    }
}

/// Where to keep this vault, for whoever connects it. Takes the folder that is there.
pub(crate) fn new_folder(account: &Account, vault: VaultId, net: Net<'_>) -> Result<DriveSettings> {
    let drive = Requests(Session::new(account.clone(), net));
    let found = drive.account()?;
    if found.id != account.id {
        return Err(Problem::Account.into());
    }
    let name = vault_name(vault);
    let folder = if let Some(folder) = drive.oldest(&name)? {
        folder
    } else {
        let top = match drive.oldest(TOP)? {
            Some(top) => top,
            None => drive.make_folder(TOP, None)?,
        };
        let made = drive.make_folder(&name, Some(&top))?;
        // Another device can have made one at the same moment.
        drive.oldest(&name)?.unwrap_or(made)
    };
    Ok(DriveSettings {
        account_id: found.id,
        account_name: found.name,
        folder_id: secret(folder),
    })
}

/// The vaults in the account with their folders, for somebody who has only the kit.
pub(crate) fn vaults(account: &Account, net: Net<'_>) -> Result<Vec<(VaultId, String)>> {
    let drive = Requests(Session::new(account.clone(), net));
    let (files, _) = drive.find(&format!("mimeType = '{FOLDER}'"))?;
    let mut vaults = BTreeMap::new();
    for file in files {
        if let Some(vault) = read_vault(&file.name) {
            vaults.entry(vault).or_insert(file.id);
        }
    }
    Ok(vaults.into_iter().take(MOST_VAULTS).collect())
}

pub(crate) struct Drive<'a> {
    drive: Requests<'a>,
    settings: &'a DriveSettings,
    is_checked: Cell<bool>,
}

impl<'a> Drive<'a> {
    pub fn new(settings: &'a DriveSettings, net: Net<'a>) -> Result<Self> {
        let folder = &*settings.folder_id;
        let is_id = (1..=200).contains(&folder.len())
            && folder
                .chars()
                .all(|char| char.is_ascii_alphanumeric() || ID.contains(char));
        if !is_id {
            return Err(WRONG.into());
        }
        let account = Account {
            cloud: Cloud::GoogleDrive,
            id: settings.account_id.clone(),
            name: settings.account_name.clone(),
        };
        Ok(Self {
            drive: Requests(Session::new(account, net)),
            settings,
            is_checked: Cell::new(false),
        })
    }

    /// Before anything is read or written.
    fn check_account(&self) -> Result<()> {
        if self.is_checked.get() {
            return Ok(());
        }
        if self.drive.account()?.id != self.settings.account_id {
            return Err(Problem::Account.into());
        }
        self.is_checked.set(true);
        Ok(())
    }

    fn in_folder(&self) -> Result<(Vec<File>, Option<u64>)> {
        self.check_account()?;
        let folder = &*self.settings.folder_id;
        let found = self.drive.find(&format!("'{folder}' in parents"))?;
        self.drive.check_folder(folder)?;
        Ok(found)
    }

    /// The files of a device, the one that counts first. Not from an earlier list: that one can be in
    /// the trash now.
    fn files_of(&self, device: DeviceId) -> Result<Vec<File>> {
        self.check_account()?;
        let (folder, name) = (&*self.settings.folder_id, file_name(device));
        let question = format!("'{folder}' in parents and name = '{name}'");
        let (mut files, _) = self.drive.find(&question)?;
        files.retain(|file| file.name == name);
        // Drive says the same if there is no folder.
        if files.is_empty() {
            self.drive.check_folder(folder)?;
        }
        Ok(files)
    }

    fn check_written(&self, answer: &Answer, bytes: &[u8]) -> Result<()> {
        // It was deleted meanwhile.
        if answer.status == 404 {
            return Err(Problem::Conflict.into());
        }
        if answer.status != 200 {
            return Err(problem_of(answer, &self.drive.0.net));
        }
        let stored = answer.json().ok_or(WRONG)?;
        let is_kept = stored.get("trashed") == Some(&Value::Bool(false))
            && text(&stored, "sha256Checksum") == hex(&sum(bytes));
        if is_kept {
            Ok(())
        } else {
            Err(Problem::Conflict.into())
        }
    }
}

impl Storage for Drive<'_> {
    fn list(&self) -> Result<List> {
        let (files, time_ms) = self.in_folder()?;
        let mut counted = BTreeMap::new();
        for file in files {
            if let Some(device) = device_in(&file.name) {
                counted.entry(device).or_insert(Info {
                    device,
                    size: file.size,
                    tag: file.sum,
                    saved_ms: file.modified_ms,
                });
            }
        }
        whole(counted.into_values().collect(), time_ms)
    }

    fn unknown(&self) -> Result<usize> {
        let (files, _) = self.in_folder()?;
        let unknown = files.iter().filter(|file| device_in(&file.name).is_none());
        Ok(unknown.count())
    }

    fn get(&self, device: DeviceId) -> Result<Option<Stored>> {
        let files = self.files_of(device)?;
        let Some(file) = files.first() else {
            return Ok(None);
        };
        let path = format!("{FILES}/{}", file.id);
        let most = MAX_FILE.saturating_add(1);
        let answer = self
            .drive
            .ask("GET", &path, &[("alt", "media")], &Body::None, most)?;
        match answer.status {
            200 => Ok(Some(Stored {
                tag: hex(&sum(&answer.body)),
                bytes: answer.body,
            })),
            404 => Ok(None),
            _ => Err(problem_of(&answer, &self.drive.0.net)),
        }
    }

    fn put(&self, device: DeviceId, bytes: &[u8], expected: Expected<'_>) -> Result<()> {
        if bytes.len() > MAX_FILE {
            return Err(Problem::TooLarge.into());
        }
        let files = self.files_of(device)?;
        let mut files = files.iter();
        let file = files.next();
        let is_expected = match (expected, file) {
            (Expected::Nothing, None) => true,
            (Expected::Tag(tag), Some(file)) => file.sum.is_empty() || file.sum == tag,
            _ => false,
        };
        if !is_expected {
            return Err(Problem::Conflict.into());
        }
        let fields = ("fields", "id,trashed,sha256Checksum");
        let answer = if let Some(file) = file {
            let path = format!("/upload{FILES}/{}", file.id);
            let values = [("uploadType", "media"), fields];
            let body = Body::Bytes("application/octet-stream", bytes);
            self.drive.ask("PATCH", &path, &values, &body, MOST_JSON)?
        } else {
            let edge = hex(&random::<16>()?);
            let about = json!({
                "name": file_name(device),
                "parents": [&*self.settings.folder_id],
            });
            let start = format!(
                "--{edge}\r\ncontent-type: application/json; charset=UTF-8\r\n\r\n{about}\r\n\
                 --{edge}\r\ncontent-type: application/octet-stream\r\n\r\n"
            );
            let end = format!("\r\n--{edge}--");
            let body = [start.as_bytes(), bytes, end.as_bytes()].concat();
            let kind = format!("multipart/related; boundary={edge}");
            let path = format!("/upload{FILES}");
            let values = [("uploadType", "multipart"), fields];
            let body = Body::Bytes(&kind, &body);
            self.drive.ask("POST", &path, &values, &body, MOST_JSON)?
        };
        self.check_written(&answer, bytes)?;
        // From tries whose answer got lost.
        files.try_for_each(|file| self.drive.remove(&file.id))
    }

    fn delete(&self, device: DeviceId, tag: &str) -> Result<()> {
        let files = self.files_of(device)?;
        let sum = files.first().map_or("", |file| &file.sum);
        if !sum.is_empty() && !tag.is_empty() && sum != tag {
            return Err(Problem::Conflict.into());
        }
        files
            .iter()
            .try_for_each(|file| self.drive.remove(&file.id))
    }
}
