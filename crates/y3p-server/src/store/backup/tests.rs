//! `restore` is killed after each of its steps. The process that is killed is this test again.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use rusqlite::Connection;

use super::{Restore, encode, with_end};
use crate::commands::open;
use crate::store::{Expected, Store};
use crate::values::{DeviceId, Hash, VaultId};
use crate::{Env, Error, System};

const NAME: &str = "store::backup::tests::a_killed_restore_loses_nothing";
const FOLDER: &str = "Y3P_TEST_FOLDER";
const STEP: &str = "Y3P_TEST_STEP";

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let mut name = [0; 8];
        assert!(System.random(&mut name).is_ok());
        let path = std::env::temp_dir().join(format!("y3p-server-{}", encode(&name)));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        Self(path)
    }

    fn copy(&self) -> Self {
        let copy = Self::new();
        for entry in std::fs::read_dir(&self.0).unwrap() {
            let from = entry.unwrap().path();
            std::fs::copy(&from, copy.0.join(from.file_name().unwrap())).unwrap();
        }
        copy
    }

    fn database(&self) -> PathBuf {
        self.0.join("y3p.sqlite")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn good<T>(result: Result<T, Error>) -> T {
    result.map_err(|error| error.parts()).unwrap()
}

fn vault() -> VaultId {
    VaultId::parse(&"a1".repeat(16)).unwrap()
}

fn has_access(store: &mut Store, name: &str) -> bool {
    store.ask(Hash::of(name.as_bytes())).is_ok()
}

/// A device whose token is its name, with a file.
fn join(store: &mut Store, code: &str, name: &str, new: bool) {
    let device = DeviceId::parse(&format!("{:016x}", name.len())).unwrap();
    let token = Hash::of(name.as_bytes());
    let code = Hash::of_secret(code).unwrap();
    good(store.join(code, device, token, new.then(vault)));
    let data = name.as_bytes();
    let expected = Some(&Expected::Nothing);
    good(store.write_file(token, vault(), device, expected, Hash::of(data), data));
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    Readable,
    /// It has a table that no version of ours made.
    Unknown,
    /// Not even SQLite can read it.
    Damaged,
    /// Only the log is left.
    Missing,
    /// The same, with an empty file.
    Empty,
}

/// A backup in which the thief has access, and the files of a killed server where only the log
/// has the end of that.
fn after_a_crash(how: How) -> Folder {
    let folder = Folder::new();
    let (_open, mut store) = open(&folder.0, true).unwrap();
    let invite = good(store.invite()).0;
    join(&mut store, &invite, "one", true);
    let code = good(store.device_code(vault(), None, None)).unwrap();
    join(&mut store, &code, "thief", false);
    store.backup(&folder.0.join("backup")).unwrap();
    let checkpoint = "PRAGMA wal_checkpoint(TRUNCATE)";
    store
        .connection
        .query_row(checkpoint, [], |_| Ok(()))
        .unwrap();
    let thief = DeviceId::parse(&format!("{:016x}", "thief".len())).unwrap();
    good(store.end_device(Hash::of(b"one"), vault(), thief));
    let (token, one) = (
        Hash::of(b"one"),
        DeviceId::parse(&format!("{:016x}", 3)).unwrap(),
    );
    let before = Some(&Expected::File(token));
    let newer = b"newer";
    good(store.write_file(token, vault(), one, before, Hash::of(newer), newer));
    if how == How::Unknown {
        store
            .connection
            .execute_batch("CREATE TABLE more (a)")
            .unwrap();
    }
    let copy = folder.copy();
    let mut bytes = std::fs::read(copy.database()).unwrap();
    match how {
        How::Damaged => bytes[..100].fill(0),
        How::Missing => std::fs::remove_file(copy.database()).unwrap(),
        How::Empty => bytes.clear(),
        _ => {}
    }
    if how != How::Missing {
        std::fs::write(copy.database(), bytes).unwrap();
    }
    copy
}

fn prepare(folder: &Path) -> Restore {
    let backup = folder.join("backup");
    Restore::prepare(folder.join("y3p.sqlite"), &backup, &System).unwrap()
}

fn kill_after(folder: &Path, step: usize) {
    let mut done = 0;
    let old = folder.join("y3p.sqlite.before-1");
    let result = prepare(folder).install(&old, &mut || {
        done += 1;
        if done == step {
            let id = std::process::id().to_string();
            Command::new("kill").args(["-9", &id]).status().unwrap();
            std::thread::park();
        }
    });
    result.unwrap();
}

#[test]
fn a_killed_restore_loses_nothing() {
    if let Some(folder) = std::env::var_os(FOLDER) {
        let step = std::env::var(STEP).unwrap().parse().unwrap();
        return kill_after(Path::new(&folder), step);
    }
    for (how, all) in [
        (How::Readable, 2),
        (How::Unknown, 5),
        (How::Damaged, 5),
        (How::Missing, 4),
        (How::Empty, 5),
    ] {
        let readable = how == How::Readable;
        let crashed = after_a_crash(how);
        // The log matters: without it, the thief is back.
        let has_all = matches!(how, How::Readable | How::Unknown);
        let without = crashed.copy();
        std::fs::remove_file(with_end(&without.database(), "-wal")).unwrap();
        if has_all {
            assert!(has_access(&mut open(&without.0, false).unwrap().1, "thief"));
        }

        let mut steps = 0;
        loop {
            let folder = crashed.copy();
            let run = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME])
                .env(FOLDER, &folder.0)
                .env(STEP, (steps + 1).to_string())
                .output()
                .unwrap();
            let killed = run.status.signal() == Some(9);
            assert!(killed || run.status.success(), "{run:?}");

            // What `serve` finds then. In a copy, because it changes something.
            match open(&folder.copy().0, true) {
                Ok((_open, mut store)) => {
                    assert!(!has_access(&mut store, "thief"), "{steps}");
                    assert_eq!(has_access(&mut store, "one"), readable);
                    let files = "SELECT count(*) FROM files";
                    let files: i64 = store
                        .connection
                        .query_row(files, [], |row| row.get(0))
                        .unwrap();
                    assert_eq!(files, 2);
                }
                Err(problem) => {
                    assert!(!readable && killed, "{steps} {problem}");
                    let known = ["cut off", "cannot be used", "is gone"];
                    assert!(
                        known.iter().any(|known| problem.contains(known)),
                        "{problem}"
                    );
                }
            }
            if !killed {
                break;
            }
            steps += 1;

            prepare(&folder.0).finish(2).unwrap();
            let (_open, mut store) = open(&folder.0, false).unwrap();
            assert!(!has_access(&mut store, "thief"), "{steps}");
            assert_eq!(
                has_access(&mut store, "one"),
                readable && steps < 3,
                "{steps}"
            );
            let file = "SELECT data FROM files ORDER BY device";
            let file: Vec<u8> = store
                .connection
                .query_row(file, [], |row| row.get(0))
                .unwrap();
            assert_eq!(file, b"one", "{steps}");
            // The one from before is kept with all its changes.
            let is_whole = [1, 2].iter().any(|number| {
                let old = with_end(&folder.database(), &format!(".before-{number}"));
                if !has_all {
                    let ends = ["-wal", ""];
                    let there = if how == How::Missing { 1 } else { 2 };
                    return ends[..there].iter().all(|end| {
                        let before = std::fs::read(with_end(&crashed.database(), end)).unwrap();
                        std::fs::read(with_end(&old, end)).is_ok_and(|kept| kept == before)
                    });
                }
                let old = Connection::open(old).unwrap();
                let tables = "SELECT count(*) FROM devices WHERE state = 2";
                let ended: Result<i64, _> = old.query_row(tables, [], |row| row.get(0));
                ended == Ok(1)
            });
            assert!(is_whole, "{steps}");
        }
        assert_eq!(steps, all);
    }
}
