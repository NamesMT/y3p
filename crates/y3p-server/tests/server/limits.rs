//! Every limit at its edge.

use std::time::{Duration, Instant};

use rusqlite::params;
use serde_json::json;
use tokio::io::AsyncWriteExt;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use y3p_server::Limits;

use crate::tools::{
    Answer, Folder, MINUTE, START, Server, connect, device, file, hash, ids, secret, vault,
};

async fn home(limits: Limits) -> Server {
    let server = Server::with(limits).await;
    server.person("home", "one").await;
    server.put("home", "one", "file").await.ok();
    server
}

#[test]
fn the_limits_are_those_of_the_spec() {
    let limits = Limits::default();
    assert_eq!(limits.devices, 16);
    assert_eq!(limits.codes, 4);
    assert_eq!(limits.used_up, 1000);
    assert_eq!(limits.vaults, 8);
    assert_eq!(limits.space, 268_435_456);
    assert_eq!(limits.requests, 120);
    assert_eq!(limits.joins, 10);
    assert_eq!((limits.waiting, limits.waiting_each), (2, 64));
    assert_eq!(limits.waiting_in_all, 256);
    assert_eq!((limits.files, limits.files_each), (4, 8));
    assert_eq!(limits.files_in_all, 32);
    assert_eq!((limits.connections, limits.connections_each), (512, 64));
    assert_eq!((limits.strangers, limits.headers.as_secs()), (60, 10));
    assert_eq!((limits.asking, limits.asking_in_all), (8, 64));
    let seconds = [limits.wait, limits.idle, limits.request].map(|time| time.as_secs());
    assert_eq!(seconds, [25, 30, 120]);
}

#[tokio::test]
async fn sixteen_devices() {
    let server = home(Limits::default()).await;
    for number in 2..=16 {
        server.add("home", "one", &number.to_string()).await;
        server.advance(MINUTE);
    }
    server.code("home", "one", "17", None).await.ok();
    server.join(&secret("17"), None, "17").await.is("full");
    let body = json!({ "device": device("copy"), "token": secret("copy") });
    let path = format!("/v1/vaults/{}/devices", vault("home"));
    let add = server.ask("POST", &path).token("one").json(&body);
    add.send().await.is("full");

    // A code of the owner of the server
    server
        .database()
        .execute(
            "INSERT INTO codes (hash, vault, ends, state)
             SELECT hash, vault, ends, 0 FROM (SELECT ?1 AS hash, id AS vault, ?2 AS ends FROM vaults)",
            params![sha(&secret("owner")), server.now() + MINUTE],
        )
        .unwrap();
    server.join(&secret("owner"), None, "owner").await.ok();
    assert_eq!(server.devices("home", "one").await.len(), 17);

    // The refused code still works when there is room.
    for name in ["2", "3"] {
        server
            .end("home", "one", &format!("/{}", device(name)))
            .await
            .ok();
    }
    server.join(&secret("17"), None, "17").await.ok();
    add.send().await.is("full");
}

fn sha(secret: &str) -> Vec<u8> {
    use base64ct::{Base64UrlUnpadded, Encoding};
    use sha2::{Digest, Sha256};
    Sha256::digest(Base64UrlUnpadded::decode_vec(secret).unwrap()).to_vec()
}

#[tokio::test]
async fn four_unused_codes() {
    let server = home(Limits::default()).await;
    server.add("home", "one", "two").await;
    server.code("home", "one", "a", None).await.ok();
    for only in ["b", "c"] {
        server.code("home", "one", only, Some(only)).await.ok();
    }
    server.code("home", "two", "d", None).await.ok();
    server.code("home", "two", "e", Some("e")).await.is("full");
    // One for the same purpose takes the place of the one before.
    server.code("home", "two", "f", None).await.ok();
    server.join(&secret("d"), None, "d").await.is("code");
    // A used one does not count any more, and neither does one after its time.
    server.join(&secret("f"), None, "f").await.ok();
    server.code("home", "two", "e", Some("e")).await.ok();
    server.code("home", "two", "g", None).await.is("full");
    server.advance(10 * MINUTE);
    server.code("home", "two", "g", None).await.ok();
}

#[tokio::test]
async fn used_up_ids() {
    let limits = Limits {
        used_up: 2,
        ..Limits::default()
    };
    let server = home(limits).await;
    for name in ["2", "3", "4", "5"] {
        server.add("home", "one", name).await;
    }
    server.code("home", "one", "new", None).await.ok();
    server
        .end("home", "one", &format!("/{}", device("2")))
        .await
        .ok();
    server
        .end("home", "3", &format!("/{}", device("3")))
        .await
        .ok();
    server.join(&secret("new"), None, "6").await.is("full");
    // Access can always end.
    server
        .end("home", "one", &format!("/{}", device("4")))
        .await
        .ok();
    assert_eq!(server.devices("home", "one").await, ids(&["one", "5"]));
}

#[tokio::test]
async fn eight_vaults() {
    let server = home(Limits::default()).await;
    for number in 2..=8 {
        server.make("one", &number.to_string()).await.ok();
    }
    server.make("one", "9").await.is("full");
    // Also if another of the vaults asks
    server.make("8", "9").await.is("full");
    // Another person has a count of their own.
    server.person("9", "9").await;
}

#[tokio::test]
async fn the_space_of_a_person() {
    let size = |text: &str| file("", "", text).len();
    let limits = Limits {
        space: i64::try_from(size("file") + size("12345")).unwrap(),
        ..Limits::default()
    };
    let server = home(limits).await;
    server.make("one", "next").await.ok();
    server.put("next", "next", "123456").await.is("full");
    server.put("next", "next", "12345").await.ok();

    let change = |from: &str, to: &str| {
        let tag = format!("\"{}\"", hash(&file("home", "one", from)));
        let ask = server.file("PUT", "home", "one").header("If-Match", &tag);
        ask.bytes(file("home", "one", to))
    };
    change("file", "other").send().await.is("full");
    change("file", "same").send().await.ok();
    change("same", "").send().await.ok();
    change("", "back").send().await.ok();
}

/// A stolen device makes vaults of its own, which nobody else knows, and fills them.
#[tokio::test]
async fn vaults_of_removed_devices_count_apart() {
    for all in [false, true] {
        let limits = Limits {
            vaults: 4,
            space: i64::try_from(2 * file("", "", "file").len()).unwrap(),
            files_each: 1,
            ..Limits::default()
        };
        let server = home(limits).await;
        server.make("one", "own").await.ok();
        server.add("home", "one", "thief").await;
        server.add("home", "thief", "helper").await;
        server.make("helper", "hidden").await.ok();
        server.make("hidden", "deeper").await.ok();
        server.put("deeper", "deeper", "file").await.ok();
        // The one between them is gone, and does not hide the other.
        let body = json!({ "confirm": vault("hidden") });
        server
            .ask("DELETE", &format!("/v1/vaults/{}", vault("hidden")))
            .token("hidden")
            .json(&body)
            .send()
            .await
            .ok();
        server.make("deeper", "last").await.ok();
        server.make("one", "mine").await.is("full");
        server.put("own", "own", "file").await.is("full");

        if all {
            server.end("home", "one", "").await.ok();
        } else {
            for name in ["thief", "helper"] {
                let path = format!("/{}", device(name));
                server.end("home", "one", &path).await.ok();
            }
        }
        server.make("one", "mine").await.ok();
        server.put("own", "own", "file").await.ok();
        server.make("one", "fourth").await.ok();
        server.make("one", "fifth").await.is("full");

        // They have the same limits again, and so has all that they make.
        server.make("last", "third").await.ok();
        server.put("third", "third", "file").await.ok();
        server.put("last", "last", "file").await.is("full");
        server.make("third", "more").await.ok();
        server.make("more", "too many").await.is("full");
        let slow = server
            .file("PUT", "third", "third")
            .header("If-None-Match", "*")
            .bytes(file("third", "third", "file"))
            .begin(1)
            .await;
        sleep(Duration::from_millis(200)).await;
        server
            .file("GET", "deeper", "deeper")
            .send()
            .await
            .is("busy");
        let own = server.file("GET", "own", "own").send().await;
        assert_eq!(own.status, 200);
        drop(slow);
    }
}

#[tokio::test]
async fn vaults_made_from_a_deleted_one_count_apart() {
    let limits = Limits {
        vaults: 3,
        ..Limits::default()
    };
    let server = home(limits).await;
    server.make("one", "own").await.ok();
    server.add("home", "one", "thief").await;
    server.make("thief", "hidden").await.ok();
    server.make("own", "more").await.is("full");
    server
        .ask("DELETE", &format!("/v1/vaults/{}", vault("home")))
        .token("one")
        .json(&json!({ "confirm": vault("home") }))
        .send()
        .await
        .ok();
    // What the asking device made itself still counts with the others.
    server.make("own", "more").await.ok();
    server.make("own", "third").await.ok();
    server.make("own", "fourth").await.is("full");
}

#[tokio::test]
async fn a_smaller_file_fits_after_the_limit_went_down() {
    let server = home(Limits::default()).await;
    let folder = Folder::new();
    let to = folder.database();
    server
        .database()
        .execute("VACUUM INTO ?1", [to.to_str().unwrap()])
        .unwrap();
    let limits = Limits {
        space: 1,
        ..Limits::default()
    };
    let server = Server::on(folder, START, limits, &[]).await;
    let tag = format!("\"{}\"", hash(&file("home", "one", "file")));
    let ask = server.file("PUT", "home", "one").header("If-Match", &tag);
    ask.clone()
        .bytes(file("home", "one", "files"))
        .send()
        .await
        .is("full");
    ask.bytes(file("home", "one", "fil")).send().await.ok();
}

#[tokio::test]
async fn requests_with_a_wrong_token() {
    let server = home(Limits::default()).await;
    server.add("home", "one", "two").await;
    server.list("home", "one").await.ok();
    for _ in 0..60 {
        server.list("home", "nobody").await.is("unauthorized");
    }
    let refused = server.list("home", "nobody").await;
    refused.is("busy");
    assert_eq!(refused.header("retry-after"), Some("60"));
    // Whoever was here lately is not stopped by others at the same address.
    server.list("home", "one").await.ok();
    server.list("home", "two").await.is("busy");
    server.advance(MINUTE);
    server.list("home", "two").await.ok();
}

#[tokio::test]
async fn an_unknown_code_needs_no_write_lock() {
    let server = Server::start().await;
    let database = server.database();
    database.execute_batch("BEGIN IMMEDIATE").unwrap();
    let code = secret("unknown");
    timeout(Duration::from_secs(2), server.join(&code, None, "new"))
        .await
        .unwrap()
        .is("code");
}

/// Before it is known which of them are wrong.
#[tokio::test]
async fn unknown_tokens_and_joins_at_the_same_time() {
    let server = home(Limits::default()).await;
    server.list("home", "one").await.ok();
    let database = server.database();
    database.execute_batch("BEGIN IMMEDIATE").unwrap();
    // This one holds the store until the other process is done.
    let slow = server.code("home", "one", "code", None);
    let many = async {
        sleep(Duration::from_millis(300)).await;
        let path = format!("/v1/vaults/{}", vault("home"));
        let mut asked = JoinSet::new();
        for i in 0..20 {
            let ask = if i % 2 == 0 {
                server.ask("POST", "/v1/join").json(&json!({
                    "code": secret("unknown"), "device": device("new"), "token": secret("new")
                }))
            } else {
                server.ask("GET", &path).token("nobody")
            };
            asked.spawn(async move { ask.send().await });
        }
        // The others wait for the store.
        for _ in 0..12 {
            asked.join_next().await.unwrap().unwrap().is("busy");
        }
        let more = timeout(Duration::from_millis(200), asked.join_next()).await;
        assert!(more.is_err());
        database.execute_batch("ROLLBACK").unwrap();
        while let Some(answer) = asked.join_next().await {
            assert!(matches!(
                answer.unwrap().word().as_str(),
                "unauthorized" | "code"
            ));
        }
    };
    tokio::join!(slow, many).0.ok();
}

#[tokio::test]
async fn files_on_their_way() {
    let limits = Limits {
        files: 2,
        ..Limits::default()
    };
    let server = home(limits).await;
    server.add("home", "one", "two").await;
    let ask = server
        .file("PUT", "home", "one")
        .header("If-None-Match", "*")
        .bytes(file("home", "one", "file"));
    let slow = [ask.begin(1).await, ask.begin(1).await];
    sleep(Duration::from_millis(200)).await;
    ask.send().await.is("busy");
    server.file("GET", "home", "one").send().await.is("busy");
    // Everything else still works, and so do the others.
    server.list("home", "one").await.ok();
    server.put("home", "two", "file").await.ok();
    drop(slow);
    sleep(Duration::from_millis(200)).await;
    assert_eq!(server.file("GET", "home", "one").send().await.status, 200);
}

#[tokio::test]
async fn files_of_a_person_on_their_way() {
    let limits = Limits {
        files_each: 2,
        ..Limits::default()
    };
    let server = home(limits).await;
    server.make("one", "next").await.ok();
    server.person("other", "other").await;
    let ask = server
        .file("PUT", "home", "one")
        .header("If-None-Match", "*")
        .bytes(file("home", "one", "file"));
    let slow = [ask.begin(1).await, ask.begin(1).await];
    sleep(Duration::from_millis(200)).await;
    server.put("next", "next", "file").await.is("busy");
    server.put("other", "other", "file").await.ok();
    drop(slow);
    sleep(Duration::from_millis(200)).await;
    server.put("next", "next", "file").await.ok();
}

#[tokio::test]
async fn connections_of_an_address() {
    let limits = Limits {
        connections_each: 3,
        ..Limits::default()
    };
    let server = home(limits.clone()).await;
    let mut silent = Vec::new();
    for _ in 0..3 {
        silent.push(connect(server.address).await);
    }
    sleep(Duration::from_millis(200)).await;
    let mut more = connect(server.address).await;
    let _ = more
        .write_all(server.ask("GET", "/v1/info").head().as_bytes())
        .await;
    assert!(Answer::read(more).await.is_none());
    drop(silent);
    sleep(Duration::from_millis(200)).await;
    server.ask("GET", "/v1/info").send().await.ok();

    // All come through a proxy from the same one.
    let server = Server::on(Folder::new(), START, limits, &["127.0.0.1"]).await;
    let mut silent = Vec::new();
    for _ in 0..5 {
        silent.push(connect(server.address).await);
    }
    server.ask("GET", "/v1/info").send().await.ok();
}

#[tokio::test]
async fn requests_of_a_token() {
    let server = home(Limits::default()).await;
    server.add("home", "one", "two").await;
    server.advance(MINUTE);
    for _ in 0..120 {
        server.list("home", "one").await.ok();
    }
    server.advance(MINUTE - 1500);
    let refused = server.list("home", "one").await;
    refused.is("busy");
    assert_eq!(refused.header("retry-after"), Some("2"));
    // This comes before everything else that is wrong.
    server.list("foreign", "one").await.is("busy");
    server.list("home", "two").await.ok();
    server.advance(1500);
    server.list("home", "one").await.ok();
}

#[tokio::test]
async fn tries_of_an_address() {
    let folder = Folder::new();
    let server = Server::on(folder, START, Limits::default(), &["127.0.0.1"]).await;
    let attempt = |from: &str| {
        let body = json!({ "code": "no code" });
        let ask = server.ask("POST", "/v1/join").json(&body);
        ask.header("X-Forwarded-For", from)
    };
    for number in 0..10 {
        attempt(&format!("2001:db8::{number}"))
            .send()
            .await
            .is("invalid");
    }
    let refused = attempt("2001:db8:0:0:ffff::1").send().await;
    refused.is("busy");
    assert_eq!(refused.header("retry-after"), Some("60"));
    // What the client itself wrote does not help.
    attempt("1.1.1.1, 2001:db8::1").send().await.is("busy");
    attempt("2001:db8:0:1::1").send().await.is("invalid");
    server.advance(MINUTE);
    attempt("2001:db8::1").send().await.is("invalid");
}

#[tokio::test]
async fn addresses_from_anybody_do_not_count() {
    let server = Server::start().await;
    for number in 0..=10 {
        let ask = server.ask("POST", "/v1/join").json(&json!({}));
        let answer = ask
            .header("X-Forwarded-For", &format!("1.1.1.{number}"))
            .send()
            .await;
        answer.is(if number < 10 { "invalid" } else { "busy" });
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn waiting_requests() {
    let limits = Limits {
        waiting_in_all: 5,
        wait: Duration::from_secs(3),
        ..Limits::default()
    };
    let server = home(limits).await;
    for name in ["two", "three", "four"] {
        server.add("home", "one", name).await;
    }
    let cursor = server.list("home", "one").await.ok()["cursor"].clone();
    let cursor = cursor.as_str().unwrap().to_owned();
    let wait = |name: &str| {
        let ask = server.changes("home", name, &cursor);
        tokio::spawn(async move { ask.send().await.word() })
    };
    let start = Instant::now();
    let mut waiting = Vec::new();
    for name in ["one", "one", "two", "two", "three"] {
        waiting.push(wait(name));
        sleep(Duration::from_millis(60)).await;
    }
    assert!(waiting.iter().all(|request| !request.is_finished()));
    // One too many in all
    assert_eq!(wait("four").await.unwrap(), "busy");
    // One too many of a device ends its oldest, which gets the cursor that it has.
    waiting.push(wait("one"));
    assert_eq!(waiting.remove(0).await.unwrap(), "ok");
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(waiting.iter().all(|request| !request.is_finished()));
    // A client that goes makes room.
    waiting.remove(3).abort();
    sleep(Duration::from_millis(100)).await;
    let last = wait("four");
    sleep(Duration::from_millis(100)).await;
    assert!(!last.is_finished());
    // Without a change they end after their time.
    for request in waiting {
        assert_eq!(request.await.unwrap(), "ok");
    }
    assert!(start.elapsed() >= Duration::from_secs(3));
}

#[tokio::test(flavor = "multi_thread")]
async fn waiting_requests_of_a_person() {
    let limits = Limits {
        waiting_each: 2,
        wait: Duration::from_secs(2),
        ..Limits::default()
    };
    let server = home(limits).await;
    server.make("one", "next").await.ok();
    server.person("other", "other").await;
    let mut waiting = Vec::new();
    for (of, name) in [("home", "one"), ("home", "one"), ("other", "other")] {
        let cursor = server.list(of, name).await.ok()["cursor"].clone();
        let ask = server.changes(of, name, cursor.as_str().unwrap());
        waiting.push(tokio::spawn(async move { ask.send().await.word() }));
        sleep(Duration::from_millis(60)).await;
    }
    let cursor = server.list("next", "next").await.ok()["cursor"].clone();
    let refused = server.changes("next", "next", cursor.as_str().unwrap());
    refused.send().await.is("busy");
    assert!(waiting.iter().all(|request| !request.is_finished()));
    for request in waiting {
        assert_eq!(request.await.unwrap(), "ok");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn many_waiting_requests() {
    let limits = Limits {
        connections_each: 512,
        ..Limits::default()
    };
    let server = home(limits).await;
    // 256 requests of 128 devices, in 8 vaults of 16 devices each
    let names: Vec<(String, String)> = (0..128)
        .map(|number| (format!("vault {}", number / 16), format!("device {number}")))
        .collect();
    for (at, (of, name)) in names.iter().enumerate() {
        server.advance(MINUTE);
        match at % 16 {
            0 => server.person(of, name).await,
            _ => server.add(of, &names[at / 16 * 16].1, name).await,
        }
    }
    let mut waiting = Vec::new();
    for (at, (of, name)) in names.iter().enumerate() {
        if at % 16 == 0 {
            server.put(of, name, "file").await.ok();
        }
        let cursor = server.list(of, name).await.ok()["cursor"].clone();
        for _ in 0..2 {
            let ask = server.changes(of, name, cursor.as_str().unwrap());
            waiting.push(tokio::spawn(async move { ask.send().await.word() }));
        }
    }
    sleep(Duration::from_millis(500)).await;
    assert!(waiting.iter().all(|request| !request.is_finished()));
    let cursor = server.list("home", "one").await.ok()["cursor"].clone();
    let one_more = server.changes("home", "one", cursor.as_str().unwrap());
    let refused = one_more.send().await;
    refused.is("busy");
    assert!(refused.header("retry-after").is_some());
    // Others are still served, and a change wakes exactly its vault.
    let tag = format!("\"{}\"", hash(&file("vault 0", "device 0", "file")));
    let ask = server
        .file("PUT", "vault 0", "device 0")
        .header("If-Match", &tag);
    ask.bytes(file("vault 0", "device 0", "next"))
        .send()
        .await
        .ok();
    for request in waiting.drain(..32) {
        assert_eq!(request.await.unwrap(), "ok");
    }
    assert!(waiting.iter().all(|request| !request.is_finished()));
}

#[tokio::test]
async fn bodies_at_their_limit() {
    let server = home(Limits::default()).await;
    let body = json!({ "code": secret("code") }).to_string();
    let path = format!("/v1/vaults/{}/device-codes", vault("home"));
    for (length, word) in [(4096, "ok"), (4097, "tooLarge")] {
        let mut ask = server.ask("POST", &path).token("one").json(&json!({}));
        ask.body = format!("{body:<length$}").into_bytes();
        ask.send().await.is(word);
        // The same without a length: the limit counts while the body comes in.
        let ask = ask.header("Transfer-Encoding", "chunked");
        let chunks = format!("{length:x}\r\n{body:<length$}\r\n0\r\n\r\n");
        crate::slow::raw(&ask, chunks.as_bytes()).await.is(word);
    }
}
