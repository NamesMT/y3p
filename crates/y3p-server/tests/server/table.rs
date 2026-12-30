//! Every request × who asks × what is there, with the word of the answer.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use tokio::task::JoinSet;
use y3p_server::{Limits, all_requests};

use crate::tools::{Ask, Folder, MINUTE, START, Server, device, file, hash, secret, vault};

/// In the order of the columns. The person of `that` has the vaults `home` and `second`,
/// another person has `foreign`.
const WHO: [&str; 7] = [
    "nobody", "wrong", "stranger", "second", "removed", "other", "that",
];

const OK: &str = "ok";
const TOKEN: &str = "unauthorized";
const NONE: &str = "notFound";
const BAD: &str = "invalid";
const LARGE: &str = "tooLarge";
const TAKEN: &str = "taken";
const NOT_YOURS: &str = "notYours";
const CONDITION: &str = "condition";
const CHANGED: &str = "changed";
const CODE: &str = "code";

/// Requests without a token.
const fn anybody(word: &'static str) -> [&'static str; 7] {
    [word; 7]
}

/// Requests of any device in any vault.
const fn any_device(word: &'static str) -> [&'static str; 7] {
    [TOKEN, TOKEN, word, word, TOKEN, word, word]
}

/// Requests of a device in the vault of the path.
const fn inside(other: &'static str, that: &'static str) -> [&'static str; 7] {
    [TOKEN, TOKEN, NONE, NONE, TOKEN, other, that]
}

struct Line {
    method: &'static str,
    path: &'static str,
    state: &'static str,
    vault: String,
    device: String,
    query: &'static str,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
    expected: [&'static str; 7],
}

fn line(
    method: &'static str,
    path: &'static str,
    state: &'static str,
    expected: [&'static str; 7],
) -> Line {
    Line {
        method,
        path,
        state,
        vault: vault("home"),
        device: device("that"),
        query: "",
        headers: Vec::new(),
        body: Vec::new(),
        expected,
    }
}

impl Line {
    fn on(mut self, name: &str) -> Self {
        self.device = device(name);
        self
    }

    fn in_vault(mut self, text: &str) -> Self {
        text.clone_into(&mut self.vault);
        self
    }

    fn on_text(mut self, text: &str) -> Self {
        text.clone_into(&mut self.device);
        self
    }

    fn query(mut self, query: &'static str) -> Self {
        self.query = query;
        self
    }

    fn header(mut self, name: &'static str, value: &str) -> Self {
        self.headers.push((name, value.to_owned()));
        self
    }

    fn json(mut self, value: &Value) -> Self {
        self.body = value.to_string().into_bytes();
        self.header("Content-Type", "application/json")
    }

    fn file(mut self, bytes: Vec<u8>) -> Self {
        self.body = bytes;
        self.header("Content-Type", "application/octet-stream")
    }

    fn ask(&self, server: &Server, who: &str) -> Ask {
        let path = self
            .path
            .replace("{vault}", &self.vault)
            .replace("{device}", &self.device);
        let mut ask = server.ask(self.method, &(path + self.query));
        for (name, value) in &self.headers {
            ask = ask.header(name, value);
        }
        ask.body.clone_from(&self.body);
        if who == "nobody" { ask } else { ask.token(who) }
    }
}

/// What is there before each request.
struct World {
    server: Server,
    invite: String,
    used_invite: String,
}

async fn world() -> World {
    let server = Server::start().await;
    let used_invite = server.invite();
    server.join(&used_invite, Some("home"), "that").await.ok();
    server.person("foreign", "stranger").await;
    server
        .ask("POST", "/v1/vaults")
        .token("that")
        .json(&json!({
            "vault": vault("second"),
            "device": device("second"),
            "token": secret("second"),
        }))
        .send()
        .await
        .ok();
    for name in ["other", "empty", "removed", "removed-empty", "left"] {
        server.add("home", "that", name).await;
    }
    for name in ["that", "other", "removed", "left"] {
        server.put("home", name, "first").await.ok();
    }
    for name in ["removed", "removed-empty"] {
        let path = format!("/{}", device(name));
        server.end("home", "that", &path).await.ok();
    }
    let path = format!("/{}", device("left"));
    server.end("home", "left", &path).await.ok();

    server.code("home", "that", "late", None).await.ok();
    server.advance(10 * MINUTE);
    server.code("home", "other", "replaced", None).await.ok();
    server.code("home", "other", "open", None).await.ok();
    let only = Some("chosen");
    server.code("home", "that", "for-chosen", only).await.ok();
    let invite = server.invite();
    World {
        server,
        invite,
        used_invite,
    }
}

fn joining(code: &str, of: Option<&str>, name: &str) -> Value {
    let mut body = json!({ "code": code, "device": device(name), "token": secret("fresh") });
    if let Some(of) = of {
        body["vault"] = vault(of).into();
    }
    body
}

fn without_token(world: &World) -> Vec<Line> {
    let info = |state, expected| line("GET", "/v1/info", state, expected);
    let join = |state, word| line("POST", "/v1/join", state, anybody(word));
    let open = secret("open");
    let of_that =
        json!({ "code": secret("other"), "device": device("other"), "token": secret("other") });
    let mut changed = of_that.clone();
    changed["token"] = secret("fresh").into();
    vec![
        info("", anybody(OK)),
        info("a query", anybody(BAD)).query("?a=1"),
        info("a body", anybody(BAD)).json(&json!({})),
        join("an open code", OK).json(&joining(&open, None, "new")),
        join("back after leaving, with a code for anybody", TAKEN)
            .json(&joining(&open, None, "left")),
        join("a code for this device", OK).json(&joining(&secret("for-chosen"), None, "chosen")),
        join("an invite", OK).json(&joining(&world.invite, Some("new"), "new")),
        join("the same again", OK).json(&of_that),
        join("no JSON", BAD).header("Content-Type", "application/json"),
        join("too long", LARGE).json(&json!({ "code": "a".repeat(4096) })),
        join("another type", BAD).file(joining(&open, None, "new").to_string().into_bytes()),
        join("a query", BAD)
            .json(&joining(&open, None, "new"))
            .query("?a=1"),
        join("a device code with a vault", BAD).json(&joining(&open, Some("home"), "new")),
        join("an invite without a vault", BAD).json(&joining(&world.invite, None, "new")),
        join("an unknown code", CODE).json(&joining(&secret("unknown"), None, "new")),
        join("a code after its time", CODE).json(&joining(&secret("late"), None, "new")),
        join("a replaced code", CODE).json(&joining(&secret("replaced"), None, "new")),
        join("a used code", CODE).json(&joining(&secret("other"), None, "new")),
        join("a used code with another token", CODE).json(&changed),
        join("a used invite", CODE).json(&joining(&world.used_invite, Some("new"), "new")),
        join("the code of a removed device", CODE).json(&json!({
            "code": secret("removed"), "device": device("removed"), "token": secret("removed")
        })),
        join("a code for another device", CODE).json(&joining(&secret("for-chosen"), None, "new")),
        join("the id of a device", TAKEN).json(&joining(&open, None, "other")),
        join("the id of a removed device", TAKEN).json(&joining(&open, None, "removed")),
        join("the id of a vault", TAKEN).json(&joining(&world.invite, Some("foreign"), "new")),
        join("the token of a removed device", TAKEN).json(&json!({
            "code": open, "device": device("new"), "token": secret("removed")
        })),
        join("the token of another device", TAKEN).json(&json!({
            "code": world.invite, "vault": vault("new"), "device": device("new"),
            "token": secret("stranger")
        })),
    ]
}

fn vaults_and_codes() -> Vec<Line> {
    let add = |state, word| line("POST", "/v1/vaults", state, any_device(word));
    let new = |of: &str, name: &str, token: &str| json!({ "vault": vault(of), "device": device(name), "token": secret(token) });
    let again = ["second"; 3];
    let list = |state, expected| line("GET", "/v1/vaults/{vault}", state, expected);
    let delete = |state, expected| line("DELETE", "/v1/vaults/{vault}", state, expected);
    let changes = |state, expected| line("GET", "/v1/vaults/{vault}/changes", state, expected);
    let code = |state, expected| line("POST", "/v1/vaults/{vault}/device-codes", state, expected);
    vec![
        add("new", OK).json(&new("new", "new", "fresh")),
        // Only the person who made it gets the first answer.
        line(
            "POST",
            "/v1/vaults",
            "the same again",
            [TOKEN, TOKEN, TAKEN, OK, TOKEN, OK, OK],
        )
        .json(&new(again[0], again[1], again[2])),
        add("no body", BAD),
        add("an unknown key", BAD).json(&json!({
            "vault": vault("new"), "device": device("new"), "token": secret("fresh"), "a": 1
        })),
        add("too long", LARGE).json(&json!({ "vault": "a".repeat(4096) })),
        add("a used vault", TAKEN).json(&new("home", "new", "fresh")),
        add("a used token", TAKEN).json(&new("new", "new", "other")),
        add("an ended token", TAKEN).json(&new("new", "new", "left")),
        list("", inside(OK, OK)),
        list("no such vault", any_device(NONE)).in_vault(&vault("unknown")),
        list("upper case", any_device(BAD)).in_vault(&vault("home").to_uppercase()),
        list("a query", any_device(BAD)).query("?a=1"),
        list("a body", any_device(BAD)).json(&json!({})),
        delete("", inside(OK, OK)).json(&json!({ "confirm": vault("home") })),
        delete("another vault in the body", any_device(BAD))
            .json(&json!({ "confirm": vault("foreign") })),
        delete("no body", any_device(BAD)),
        changes("an unknown cursor", inside(OK, OK)).query("?after=unknown"),
        changes("an empty cursor", inside(OK, OK)).query("?after="),
        changes("no cursor", any_device(BAD)),
        changes("more", any_device(BAD)).query("?after=a&b=c"),
        changes("another key", any_device(BAD)).query("?before=a"),
        code("new", inside(OK, OK)).json(&json!({ "code": secret("new") })),
        code("new for a device", inside(OK, OK))
            .json(&json!({ "code": secret("new"), "device": device("new") })),
        code("for one that left", inside(OK, OK))
            .json(&json!({ "code": secret("new"), "device": device("left") })),
        code("the same again", inside(OK, TAKEN)).json(&json!({ "code": secret("open") })),
        code("the same after its time", inside(TAKEN, OK)).json(&json!({ "code": secret("late") })),
        code("the same after its use", inside(TAKEN, OK)).json(&json!({ "code": secret("other") })),
        code("one that was replaced", inside(TAKEN, TAKEN))
            .json(&json!({ "code": secret("replaced") })),
        code("the same for a device", inside(TAKEN, TAKEN))
            .json(&json!({ "code": secret("open"), "device": device("new") })),
        code("for a device that is here", inside(TAKEN, TAKEN))
            .json(&json!({ "code": secret("new"), "device": device("empty") })),
        code("for a removed device", inside(TAKEN, TAKEN))
            .json(&json!({ "code": secret("new"), "device": device("removed") })),
        code("null", any_device(BAD)).json(&json!({ "code": secret("new"), "device": null })),
        code("a short code", any_device(BAD)).json(&json!({ "code": "abc" })),
        code("too long", any_device(LARGE)).json(&json!({ "code": "a".repeat(4096) })),
    ]
}

fn devices() -> Vec<Line> {
    let add = |state, expected| line("POST", "/v1/vaults/{vault}/devices", state, expected);
    let others = |state, expected| line("DELETE", "/v1/vaults/{vault}/devices", state, expected);
    let end = |state, expected| {
        line(
            "DELETE",
            "/v1/vaults/{vault}/devices/{device}",
            state,
            expected,
        )
    };
    let new = |name: &str, token: &str| json!({ "device": device(name), "token": secret(token) });
    vec![
        add("new", inside(OK, OK)).json(&new("new", "fresh")),
        add("a used id", inside(TAKEN, TAKEN)).json(&new("empty", "fresh")),
        add("the id of a removed device", inside(TAKEN, TAKEN)).json(&new("removed", "fresh")),
        add("the id of one that left", inside(TAKEN, TAKEN)).json(&new("left", "fresh")),
        add("a used token", inside(TAKEN, TAKEN)).json(&new("new", "stranger")),
        // `that` added it, although with a code.
        add("one that is here already", inside(TAKEN, OK)).json(&new("empty", "empty")),
        add("no body", any_device(BAD)),
        add("too long", any_device(LARGE)).json(&json!({ "device": "a".repeat(4096) })),
        others("", inside(OK, OK)),
        others("a query", any_device(BAD)).query("?added=1"),
        end("itself or another", inside(OK, OK)),
        end("a removed one", inside(OK, OK)).on("removed"),
        end("one that left", inside(OK, OK)).on("left"),
        end("an unknown one", inside(NONE, NONE)).on("unknown"),
        end("one of another vault", inside(NONE, NONE)).on("second"),
        end("a query", any_device(BAD)).query("?added=1"),
        end("no id", any_device(BAD)).on_text("abc"),
    ]
}

fn files() -> Vec<Line> {
    const PATH: &str = "/v1/vaults/{vault}/files/{device}";
    let read = |state, expected| line("GET", PATH, state, expected);
    let write = |state, expected| line("PUT", PATH, state, expected);
    let delete = |state, expected| line("DELETE", PATH, state, expected);
    let first = |name: &str| format!("\"{}\"", hash(&file("home", name, "first")));
    let wrong = format!("\"{}\"", hash(b"wrong"));
    let second = || file("home", "that", "second");
    let mut far = file("home", "that", "");
    far.resize(4 * 1024 * 1024 + 1, 0);
    vec![
        read("", inside(OK, OK)),
        read("of a removed device", inside(OK, OK)).on("removed"),
        read("no file", inside(NONE, NONE)).on("empty"),
        read("no device", inside(NONE, NONE)).on("unknown"),
        read("no id", any_device(BAD)).on_text("abc"),
        write("the right one is there", inside(NOT_YOURS, OK))
            .file(second())
            .header("If-Match", &first("that")),
        write("another one is there", inside(NOT_YOURS, CHANGED))
            .file(second())
            .header("If-Match", &wrong),
        write("there should be none", inside(NOT_YOURS, CHANGED))
            .file(second())
            .header("If-None-Match", "*"),
        write("the same again", inside(NOT_YOURS, OK))
            .file(file("home", "that", "first"))
            .header("If-Match", &wrong),
        write("no condition", inside(NOT_YOURS, CONDITION)).file(second()),
        write("two conditions", inside(NOT_YOURS, CONDITION))
            .file(second())
            .header("If-Match", &first("that"))
            .header("If-None-Match", "*"),
        write("a condition of another form", any_device(BAD))
            .file(second())
            .header("If-Match", "*"),
        write("a weak condition", any_device(BAD))
            .file(second())
            .header("If-Match", &format!("W/{}", first("that"))),
        write("a file of another device", any_device(BAD))
            .file(file("home", "other", "second"))
            .header("If-Match", &first("that")),
        write("a file of another vault", any_device(BAD))
            .file(file("foreign", "that", "second"))
            .header("If-Match", &first("that")),
        write("no file", any_device(BAD)).header("If-Match", &first("that")),
        write("too large", any_device(LARGE))
            .file(far)
            .header("If-Match", &first("that")),
        write("as JSON", any_device(BAD))
            .json(&json!({}))
            .header("If-Match", &first("that")),
        write("for a removed device", inside(NOT_YOURS, NOT_YOURS))
            .on("removed")
            .file(file("home", "removed", "second"))
            .header("If-Match", &first("removed")),
        write("for an unknown device", inside(NONE, NONE))
            .on("unknown")
            .file(file("home", "unknown", "second"))
            .header("If-None-Match", "*"),
        delete("the right one is there", inside(NOT_YOURS, OK)).header("If-Match", &first("that")),
        delete("another one is there", inside(NOT_YOURS, CHANGED)).header("If-Match", &wrong),
        delete("no condition", inside(NOT_YOURS, CONDITION)),
        delete("the condition for none", inside(NOT_YOURS, CONDITION)).header("If-None-Match", "*"),
        delete("of a removed device", inside(OK, OK))
            .on("removed")
            .header("If-Match", &first("removed")),
        delete("another one of a removed device", inside(CHANGED, CHANGED))
            .on("removed")
            .header("If-Match", &wrong),
        delete("no file", inside(NONE, NONE))
            .on("empty")
            .header("If-Match", &wrong),
        delete("a body", any_device(BAD))
            .header("If-Match", &first("that"))
            .json(&json!({})),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn every_request_answers_everybody_as_the_table_says() {
    let world = world().await;
    let lines: Vec<Line> = [
        without_token(&world),
        vaults_and_codes(),
        devices(),
        files(),
    ]
    .into_iter()
    .flatten()
    .collect();

    let in_table: BTreeSet<_> = lines.iter().map(|line| (line.method, line.path)).collect();
    let all: BTreeSet<_> = all_requests().collect();
    assert_eq!(in_table, all, "every request needs lines in the table");

    // Each request gets a copy of the world of its own.
    let now = world.server.now();
    let copy = Folder::new();
    world
        .server
        .database()
        .execute("VACUUM INTO ?1", [copy.database().to_str().unwrap()])
        .unwrap();
    let mut running = JoinSet::new();
    let mut wrong = Vec::new();
    for line in lines {
        let from = copy.database();
        if running.len() >= 12 {
            wrong.extend(running.join_next().await.unwrap().unwrap());
        }
        running.spawn(async move {
            let mut wrong = Vec::new();
            for (who, expected) in WHO.iter().zip(line.expected) {
                let folder = Folder::new();
                std::fs::copy(&from, folder.database()).unwrap();
                let server = Server::on(folder, now, Limits::default(), &[]).await;
                let before = server.everything();
                let word = line.ask(&server, who).send().await;
                let word = if line.method == "GET" && word.status == 200 {
                    OK.to_owned()
                } else {
                    word.word()
                };
                let what = format!("{} {} ({}), {who}", line.method, line.path, line.state);
                if word != expected {
                    wrong.push(format!("{what}: {word}, not {expected}"));
                }
                if (word != OK || line.method == "GET") && server.everything() != before {
                    wrong.push(format!("{what}: changed something"));
                }
            }
            wrong
        });
    }
    while let Some(more) = running.join_next().await {
        wrong.extend(more.unwrap());
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(now > START);
}

#[tokio::test]
async fn other_methods_and_paths_do_not_exist() {
    let server = Server::start().await;
    let all: Vec<_> = all_requests().collect();
    let paths: BTreeSet<_> = all.iter().map(|(_, path)| *path).collect();
    for path in paths {
        for method in ["GET", "HEAD", "POST", "PUT", "DELETE", "PATCH", "OPTIONS"] {
            if all.contains(&(method, path)) {
                continue;
            }
            let answer = server.ask(method, path).send().await;
            assert_eq!(answer.status, 405, "{method} {path}");
            let allow = answer.header("allow").unwrap().split(", ");
            let expected = all.iter().filter(|(_, other)| *other == path);
            assert!(allow.eq(expected.map(|(method, _)| *method)), "{path}");
            assert!(answer.header("access-control-allow-origin").is_none());
        }
    }
    for path in [
        "/",
        "/v1",
        "/v1/",
        "/v1/info/",
        "/v2/info",
        "/v1/vaults/",
        "//v1/info",
        "/v1/Info",
    ] {
        server
            .ask("GET", path)
            .token("that")
            .send()
            .await
            .is("notFound");
    }
}

const WEB: &str = "https://web.y3p.app";

#[tokio::test]
async fn preflight_of_every_path_without_a_token() {
    let server = Server::start().await;
    let all: Vec<_> = all_requests().collect();
    for (method, path) in &all {
        let answer = server
            .ask("OPTIONS", path)
            .header("Origin", WEB)
            .header("Access-Control-Request-Method", method)
            .send()
            .await;
        assert_eq!(answer.status, 204, "{path}");
        assert!(answer.body.is_empty());
        assert_eq!(answer.header("vary"), Some("Origin"));
        assert_eq!(answer.header("access-control-allow-origin"), Some(WEB));
        assert_eq!(answer.header("access-control-allow-credentials"), None);
        assert_eq!(answer.header("access-control-max-age"), Some("7200"));
        let methods = all
            .iter()
            .filter(|(_, other)| other == path)
            .map(|(method, _)| *method);
        assert!(
            answer
                .header("access-control-allow-methods")
                .unwrap()
                .split(", ")
                .eq(methods)
        );
        let headers = match *path {
            "/v1/info" => None,
            "/v1/join" => Some("Content-Type"),
            "/v1/vaults/{vault}/changes" | "/v1/vaults/{vault}/devices/{device}" => {
                Some("Authorization")
            }
            "/v1/vaults/{vault}/files/{device}" => {
                Some("Authorization, Content-Type, If-Match, If-None-Match")
            }
            _ => Some("Authorization, Content-Type"),
        };
        assert_eq!(
            answer.header("access-control-allow-headers"),
            headers,
            "{path}"
        );
    }
    server
        .ask("OPTIONS", "/unknown")
        .header("Origin", WEB)
        .send()
        .await
        .is(NONE);
}

#[tokio::test]
async fn the_web_app_can_read_answers_and_errors() {
    let server = Server::with(Limits {
        requests: 1,
        ..Limits::default()
    })
    .await;
    server.person("home", "one").await;
    let get = server.ask("GET", &format!("/v1/vaults/{}", vault("home")));
    for (request, word) in [
        (get.clone(), TOKEN),
        (get.clone().token("one"), OK),
        (get.token("one"), "busy"),
        (server.ask("GET", "/unknown"), NONE),
    ] {
        let answer = request.header("Origin", WEB).send().await;
        answer.is(word);
        assert_eq!(answer.header("vary"), Some("Origin"));
        assert_eq!(answer.header("access-control-allow-origin"), Some(WEB));
        assert_eq!(
            answer.header("access-control-expose-headers"),
            Some("ETag, Retry-After, Date")
        );
        assert_eq!(answer.header("access-control-allow-credentials"), None);
    }
}

#[tokio::test]
async fn other_sites_cannot_use_an_invite_or_even_count_a_try() {
    let server = Server::with(Limits {
        joins: 1,
        ..Limits::default()
    })
    .await;
    let join = server
        .ask("POST", "/v1/join")
        .json(&joining(&server.invite(), Some("home"), "one"));
    for origin in [
        "http://web.y3p.app",
        "https://web.y3p.app.example",
        "https://web.y3p.app:444",
        "null",
        "chrome-extension://bad.example",
        "moz-extension://bad.example",
        "moz-extension://12345678-1234-1234-1234-123456789abc.example",
        "moz-extension://12345678-1234-1234-1234-123456789abz",
        "moz-extension://1234567811234-1234-1234-123456789abc",
    ] {
        for request in [server.ask("OPTIONS", "/v1/join"), join.clone()] {
            let answer = request.header("Origin", origin).send().await;
            answer.is("origin");
            assert_eq!(answer.header("access-control-allow-origin"), None);
            assert_eq!(answer.header("vary"), Some("Origin"));
        }
    }
    join.clone()
        .header("Origin", WEB)
        .header("Origin", WEB)
        .send()
        .await
        .is("origin");
    let answer = join
        .header(
            "Origin",
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop",
        )
        .send()
        .await;
    answer.ok();
    assert_eq!(answer.header("access-control-allow-origin"), None);
}

#[tokio::test]
async fn firefox_extension_joins_without_cors() {
    let server = Server::with(Limits::default()).await;
    let answer = server
        .ask("POST", "/v1/join")
        .json(&joining(&server.invite(), Some("home"), "one"))
        .header(
            "Origin",
            "moz-extension://12345678-1234-4234-8234-123456789abc",
        )
        .send()
        .await;
    answer.ok();
    assert_eq!(answer.header("access-control-allow-origin"), None);
}
