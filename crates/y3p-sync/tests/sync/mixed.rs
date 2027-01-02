//! Devices of the extension and of the apps on the same storage. Those of the extension are in
//! `locals/app/services/mixed.test.ts`, which this starts with Vitest. It needs the built packages:
//! `pnpm run build:core` and `pnpm -F @y3p/core build`.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use std::{env, thread};

use serde_json::{Value, json};
use y3p_client::{Problem, Stopped};
use y3p_core::EntryId;
use y3p_sync::{JoinFrom, Move, NewPlace, Synced};

use crate::tools::{Clock, Device, Lab, Server, TYPED, Wire, done, hash_slowly, is_whole};

struct Extension {
    child: Child,
    to: TcpStream,
    from: BufReader<TcpStream>,
}

impl Drop for Extension {
    fn drop(&mut self) {
        let _ = self.to.shutdown(std::net::Shutdown::Both);
        let status = self.child.wait();
        if !thread::panicking() {
            assert!(status.unwrap().success(), "Vitest failed");
        }
    }
}

impl Extension {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let app = concat!(env!("CARGO_MANIFEST_DIR"), "/../../locals/app");
        let mut child = Command::new("node")
            .args([
                "node_modules/vitest/vitest.mjs",
                "run",
                "--project",
                "services",
                "mixed",
            ])
            .current_dir(app)
            .env("Y3P_MIXED", port.to_string())
            .stdout(Stdio::null())
            .spawn()
            .expect("this test needs Node");
        listener.set_nonblocking(true).unwrap();
        let to = loop {
            if let Ok((stream, _)) = listener.accept() {
                break stream;
            }
            let ended = child.try_wait().unwrap();
            assert!(ended.is_none(), "Vitest did not start: {ended:?}");
            thread::sleep(Duration::from_millis(20));
        };
        to.set_nonblocking(false).unwrap();
        let from = BufReader::new(to.try_clone().unwrap());
        Self { child, to, from }
    }

    fn ask(&mut self, question: &Value) -> Value {
        writeln!(self.to, "{question}").unwrap();
        let mut line = String::new();
        self.from.read_line(&mut line).unwrap();
        let mut answer: Value = serde_json::from_str(&line).unwrap();
        let error = &answer["error"];
        assert!(error.is_null(), "{}: {error}", question[0]);
        answer["given"].take()
    }

    fn text(&mut self, question: &Value) -> String {
        self.ask(question).as_str().unwrap().to_owned()
    }

    fn code(&mut self, question: &Value) -> (String, String) {
        let made = self.ask(question);
        let text = |name: &str| made[name].as_str().unwrap().to_owned();
        (text("code"), text("password"))
    }
}

fn entry(device: &Device, name: &str) -> EntryId {
    let list = device.change(|vault, _| Ok(vault.list()));
    list.iter().find(|entry| *entry.name == name).unwrap().id
}

#[test]
fn the_extension_and_an_app_understand_each_other() {
    hash_slowly();
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let server = Server::start(&clock);
    let mut others = Extension::start();
    let first = others.ask(&json!(["create", 0, server.address, *server.invite()]));
    others.ask(&json!(["add", first, "from the extension"]));
    assert_eq!(others.text(&json!(["sync", first])), "synced");

    // The app joins the extension, and then an extension the app.
    let (code, password) = others.code(&json!(["pairing", first]));
    let from = JoinFrom::Pairing {
        code: &code,
        password: &password,
    };
    let app = Device::join(&wire, &clock, from, TYPED, "App").unwrap();
    app.add("from the app");
    app.synced();
    let code = app.pairing();
    let second = others.ask(&json!(["join", 0, *code.code, *code.password]));
    let all = ["from the app", "from the extension"];
    assert_eq!(others.ask(&json!(["names", second])), json!(all));

    // Edits of both, at the same time.
    assert_eq!(others.text(&json!(["sync", first])), "synced");
    others.ask(&json!(["edit", first, all[0], "of the extension"]));
    app.edit(entry(&app, all[1]), "of the app");
    assert_eq!(others.text(&json!(["sync", first])), "synced");
    app.synced();
    for other in [&first, &second] {
        assert_eq!(others.text(&json!(["sync", other])), "synced");
        assert_eq!(
            others.text(&json!(["password", other, all[1]])),
            "of the app"
        );
    }
    assert_eq!(app.password(entry(&app, all[0])), "of the extension");

    // The app moves the vault, and the extension follows.
    let next = Server::start(&clock);
    let moved = app.on(|sync| sync.move_to(next.place(), TYPED));
    assert!(
        matches!(moved, Ok(Move::Moved(Synced::Synced { .. }))),
        "{moved:?}"
    );
    for other in [&first, &second] {
        others.ask(&json!(["add", other, format!("late {other}")]));
        assert_eq!(others.text(&json!(["sync", other])), "moved");
        let id = others.text(&json!(["id", other]));
        let id = y3p_core::DeviceId(u64::from_str_radix(&id, 16).unwrap().to_be_bytes());
        let code = done(app.on(|sync| sync.update_code(Some(id), TYPED)).unwrap());
        let question = json!(["follow", other, *code.code, *code.password]);
        assert_eq!(others.text(&question), "synced");
    }
    app.synced();
    let all = ["from the app", "from the extension", "late 0", "late 1"];
    assert_eq!(app.names(), all);

    // And the other way.
    let last = Server::start(&clock);
    // Only one old place is read.
    let left = app.on(|sync| sync.leave_old(true, false));
    assert!(
        matches!(left, Ok(y3p_sync::Left::Left(Some(0)))),
        "{left:?}"
    );
    let question = json!(["move", first, last.address, *last.invite()]);
    assert_eq!(others.text(&question), "synced");
    let Ok(Synced::Stopped { why, .. }) = app.sync() else {
        panic!();
    };
    assert_eq!(why, Stopped::Moved);
    let id = y3p_sync::device_name(app.device());
    let (code, password) = others.code(&json!(["updateCode", first, id]));
    let update = app.on(|sync| sync.read_update(&code, &password)).unwrap();
    app.add("later");
    app.on(|sync| sync.follow(&update)).unwrap();
    assert_eq!(others.text(&json!(["sync", first])), "synced");
    let names = others.ask(&json!(["names", first]));
    assert_eq!(names, json!(app.names()));
    assert_eq!(app.names().len(), 5);

    // Each removes the other kind.
    let gone = others.text(&json!(["id", second]));
    let gone = y3p_core::DeviceId(u64::from_str_radix(&gone, 16).unwrap().to_be_bytes());
    done(
        app.on(|sync| sync.remove_devices(&[gone].into(), None))
            .unwrap(),
    );
    assert_eq!(others.text(&json!(["sync", first])), "synced");
    assert_eq!(others.text(&json!(["remove", first, id])), "removed");
    assert_eq!(app.sync().unwrap_err().problem(), Some(Problem::Refused));
}

#[test]
fn the_extension_and_an_app_share_an_s3_folder() {
    hash_slowly();
    let lab = Lab::start();
    lab.set(&json!({ "page": 1 }));
    let (wire, clock) = (Arc::new(Wire::new()), Clock::default());
    let (app, _) = Device::first(&wire, &clock);
    app.add("first");
    let place = NewPlace::S3(lab.settings("shared/home"));
    let connected = app.on(|sync| sync.connect(place, TYPED));
    assert!(is_whole(&connected), "{connected:?}");

    let mut extension = Extension::start();
    let code = app.pairing();
    let other = extension.ask(&json!(["join", 0, *code.code, *code.password]));
    assert_eq!(extension.ask(&json!(["names", other])), json!(["first"]));
    extension.ask(&json!(["add", other, "third"]));
    app.add("second");
    app.synced();
    assert_eq!(extension.text(&json!(["sync", other])), "synced");
    app.synced();
    let names = ["first", "second", "third"];
    assert_eq!(app.names(), names);
    assert_eq!(extension.ask(&json!(["names", other])), json!(names));

    // A code made by the extension has to name the same folder and files, too.
    let (code, password) = extension.code(&json!(["pairing", other]));
    let from = JoinFrom::Pairing {
        code: &code,
        password: &password,
    };
    let joined = Device::join(&wire, &clock, from, TYPED, "Another app").unwrap();
    assert_eq!(joined.names(), names);
}
