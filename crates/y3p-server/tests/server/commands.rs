//! The commands of the owner, each as a process of its own beside a real server.

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde_json::json;
use tokio::time::sleep;

use crate::process::{PROGRAM, Running};
use crate::tools::{Folder, device, file, hash, ids, secret, vault};

struct Said {
    code: Option<i32>,
    out: String,
    problem: String,
}

impl Said {
    #[track_caller]
    fn done(self) -> String {
        assert_eq!(self.code, Some(0), "{}", self.problem);
        self.out.trim().to_owned()
    }

    #[track_caller]
    fn fails(self, code: i32, with: &str) {
        assert_eq!(self.code, Some(code), "{} {}", self.out, self.problem);
        assert!(self.problem.contains(with), "{}", self.problem);
        assert_eq!(self.out, "");
    }
}

/// Runs a command, whose question gets this answer.
fn answered(folder: &Folder, arguments: &[&str], answer: &str) -> Said {
    let mut child = Command::new(PROGRAM)
        .args(arguments)
        .env("Y3P_DATA", &folder.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It can end without a question.
    let _ = child.stdin.take().unwrap().write_all(answer.as_bytes());
    let output = child.wait_with_output().unwrap();
    Said {
        code: output.status.code(),
        out: String::from_utf8(output.stdout).unwrap(),
        problem: String::from_utf8(output.stderr).unwrap(),
    }
}

fn run(folder: &Folder, arguments: &[&str]) -> Said {
    answered(folder, arguments, "")
}

/// A new person with this vault, whose first device has a file.
async fn person(server: &Running, folder: &Folder, of: &str, name: &str) {
    let code = run(folder, &["invite"]).done();
    server.join(&code, Some(of), name).await.ok();
    server.put(of, name, "file").await.ok();
}

/// A server with the vault `home` and these devices beside `one`, all with files.
async fn home(others: &[&str]) -> (Folder, Running) {
    let folder = Folder::new();
    let server = Running::start(&folder, "");
    person(&server, &folder, "home", "one").await;
    for name in others {
        server.add("home", "one", name).await;
        server.put("home", name, "file").await.ok();
    }
    (folder, server)
}

fn text(folder: &Folder, name: &str) -> String {
    folder.0.join(name).to_str().unwrap().to_owned()
}

/// Everything but what a look at it changes.
fn rows(folder: &Folder) -> Vec<String> {
    let database = Connection::open(folder.database()).unwrap();
    let all = "SELECT hex(id) || person || hex(cursor) || apart FROM vaults
        UNION ALL SELECT hex(vault) || hex(device) || state || stored FROM devices
        UNION ALL SELECT hex(hash) || ifnull(device, '-') FROM tokens
        UNION ALL SELECT hex(hash) || state FROM codes
        UNION ALL SELECT hex(vault) || hex(device) || hex(hash) FROM files";
    let mut statement = database.prepare(all).unwrap();
    let rows = statement.query_map([], |row| row.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

/// Whether something of a `restore` is still there.
fn is_staged(folder: &Folder) -> bool {
    let mut names = std::fs::read_dir(&folder.0).unwrap();
    names.any(|entry| {
        let name = entry.unwrap().file_name();
        name.to_str().unwrap().starts_with("y3p.sqlite.new-")
    })
}

/// Runs a command, and `meanwhile` while its question waits for a `yes`.
async fn interrupted(
    folder: &Folder,
    arguments: &[&str],
    meanwhile: impl Future<Output = ()>,
) -> Said {
    let mut child = Command::new(PROGRAM)
        .args(arguments)
        .env("Y3P_DATA", &folder.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut asked = Vec::new();
    let mut problems = child.stderr.take().unwrap();
    while !asked.ends_with(b"to go on: ") {
        let mut byte = [0];
        problems.read_exact(&mut byte).unwrap();
        asked.push(byte[0]);
    }
    meanwhile.await;
    child.stdin.take().unwrap().write_all(b"yes\n").unwrap();
    let mut problem = String::new();
    problems.read_to_string(&mut problem).unwrap();
    let output = child.wait_with_output().unwrap();
    Said {
        code: output.status.code(),
        out: String::from_utf8(output.stdout).unwrap(),
        problem,
    }
}

fn mode(path: &Path) -> u32 {
    path.metadata().unwrap().permissions().mode() & 0o777
}

#[tokio::test]
async fn people_shows_everybody_and_no_secret() {
    let folder = Folder::new();
    run(&folder, &["people"]).fails(1, "there is no database");
    assert!(!folder.database().exists());
    let server = Running::start(&folder, "");
    assert!(run(&folder, &["people"]).done().contains("nobody yet"));
    person(&server, &folder, "home", "one").await;
    server.add("home", "one", "two").await;
    server.put("home", "two", "file").await.ok();
    server
        .end("home", "one", &format!("/{}", device("two")))
        .await
        .ok();
    server.make("one", "more").await.ok();
    person(&server, &folder, "foreign", "stranger").await;

    let all = run(&folder, &["people"]).done();
    let lines: Vec<&str> = all.lines().collect();
    assert_eq!(lines.len(), 9, "{all}");
    assert!(lines[0].starts_with("person 1, since 20"), "{all}");
    let two = lines.iter().find(|line| line.contains(&device("two")));
    assert!(two.unwrap().contains("without access"), "{all}");
    let more = lines
        .iter()
        .find(|line| line.contains(&format!("device {}", device("more"))));
    assert!(more.unwrap().contains("has access") && more.unwrap().ends_with("no file"));
    assert!(all.contains(&vault("home")) && all.contains(&vault("foreign")));
    assert!(!all.contains("counts apart"));
    for name in ["one", "two", "more", "stranger"] {
        assert!(!all.contains(&secret(name)) && !all.contains(&hash(name.as_bytes())));
    }
}

#[tokio::test]
async fn a_limit_counts_after_the_next_start() {
    let (folder, server) = home(&[]).await;
    let all = run(&folder, &["limit"]).done();
    assert_eq!(all.lines().count(), 21);
    assert!(all.lines().any(|line| {
        let mut words = line.split_whitespace();
        words.next() == Some("space") && words.next() == Some("256")
    }));
    run(&folder, &["limit", "vaults", "1"]).done();
    let all = run(&folder, &["limit"]).done();
    assert_eq!(all.matches("(default ").count(), 1, "{all}");
    assert!(all.contains("(default 8)"), "{all}");
    server.make("one", "second").await.ok();
    server.kill();

    let server = Running::start(&folder, "");
    server.make("one", "third").await.is("full");
    for (name, value) in [
        ("other", "1"),
        ("vaults", "0"),
        ("vaults", "1000001"),
        ("vaults", "many"),
        ("time-request", "29"),
        ("time-idle", "29"),
    ] {
        assert_eq!(run(&folder, &["limit", name, value]).code, Some(2));
    }
    run(&folder, &["limit", "vaults", "default"]).done();
    assert!(!run(&folder, &["limit"]).done().contains("default"));
    server.kill();
    let server = Running::start(&folder, "");
    server.make("one", "third").await.ok();
}

#[tokio::test]
async fn a_code_of_the_owner_works_above_the_limit() {
    let (folder, server) = home(&["two"]).await;
    server.kill();
    run(&folder, &["limit", "devices", "2"]).done();
    let server = Running::start(&folder, "");
    server.code("home", "one", "code", None).await.ok();
    server.join(&secret("code"), None, "three").await.is("full");

    let home = vault("home");
    let code = run(&folder, &["device-code", &home]).done();
    server.join(&code, None, "three").await.ok();
    server.join(&code, None, "four").await.is("code");

    let only = ["device-code", &home, "--device", &device("four")];
    let code = run(&folder, &only).done();
    server.join(&code, None, "five").await.is("code");
    server.join(&code, None, "four").await.ok();

    let taken = ["device-code", &home, "--device", &device("one")];
    run(&folder, &taken).fails(1, "nothing was changed");
    run(&folder, &["device-code", &vault("other")]).fails(1, "there is none");
    run(&folder, &["device-code", "home"]).fails(2, "32 of the digits");
}

/// A thief has removed the others.
#[tokio::test]
async fn a_code_can_end_all_access_first() {
    let (folder, server) = home(&["thief"]).await;
    person(&server, &folder, "foreign", "stranger").await;
    server.make("thief", "hidden").await.ok();
    server.end("home", "thief", "").await.ok();
    server.code("home", "thief", "later", None).await.ok();
    let home = vault("home");
    let owner = run(&folder, &["device-code", &home]).done();

    let all = ["device-code", &home, "--end-all"];
    let before = rows(&folder);
    for answer in ["", "no\n", "y\n"] {
        answered(&folder, &all, answer).fails(1, "nothing was changed");
    }
    assert_eq!(rows(&folder), before);

    let list = server.list("home", "thief").await.ok();
    let wait = |of: &str, by: &str, cursor: &str| {
        let ask = server.changes(of, by, cursor);
        tokio::spawn(async move { ask.send().await })
    };
    let waiting = wait("home", "thief", list["cursor"].as_str().unwrap());
    let list = server.list("foreign", "stranger").await.ok();
    let other = wait("foreign", "stranger", list["cursor"].as_str().unwrap());
    sleep(Duration::from_millis(300)).await;
    assert!(!waiting.is_finished());
    let start = Instant::now();
    let code = answered(&folder, &all, "yes\n").done();
    waiting.await.unwrap().is("unauthorized");
    assert!(start.elapsed() < Duration::from_secs(5));
    // Nothing changed for this one.
    assert!(!other.is_finished());

    server.join(&secret("later"), None, "x").await.is("code");
    server.join(&owner, None, "x").await.is("code");
    server.join(&code, None, "thief").await.is("taken");
    server.join(&code, None, "one").await.is("taken");
    server.join(&code, None, "new").await.ok();
    assert_eq!(server.devices("home", "new").await, ids(&["new"]));
    let files = server.list("home", "new").await.ok();
    assert_eq!(files["files"].as_array().unwrap().len(), 2);
    let people = run(&folder, &["people"]).done();
    assert_eq!(people.matches("counts apart").count(), 1, "{people}");

    // Without a file, the vault goes with its last device.
    let gone = ["device-code", &vault("hidden"), "--end-all", "--yes"];
    assert!(run(&folder, &gone).done().contains("Make an invite"));
    assert!(!run(&folder, &["people"]).done().contains(&vault("hidden")));
}

/// Such as by a command of a later version.
#[tokio::test]
async fn a_change_by_another_process_wakes_who_waits() {
    let (folder, server) = home(&[]).await;
    let list = server.list("home", "one").await.ok();
    let ask = server.changes("home", "one", list["cursor"].as_str().unwrap());
    let waiting = tokio::spawn(async move { ask.send().await });
    sleep(Duration::from_millis(1_500)).await;
    assert!(!waiting.is_finished());
    let start = Instant::now();
    let database = Connection::open(folder.database()).unwrap();
    let changed = database.execute("UPDATE vaults SET cursor = zeroblob(16)", []);
    assert_eq!(changed, Ok(1));
    let answer = waiting.await.unwrap().ok();
    assert_ne!(answer["cursor"], list["cursor"]);
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn a_vault_counts_with_the_others_again() {
    let (folder, server) = home(&["two"]).await;
    server.kill();
    run(&folder, &["limit", "vaults", "2"]).done();
    let server = Running::start(&folder, "");
    server.make("two", "own").await.ok();
    server.put("own", "own", "file").await.ok();
    server.make("one", "third").await.is("full");
    server.end("home", "one", "").await.ok();
    let apart = || run(&folder, &["people"]).done().contains("counts apart");
    assert!(apart());

    let own = vault("own");
    let said = run(&folder, &["count-together", &own]).done();
    assert!(said.contains("again"));
    let said = run(&folder, &["count-together", &own]).done();
    assert!(said.contains("nothing was changed"));
    server.make("one", "third").await.is("full");
    // The removed device is found again, but does not lead to this vault any more.
    server.end("home", "one", "").await.ok();
    assert!(!apart());
    run(&folder, &["count-together", &vault("other")]).fails(1, "there is none");
}

#[tokio::test]
async fn a_vault_and_a_person_are_removed_after_a_question() {
    let (folder, server) = home(&["two"]).await;
    server.make("two", "more").await.ok();
    server.put("more", "more", "file").await.ok();
    person(&server, &folder, "foreign", "stranger").await;
    let before = rows(&folder);
    let home = vault("home");
    for command in [["remove-vault", &home], ["remove-person", "1"]] {
        answered(&folder, &command, "no\n").fails(1, "nothing was changed");
        run(&folder, &command).fails(1, "Type yes to go on");
    }
    run(&folder, &["remove-vault", &vault("other"), "--yes"]).fails(1, "there is none");
    run(&folder, &["remove-person", "9", "--yes"]).fails(1, "there is none");
    run(&folder, &["remove-person", "one", "--yes"]).fails(2, "a number");
    assert_eq!(rows(&folder), before);

    answered(&folder, &["remove-vault", &home], "yes\n").done();
    server.list("home", "one").await.is("unauthorized");
    server.list("more", "more").await.ok();
    assert!(run(&folder, &["people"]).done().contains("counts apart"));

    run(&folder, &["remove-person", "1", "--yes"]).done();
    server.list("more", "more").await.is("unauthorized");
    server.list("foreign", "stranger").await.ok();
    assert_eq!(run(&folder, &["people"]).done().lines().count(), 3);
    // The number means nobody else later.
    person(&server, &folder, "new", "new").await;
    run(&folder, &["remove-person", "1", "--yes"]).fails(1, "there is none");
}

#[tokio::test]
async fn a_backup_is_whole_while_the_server_writes() {
    let (folder, server) = home(&[]).await;
    let mut stored = hash(&file("home", "one", "file"));
    let mut number = 0;
    let mut round = 0;
    // Where a backup takes no time, only one upload fits into each.
    while round < 5 || number < 6 {
        round += 1;
        let name = text(&folder, &format!("backup-{round}"));
        let copy = folder.0.join(&name);
        let mut backup = Command::new(PROGRAM)
            .args(["backup", "--data"])
            .arg(&folder.0)
            .arg(&copy)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut all = vec![stored.clone()];
        while backup.try_wait().unwrap().is_none() {
            number += 1;
            let mut body = file("home", "one", &format!("{number}"));
            body.resize(200_000, 7);
            let put = server
                .file("PUT", "home", "one")
                .header("If-Match", &format!("\"{stored}\""))
                .bytes(body.clone());
            // Only 120 a minute are taken.
            let answer = put.send().await;
            if answer.word() == "ok" {
                stored = hash(&body);
                all.push(stored.clone());
            }
        }
        assert!(backup.wait().unwrap().success());
        assert_eq!(mode(&copy), 0o600);
        for end in [".part", "-wal", "-shm", "-journal"] {
            assert!(!Path::new(&format!("{name}{end}")).exists(), "{end}");
        }
        let database = Connection::open(&copy).unwrap();
        let data: Vec<u8> = database
            .query_row("SELECT data FROM files", [], |row| row.get(0))
            .unwrap();
        assert!(all.contains(&hash(&data)), "round {round}");
        let before = std::fs::read(&copy).unwrap();
        run(&folder, &["backup", &name]).fails(1, "exists already");
        assert_eq!(std::fs::read(&copy).unwrap(), before);
    }
    let name = text(&folder, "cut-off");
    std::fs::write(format!("{name}.part"), "something").unwrap();
    run(&folder, &["backup", &name]).fails(1, "cut off");
    assert!(!Path::new(&name).exists());
}

/// A backup, and then every way in which access can end or change.
#[tokio::test]
async fn restore_brings_no_ended_access_back() {
    let names = ["stays", "removed", "left", "returns", "maker"];
    let (folder, server) = home(&names).await;
    server.make("one", "deleted").await.ok();
    server.put("deleted", "deleted", "file").await.ok();
    server.make("maker", "made").await.ok();
    server.put("made", "made", "file").await.ok();
    server.code("home", "one", "unused", None).await.ok();
    let invite = run(&folder, &["invite"]).done();
    let backup = text(&folder, "backup");
    run(&folder, &["backup", &backup]).done();

    let path = |name: &str| format!("/{}", device(name));
    server.end("home", "one", &path("removed")).await.ok();
    server.end("home", "one", &path("maker")).await.ok();
    server.end("home", "left", &path("left")).await.ok();
    server.end("home", "returns", &path("returns")).await.ok();
    let back = [
        "device-code",
        &vault("home"),
        "--device",
        &device("returns"),
    ];
    let code = run(&folder, &back).done();
    let again = json!({ "code": code, "device": device("returns"), "token": secret("again") });
    let join = server.ask("POST", "/v1/join").json(&again);
    join.send().await.ok();
    server.add("home", "one", "new").await;
    server.put("home", "new", "file").await.ok();
    server.add("home", "one", "short").await;
    server.end("home", "one", &path("short")).await.ok();
    run(&folder, &["remove-vault", &vault("deleted"), "--yes"]).done();
    person(&server, &folder, "late", "late").await;
    let change = server
        .file("PUT", "home", "one")
        .header(
            "If-Match",
            &format!("\"{}\"", hash(&file("home", "one", "file"))),
        )
        .bytes(file("home", "one", "newer"));
    change.send().await.ok();

    let restore = ["restore", &backup];
    run(&folder, &["restore", &backup, "--yes"]).fails(1, "stop it first");
    server.list("home", "one").await.ok();
    server.kill();
    let before = rows(&folder);
    let asked = answered(&folder, &restore, "no\n");
    assert!(asked.problem.contains("not in the backup: 1."));
    asked.fails(1, "nothing was changed");
    assert_eq!(rows(&folder), before);
    let said = answered(&folder, &restore, "yes\n");
    // `one`, `stays` and `made`
    let access =
        "keep their access: 3. Devices in the backup that lose it, because it ended since: 5.";
    assert!(said.problem.contains(access), "{}", said.problem);
    assert!(said.done().starts_with("Restored. "));
    assert!(!is_staged(&folder));
    assert_eq!(mode(&folder.database()), 0o600);

    let server = Running::start(&folder, "");
    let list = server.list("home", "one").await.ok();
    let mut known = ids(&names);
    known.push(device("one"));
    known.sort();
    let files = list["files"].as_array().unwrap().iter();
    let files: Vec<&str> = files.map(|file| file["device"].as_str().unwrap()).collect();
    assert_eq!(files, known);
    let old = server.file("GET", "home", "one").send().await;
    assert_eq!(old.body, file("home", "one", "file"));
    assert_eq!(server.devices("home", "one").await, ids(&["one", "stays"]));
    server.list("home", "stays").await.ok();
    for name in [
        "removed", "left", "returns", "again", "maker", "new", "short",
    ] {
        server.list("home", name).await.is("unauthorized");
    }
    server.list("deleted", "deleted").await.is("unauthorized");
    server.list("late", "late").await.is("unauthorized");
    server.list("made", "made").await.ok();
    let people = run(&folder, &["people"]).done();
    assert_eq!(people.matches("counts apart").count(), 1, "{people}");

    server.join(&secret("unused"), None, "x").await.is("code");
    server.join(&invite, Some("x"), "x").await.is("code");
    // Ids that were used up stay so, and a device that left can come back.
    for name in ["removed", "maker", "short"] {
        let code = ["device-code", &vault("home"), "--device", &device(name)];
        run(&folder, &code).fails(1, "nothing was changed");
    }
    for name in ["left", "returns"] {
        let only = ["device-code", &vault("home"), "--device", &device(name)];
        let code = run(&folder, &only).done();
        // An old token is never taken again.
        server.join(&code, None, name).await.is("taken");
        let body = json!({ "code": code, "device": device(name), "token": secret(&code) });
        let join = server.ask("POST", "/v1/join").json(&body);
        join.send().await.ok();
    }

    // The database from before is there as a whole.
    let kept = std::fs::read_dir(&folder.0).unwrap().find_map(|entry| {
        let path = entry.unwrap().path();
        path.to_str()?
            .contains("y3p.sqlite.before-")
            .then_some(path)
    });
    let kept = kept.unwrap();
    assert_eq!(mode(&kept), 0o600);
    let old = Connection::open(&kept).unwrap();
    let vaults: i64 = old
        .query_row("SELECT count(*) FROM vaults", [], |row| row.get(0))
        .unwrap();
    assert_eq!(vaults, 3);
}

/// Without the database that is replaced, nobody knows which access ended.
#[tokio::test]
async fn restore_ends_all_access_if_it_cannot_know() {
    let (first, server) = home(&["two"]).await;
    let backup = text(&first, "backup");
    run(&first, &["backup", &backup]).done();
    server.kill();

    for how in ["damaged", "other", "empty", "missing", "old tables"] {
        let folder = Folder::new();
        let has_database = how != "missing";
        match how {
            "damaged" => {
                let mut bytes = std::fs::read(first.database()).unwrap();
                let middle = 4096..bytes.len();
                bytes[middle].fill(0xaa);
                std::fs::write(folder.database(), bytes).unwrap();
            }
            "other" => {
                std::fs::write(folder.database(), "no database at all").unwrap();
                std::fs::write(text(&folder, "y3p.sqlite-wal"), "an old log").unwrap();
            }
            // Such as one that a new container made
            "empty" => drop(run(&folder, &["invite"]).done()),
            "old tables" => {
                std::fs::copy(&backup, folder.database()).unwrap();
                let database = Connection::open(folder.database()).unwrap();
                database.execute_batch("DROP TABLE limits").unwrap();
            }
            _ => {}
        }
        if has_database {
            let asked = run(&folder, &["restore", &backup]);
            assert_eq!(asked.problem.contains("cannot be read"), how != "empty");
            asked.fails(1, "nothing was changed");
        }
        let arguments = ["restore", &backup, "--yes"];
        let said = if has_database {
            run(&folder, &arguments).done()
        } else {
            run(&folder, &arguments[..2]).done()
        };
        let all = if how == "empty" {
            "keep their access: 0. Devices in the backup that lose it, because it ended since: 2."
        } else {
            "each device needs a code"
        };
        assert!(said.contains(all), "{how}: {said}");
        assert!(!folder.0.join("y3p.sqlite-wal").exists());

        let server = Running::start(&folder, "");
        for name in ["one", "two"] {
            server.list("home", name).await.is("unauthorized");
        }
        // Each comes back with its id and its file.
        let code = run(&folder, &["device-code", &vault("home")]).done();
        let body = json!({ "code": code, "device": device("one"), "token": secret("new") });
        let join = server.ask("POST", "/v1/join").json(&body);
        join.send().await.ok();
        let list = server.list("home", "new").await.ok();
        assert_eq!(list["files"].as_array().unwrap().len(), 2, "{how}");
    }
}

#[tokio::test]
async fn a_damaged_backup_replaces_nothing() {
    let (folder, server) = home(&[]).await;
    let backup = text(&folder, "backup");
    run(&folder, &["backup", &backup]).done();
    server.kill();
    let before = rows(&folder);
    let good = std::fs::read(&backup).unwrap();
    let marker = file("home", "one", "file");
    let at = good
        .windows(marker.len())
        .position(|bytes| bytes == marker)
        .unwrap();
    let mut changed = good.clone();
    changed[at + marker.len() - 1] ^= 1;
    for (name, bytes) in [
        ("changed", &changed[..]),
        ("cut", &good[..good.len() - 4096]),
        ("empty", &[]),
        ("text", b"no database"),
    ] {
        let file = text(&folder, name);
        std::fs::write(&file, bytes).unwrap();
        let said = run(&folder, &["restore", &file, "--yes"]);
        assert_eq!((said.code, said.out.as_str()), (Some(1), ""), "{name}");
        assert_eq!(rows(&folder), before, "{name}");
        assert!(!is_staged(&folder));
    }
    let missing = text(&folder, "missing");
    run(&folder, &["restore", &missing, "--yes"]).fails(1, "cannot open");
    assert!(!Path::new(&missing).exists());
}

#[tokio::test]
async fn what_others_can_use_is_refused_or_narrowed() {
    let (folder, server) = home(&[]).await;
    server.kill();
    let set = |path: &Path, mode| {
        std::fs::set_permissions(path, PermissionsExt::from_mode(mode)).unwrap();
    };
    for open in [0o755, 0o710, 0o701] {
        set(&folder.0, open);
        run(&folder, &["people"]).fails(1, "chmod 700");
        run(&folder, &["serve"]).fails(1, "chmod 700");
        assert_eq!(mode(&folder.0), open);
    }
    set(&folder.0, 0o700);
    set(&folder.database(), 0o644);
    let said = run(&folder, &["people"]);
    assert!(said.problem.contains("now only its owner can"));
    said.done();
    assert_eq!(mode(&folder.database()), 0o600);
    assert_eq!(run(&folder, &["people"]).problem, "");
}

#[test]
fn health_says_whether_the_server_answers() {
    let folder = Folder::new();
    let server = Running::start(&folder, "");
    let address = server.address.to_string();
    run(&folder, &["health", "--listen", &address]).done();
    server.kill();
    run(&folder, &["health", "--listen", &address]).fails(1, "does not answer");
}

#[tokio::test]
async fn the_command_and_info_give_the_server_version() {
    let folder = Folder::new();
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        run(&folder, &["--version"]).done(),
        format!("y3p-server {version}")
    );
    let server = Running::start(&folder, "");
    let info = server.ask("GET", "/v1/info").send().await.ok();
    assert_eq!(info["version"], version);
    server.kill();
}

#[test]
fn help_is_no_mistake() {
    let folder = Folder::new();
    let help = run(&folder, &["--help"]).done();
    assert!(help.starts_with("usage: ") && help.contains("restore <file>"));
}

#[tokio::test]
async fn a_new_code_of_the_owner_ends_the_one_before() {
    let (folder, server) = home(&["thief"]).await;
    server.kill();
    run(&folder, &["limit", "codes", "1"]).done();
    let server = Running::start(&folder, "");
    // Codes of a thief do not keep the owner out.
    server.code("home", "thief", "code", None).await.ok();
    server.code("home", "one", "more", None).await.is("full");
    let home = vault("home");
    let only = ["device-code", &home, "--device", &device("three")];
    let (first, bound) = (run(&folder, &["device-code", &home]), run(&folder, &only));
    let (second, bound_again) = (run(&folder, &["device-code", &home]), run(&folder, &only));
    server.join(&first.done(), None, "x").await.is("code");
    server.join(&bound.done(), None, "three").await.is("code");
    server.join(&second.done(), None, "two").await.ok();
    server.join(&bound_again.done(), None, "three").await.ok();
    server.join(&secret("code"), None, "four").await.ok();
}

#[tokio::test]
async fn an_answer_is_only_for_what_was_shown() {
    let (folder, server) = home(&[]).await;
    let home = vault("home");
    let again = async || {
        let delete = server.ask("DELETE", &format!("/v1/vaults/{home}"));
        let body = json!({ "confirm": home });
        let old = server.list("home", "one").await.status == 200;
        let by = if old { "one" } else { "second" };
        delete.token(by).json(&body).send().await.ok();
        // Another vault that looks the same
        let code = run(&folder, &["invite"]).done();
        let name = if old { "second" } else { "third" };
        server.join(&code, Some("home"), name).await.ok();
        server.put("home", name, "file").await.ok();
    };
    let removed = interrupted(&folder, &["remove-vault", &home], again()).await;
    removed.fails(1, "not as it was shown");
    server.list("home", "second").await.ok();
    let ended = ["device-code", &home, "--end-all"];
    interrupted(&folder, &ended, again())
        .await
        .fails(1, "not as it was shown");
    server.list("home", "third").await.ok();

    let person = async || {
        let people = run(&folder, &["people"]).done();
        people.split([' ', ',']).nth(1).unwrap().to_owned()
    };
    let number = person().await;
    let more = async {
        server.make("third", "more").await.ok();
    };
    let removed = interrupted(&folder, &["remove-person", &number], more).await;
    removed.fails(1, "not as it was shown");
    server.list("more", "more").await.ok();

    // A thief cannot stop this by changing the devices or files.
    let change = async { server.add("home", "third", "thief").await };
    interrupted(&folder, &ended, change).await.done();
    server.list("home", "thief").await.is("unauthorized");
}

#[tokio::test]
async fn a_backup_with_any_name_is_never_replaced_or_deleted() {
    let (folder, server) = home(&[]).await;
    let backup = text(&folder, "y3p.sqlite.new");
    run(&folder, &["backup", &backup]).done();
    run(&folder, &["backup", &text(&folder, "y3p.sqlite-journal")]).fails(1, "another one");
    let before = std::fs::read(&backup).unwrap();
    server.kill();
    run(&folder, &["restore", &backup, "--yes"]).done();
    assert_eq!(std::fs::read(&backup).unwrap(), before);

    // Another one is finished while this one is written.
    let server = Running::start(&folder, "");
    let mut large = file("home", "one", "");
    large.resize(4 * 1024 * 1024, 1);
    let old = hash(&file("home", "one", "file"));
    let put = server.file("PUT", "home", "one");
    let put = put.header("If-Match", &format!("\"{old}\"")).bytes(large);
    put.send().await.ok();
    let target = folder.0.join("target");
    let mut child = Command::new(PROGRAM)
        .args(["backup", target.to_str().unwrap()])
        .env("Y3P_DATA", &folder.0)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    while !folder.0.join("target.part").exists() {
        assert!(child.try_wait().unwrap().is_none(), "it was too fast");
    }
    std::fs::write(&target, "of another one").unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(1));
    assert_eq!(std::fs::read(&target).unwrap(), b"of another one");
    assert!(!folder.0.join("target.part").exists());
}

/// Such as with a database of another server.
#[tokio::test]
async fn a_token_keeps_access_only_for_the_same_device() {
    for (of, by) in [("other", "one"), ("home", "two")] {
        let (here, server) = home(&[]).await;
        server.kill();
        let there = Folder::new();
        let server = Running::start(&there, "");
        let code = run(&there, &["invite"]).done();
        let body = json!({
            "code": code, "vault": vault(of), "device": device(by), "token": secret("one"),
        });
        let join = server.ask("POST", "/v1/join").json(&body);
        join.send().await.ok();
        let backup = text(&there, "backup");
        run(&there, &["backup", &backup]).done();
        run(&here, &["restore", &backup, "--yes"]).done();
        let server = Running::start(&here, "");
        server.list(of, "one").await.is("unauthorized");
    }
}

#[tokio::test]
async fn a_backup_has_nothing_but_our_tables() {
    let (folder, server) = home(&[]).await;
    server.kill();
    for (name, more, code) in [
        (
            "trigger",
            "CREATE TRIGGER sqliteXstat1 AFTER UPDATE ON devices BEGIN SELECT 1; END",
            1,
        ),
        ("table", "CREATE TABLE sqliteXstat4 (a)", 1),
        ("statistics", "ANALYZE", 0),
    ] {
        let backup = text(&folder, name);
        run(&folder, &["backup", &backup]).done();
        Connection::open(&backup)
            .unwrap()
            .execute_batch(more)
            .unwrap();
        let said = run(&folder, &["restore", &backup, "--yes"]);
        assert_eq!(said.code, Some(code), "{name} {}", said.problem);
    }
}

#[tokio::test]
async fn restore_keeps_a_vault_with_the_others() {
    let (folder, server) = home(&["two"]).await;
    server.make("two", "own").await.ok();
    server.put("own", "own", "file").await.ok();
    server.end("home", "one", "").await.ok();
    let backup = text(&folder, "backup");
    run(&folder, &["backup", &backup]).done();
    run(&folder, &["count-together", &vault("own")]).done();
    server.kill();
    run(&folder, &["restore", &backup, "--yes"]).done();
    let server = Running::start(&folder, "");
    let apart = || run(&folder, &["people"]).done().contains("counts apart");
    assert!(!apart());
    server.end("home", "one", "").await.ok();
    assert!(!apart());
}

#[tokio::test]
async fn whoever_is_removed_cannot_stop_that_by_saving() {
    for command in ["remove-vault", "remove-person"] {
        let (folder, server) = home(&["two"]).await;
        server.make("one", "more").await.ok();
        let home = vault("home");
        let of = if command == "remove-vault" {
            &home
        } else {
            "1"
        };
        let meanwhile = async {
            let old = hash(&file("home", "one", "file"));
            let put = server.file("PUT", "home", "one");
            let put = put.header("If-Match", &format!("\"{old}\""));
            put.bytes(file("home", "one", &"x".repeat(9_000)))
                .send()
                .await
                .ok();
            server.add("home", "one", "three").await;
            server.put("home", "three", "file").await.ok();
            let delete = server.ask("DELETE", &format!("/v1/vaults/{}", vault("more")));
            let body = json!({ "confirm": vault("more") });
            delete.token("more").json(&body).send().await.ok();
        };
        let said = interrupted(&folder, &[command, of], meanwhile).await;
        assert!(said.done().contains("was deleted"));
        server.list("home", "one").await.is("unauthorized");
    }
    let (folder, _server) = home(&[]).await;
    let asked = run(&folder, &["remove-person", "1"]);
    asked.fails(1, "also what is saved until you answer");
}

/// The log of the lost database would bring back what it has.
#[tokio::test]
async fn restore_takes_no_log_of_a_lost_database() {
    let (folder, server) = home(&["thief"]).await;
    let backup = text(&folder, "backup");
    run(&folder, &["backup", &backup]).done();
    let old = hash(&file("home", "one", "file"));
    let put = server.file("PUT", "home", "one");
    let put = put.header("If-Match", &format!("\"{old}\""));
    put.bytes(file("home", "one", "newer")).send().await.ok();
    server.kill();
    std::fs::remove_file(folder.database()).unwrap();
    let log = folder.0.join("y3p.sqlite-wal");
    let before = std::fs::read(&log).unwrap();
    assert!(!before.is_empty());

    for command in ["invite", "people", "serve"] {
        run(&folder, &[command]).fails(1, "the database is gone");
        assert!(!folder.database().exists());
        assert_eq!(std::fs::read(&log).unwrap(), before);
    }
    let said = run(&folder, &["restore", &backup]).done();
    let kept = said.split("begin with ").nth(1).unwrap();
    let kept = kept.split(": ").next().unwrap();
    assert_eq!(std::fs::read(format!("{kept}-wal")).unwrap(), before);

    let server = Running::start(&folder, "");
    for name in ["one", "thief"] {
        server.list("home", name).await.is("unauthorized");
    }
    let code = run(&folder, &["device-code", &vault("home")]).done();
    server.join(&code, None, "new").await.ok();
    let path = format!("/v1/vaults/{}/files/{}", vault("home"), device("one"));
    let stored = server.ask("GET", &path).token("new").send().await;
    assert_eq!(stored.body, file("home", "one", "file"));
}
