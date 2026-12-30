//! The program itself, as another process.

use std::io::{BufRead, BufReader, Read};
use std::ops::Deref;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde_json::json;
use tokio::time::sleep;

use crate::tools::{Answer, Ask, Client, Folder, device, file, hash, secret, vault};

pub const PROGRAM: &str = env!("CARGO_BIN_EXE_y3p-server");

pub struct Running {
    child: Child,
    client: Client,
}

impl Deref for Running {
    type Target = Client;

    fn deref(&self) -> &Client {
        &self.client
    }
}

/// A test that fails leaves no server behind.
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Running {
    /// Starts the server, through a shell with `before` if that is not empty.
    pub fn start(folder: &Folder, before: &str) -> Self {
        Self::with(folder, before, "")
    }

    fn with(folder: &Folder, before: &str, option: &str) -> Self {
        let run = format!("{before} exec \"$0\" serve --data \"$1\" --listen 127.0.0.1:0 {option}");
        let mut child = Command::new("sh")
            .args(["-c", &run, PROGRAM])
            .arg(&folder.0)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        let mut problems = BufReader::new(child.stderr.as_mut().unwrap());
        problems.read_line(&mut line).unwrap();
        let address = line.trim().strip_prefix("listening on ").expect(&line);
        Self {
            client: Client {
                address: address.parse().unwrap(),
            },
            child,
        }
    }

    async fn first(&self, folder: &Folder) {
        let invite = Command::new(PROGRAM)
            .args(["invite", "--data"])
            .arg(&folder.0)
            .output()
            .unwrap();
        assert!(invite.status.success());
        let code = String::from_utf8(invite.stdout).unwrap();
        let body = json!({
            "code": code.trim(), "vault": vault("home"), "device": device("one"),
            "token": secret("one"),
        });
        self.ask("POST", "/v1/join").json(&body).send().await.ok();
    }

    fn upload(&self, body: &[u8], before: Option<&str>) -> Ask {
        let path = format!("/v1/vaults/{}/files/{}", vault("home"), device("one"));
        let ask = self.ask("PUT", &path).token("one").bytes(body.to_vec());
        match before {
            Some(before) => ask.header("If-Match", &format!("\"{before}\"")),
            None => ask.header("If-None-Match", "*"),
        }
    }

    async fn list(&self) -> Answer {
        self.client.list("home", "one").await
    }

    /// Ends it at once, and gives everything that it wrote.
    pub fn kill(mut self) -> String {
        self.child.kill().unwrap();
        self.output()
    }

    /// Ends it as a system does, so that its log is whole.
    pub fn stop(mut self) -> String {
        self.tell_to_end();
        self.output()
    }

    fn tell_to_end(&self) {
        let id = self.child.id().to_string();
        let told = Command::new("sh").args(["-c", "kill \"$0\"", &id]).status();
        assert!(told.unwrap().success());
    }

    /// Everything that it wrote and nobody read, after its end.
    fn output(&mut self) -> String {
        self.child.wait().unwrap();
        let mut all = String::new();
        self.child
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut all)
            .unwrap();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut all)
            .unwrap();
        all
    }
}

fn large(number: usize) -> Vec<u8> {
    let mut body = file("home", "one", &format!("{number} "));
    body.resize(300_000 + number, 1);
    body
}

#[tokio::test(flavor = "multi_thread")]
async fn a_killed_server_has_nothing_half() {
    let folder = Folder::new();
    let mut server = Running::start(&folder, "");
    server.first(&folder).await;
    let mut last: Option<String> = None;
    let mut number = 0;
    let mut during = 0;
    let mut confirmed = 0;
    for round in 0..100_u64 {
        // A busy computer needs longer until an upload is through.
        if round >= 25 && confirmed > 0 && during > 0 {
            break;
        }
        // Uploads one after the other, until the server is gone.
        let kill = Duration::from_millis(5 + round * 3);
        let start = Instant::now();
        let mut sent = None;
        while start.elapsed() < kill {
            let body = large(number);
            number += 1;
            let ask = server.upload(&body, last.as_deref());
            let answer = tokio::spawn(async move { Answer::read(ask.begin(0).await).await });
            sent = Some(hash(&body));
            while !answer.is_finished() && start.elapsed() < kill {
                sleep(Duration::from_micros(200)).await;
            }
            if !answer.is_finished() {
                break;
            }
            answer.await.unwrap().unwrap().ok();
            last = sent.take();
            confirmed += 1;
        }
        during += usize::from(sent.is_some());
        server.kill();

        let database = Connection::open(folder.database()).unwrap();
        let sound: String = database
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(sound, "ok");
        let stored: Option<(Vec<u8>, i64)> = database
            .query_row("SELECT data, size FROM files", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .ok();
        drop(database);
        server = Running::start(&folder, "");
        let list = server.list().await.ok();
        // What was confirmed is there, or the one that was on its way: each as a whole.
        let found = stored.map(|(data, size)| {
            assert_eq!(i64::try_from(data.len()).unwrap(), size);
            assert_eq!(list["files"][0]["hash"], hash(&data));
            hash(&data)
        });
        assert!(
            found == last || (sent.is_some() && found == sent),
            "round {round}"
        );
        last = found;
    }
    assert!(
        confirmed > 0 && during > 0,
        "{confirmed} of {number} uploads, {during} cut off"
    );
    server.kill();
}

#[tokio::test]
async fn a_full_disk_refuses_changes_and_still_reads() {
    let folder = Folder::new();
    let server = Running::start(&folder, "");
    server.first(&folder).await;
    server.upload(&large(0), None).send().await.ok();
    server.kill();

    // No file of this process can grow over 1 or 2 MiB, depending on the shell. For SQLite that
    // is a disk without space.
    let server = Running::start(&folder, "trap '' XFSZ; ulimit -f 2048;");
    let mut body = large(0);
    let before = hash(&body);
    body.resize(4 * 1024 * 1024, 2);
    for _ in 0..3 {
        server
            .upload(&body, Some(&before))
            .send()
            .await
            .is("unavailable");
        let list = server.list().await.ok();
        assert_eq!(list["files"][0]["hash"], before);
    }
    let output = server.kill();
    assert!(output.contains("the database failed"), "{output}");

    let server = Running::start(&folder, "");
    server.upload(&body, Some(&before)).send().await.ok();
    server.kill();
}

#[tokio::test]
async fn a_database_that_fails_gives_an_error() {
    let folder = Folder::new();
    let server = Running::start(&folder, "");
    server.first(&folder).await;
    let database = Connection::open(folder.database()).unwrap();
    // Somebody else holds the database for too long.
    database.execute_batch("BEGIN IMMEDIATE").unwrap();
    server
        .upload(&large(0), None)
        .send()
        .await
        .is("unavailable");
    server.list().await.ok();
    database
        .execute_batch("ROLLBACK; DROP TABLE files")
        .unwrap();
    server
        .upload(&large(0), None)
        .send()
        .await
        .is("unavailable");
    server.list().await.is("unavailable");
    server.ask("GET", "/v1/info").send().await.ok();
    server.kill();
}

/// The first look of a day at the database also cleans up. Reading does not depend on that.
#[tokio::test]
async fn reading_works_while_nothing_can_be_cleaned_up() {
    let folder = Folder::new();
    let server = Running::start(&folder, "");
    server.first(&folder).await;
    server.upload(&large(0), None).send().await.ok();
    let database = Connection::open(folder.database()).unwrap();
    // A code whose time was over long ago
    database
        .execute_batch("INSERT INTO codes (hash, ends, state) VALUES (x'00', 5, 0)")
        .unwrap();
    database.execute_batch("BEGIN IMMEDIATE").unwrap();
    for _ in 0..3 {
        server.list().await.ok();
    }
    database.execute_batch("ROLLBACK").unwrap();
    server.kill();
}

#[tokio::test]
async fn the_log_has_no_secret_and_no_id() {
    let folder = Folder::new();
    let server = Running::start(&folder, "");
    server.first(&folder).await;
    server.upload(&large(0), None).send().await.ok();
    server.list().await.ok();
    let path = format!("/v1/vaults/{}/changes?after=private", vault("home"));
    server.ask("GET", &path).token("one").send().await.ok();
    server
        .ask("GET", "/private/path")
        .send()
        .await
        .is("notFound");
    server.ask("PRIVATE", "/v1/info").send().await.is("method");
    let database = Connection::open(folder.database()).unwrap();
    database.execute_batch("DROP TABLE files").unwrap();
    server.list().await.is("unavailable");
    let output = server.stop();

    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.len(), 8, "{output}");
    let words: Vec<&str> = lines[1].split(' ').collect();
    assert_eq!(
        words[2..5],
        ["PUT", "/v1/vaults/{vault}/files/{device}", "200"]
    );
    assert!(words[0].starts_with("20") && words[1].len() == 8);
    assert_eq!((words.len(), words[6]), (7, "ms"));
    let words: Vec<&str> = lines[3].split(' ').collect();
    assert_eq!((words.len(), words[5], words[7]), (8, "waited", "s"));
    let output = output.to_lowercase();
    for private in [
        vault("home"),
        device("one"),
        secret("one"),
        "private".to_owned(),
        "127.0.0.1".to_owned(),
    ] {
        assert!(!output.contains(&private.to_lowercase()), "{output}");
    }
}

#[tokio::test]
async fn the_log_says_who_asked_if_the_owner_wants_it() {
    let folder = Folder::new();
    let server = Running::with(&folder, "", "--log-ids");
    server.first(&folder).await;
    server.list().await.ok();
    let output = server.stop();
    let line = output.lines().nth(1).unwrap();
    let who = format!(" vault {:.4} device {:.4}", vault("home"), device("one"));
    assert!(line.ends_with(&who), "{output}");
    assert!(!output.contains(&vault("home")) && !output.contains(&device("one")));
}

/// Nobody reads the log, so its queue is full.
#[tokio::test]
async fn a_full_log_does_not_hold_up_the_end() {
    let folder = Folder::new();
    let mut server = Running::start(&folder, "");
    // A pipe has 64 KiB, and 1,000 lines wait.
    let requests = 4_000;
    for _ in 0..requests {
        server.ask("GET", "/v1/info").send().await.ok();
    }
    let start = Instant::now();
    server.tell_to_end();
    while server.child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(8), "it still runs");
        sleep(Duration::from_millis(20)).await;
    }
    assert!(server.child.wait().unwrap().success());
    let lines = server.output().lines().count();
    assert!(lines < requests, "the log was never full: {lines}");
}

#[test]
fn wrong_arguments_say_how_to_use_it() {
    let folder = Folder::new();
    let data = folder.0.to_str().unwrap();
    for arguments in [
        &[][..],
        &["serve"],
        &["other", "--data", data],
        &["serve", "--data", data, "--proxy", "somewhere"],
        &["invite", "--data", data, "--listen", "127.0.0.1:0"],
        &["invite", "--data", data, "--data", data],
        &["invite", "--data"],
        &["people"],
        &["limit", "devices", "--data", data],
        &["backup", "--data", data],
        &["remove-vault", "--data", data, "--yes"],
        &["count-together", "--data", data, "--yes", "x"],
        &["people", "--data", data, "--end-all"],
    ] {
        let output = Command::new(PROGRAM).args(arguments).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.starts_with("usage: "), "{arguments:?} {text}");
    }
}

#[test]
fn only_the_owner_reads_the_data() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new();
    let data = folder.0.join("new/data");
    let output = Command::new(PROGRAM)
        .args(["invite", "--data"])
        .arg(&data)
        .output()
        .unwrap();
    assert!(output.status.success());
    let mode = |path: &std::path::Path| path.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&data), 0o700);
    assert_eq!(mode(&data.join("y3p.sqlite")), 0o600);
}

#[test]
fn a_database_of_another_version_is_left_alone() {
    for made in ["PRAGMA user_version = 99", "CREATE TABLE of_others (a)"] {
        let folder = Folder::new();
        let database = Connection::open(folder.database()).unwrap();
        database.execute_batch(made).unwrap();
        drop(database);
        let before = std::fs::read(folder.database()).unwrap();
        let output = Command::new(PROGRAM)
            .args(["invite", "--data"])
            .arg(&folder.0)
            .output()
            .unwrap();
        assert!(!output.status.success() && output.stdout.is_empty());
        let problem = String::from_utf8(output.stderr).unwrap();
        assert!(problem.contains("another version"), "{problem}");
        assert_eq!(std::fs::read(folder.database()).unwrap(), before);

        // Also if its last changes are still in its log, as after a crash
        let database = Connection::open(folder.database()).unwrap();
        database
            .execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE last (a)")
            .unwrap();
        let crashed = Folder::new();
        let files = ["y3p.sqlite", "y3p.sqlite-wal"];
        let read = |folder: &Folder| files.map(|name| std::fs::read(folder.0.join(name)).unwrap());
        for name in files {
            std::fs::copy(folder.0.join(name), crashed.0.join(name)).unwrap();
        }
        let before = read(&crashed);
        let output = Command::new(PROGRAM)
            .args(["invite", "--data"])
            .arg(&crashed.0)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(read(&crashed), before);
    }
}

#[tokio::test]
async fn origins_replace_the_default_and_can_be_turned_off() {
    let folder = Folder::new();
    for origins in ["none", "https://one.example,https://two.example:8443"] {
        let server = Running::with(&folder, "", &format!("--origins {origins}"));
        let info = server.ask("GET", "/v1/info");
        info.send().await.ok();
        for origin in [
            "https://web.y3p.app",
            "https://one.example",
            "https://two.example:8443",
        ] {
            let answer = info.clone().header("Origin", origin).send().await;
            if origins.split(',').any(|value| value == origin) {
                answer.ok();
                assert_eq!(answer.header("access-control-allow-origin"), Some(origin));
            } else {
                answer.is("origin");
                assert_eq!(answer.header("access-control-allow-origin"), None);
            }
        }
    }
}
