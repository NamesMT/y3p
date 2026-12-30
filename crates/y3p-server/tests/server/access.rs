//! Who has access, and how it ends.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::time::sleep;

use y3p_server::Limits;

use crate::tools::{Answer, DAY, HOUR, MINUTE, START, Server, device, file, ids, secret, vault};

async fn home(others: &[&str]) -> Server {
    let server = Server::start().await;
    server.person("home", "one").await;
    server.put("home", "one", "file").await.ok();
    for name in others {
        server.add("home", "one", name).await;
        server.put("home", name, "file").await.ok();
    }
    server
}

fn path(name: &str) -> String {
    format!("/{}", device(name))
}

fn cursor(list: &Value) -> String {
    list["cursor"].as_str().unwrap().to_owned()
}

/// Waits until this many requests wait for a change: each has asked for the cursor twice.
async fn settled() {
    sleep(Duration::from_millis(150)).await;
}

#[tokio::test]
async fn the_list_says_what_is_there() {
    let server = home(&["two"]).await;
    server.add("home", "two", "three").await;
    server.advance(2 * HOUR + MINUTE);
    server.file("GET", "home", "two").send().await;
    let list = server.list("home", "one").await.ok();
    assert_eq!(list["time"], server.now());
    assert_eq!(list["objects"], 0);
    assert_eq!(list.as_object().unwrap().len(), 5);

    let mut devices = vec![
        json!({ "device": device("one"), "addedBy": null, "added": START, "seen": START + 2 * HOUR }),
        json!({ "device": device("two"), "addedBy": device("one"), "added": START,
                "seen": START + 2 * HOUR }),
        json!({ "device": device("three"), "addedBy": device("two"), "added": START, "seen": START }),
    ];
    devices.sort_by_key(|device| device["device"].to_string());
    assert_eq!(list["devices"], Value::Array(devices));

    let mut files: Vec<Value> = ["one", "two"]
        .map(|name| {
            let file = file("home", name, "file");
            json!({ "device": device(name), "size": file.len(), "time": START,
                    "hash": crate::tools::hash(&file) })
        })
        .into();
    files.sort_by_key(|file| file["device"].to_string());
    assert_eq!(list["files"], Value::Array(files));
}

#[tokio::test]
async fn an_ended_device_has_nothing_left() {
    let server = home(&["two", "three"]).await;
    server.code("home", "two", "by-two", None).await.ok();
    let ended = server.end("home", "one", &path("two")).await.ok();
    assert_eq!(ended, json!({ "ended": ids(&["two"]) }));
    server.list("home", "two").await.is("unauthorized");
    server
        .join(&secret("by-two"), None, "four")
        .await
        .is("code");
    assert_eq!(server.devices("home", "one").await, ids(&["one", "three"]));
    // Its file stays.
    let list = server.list("home", "one").await.ok();
    assert_eq!(list["files"].as_array().unwrap().len(), 3);

    // Again, it has no access that could end.
    let ended = server.end("home", "one", &path("two")).await.ok();
    assert_eq!(ended, json!({ "ended": [] }));

    // Nobody gets its id, also not with a code for exactly this id.
    server
        .code("home", "one", "code", Some("two"))
        .await
        .is("taken");
    server.code("home", "one", "any", None).await.ok();
    server.join(&secret("any"), None, "two").await.is("taken");
    // The code still works after that.
    server.join(&secret("any"), None, "four").await.ok();
}

#[tokio::test]
async fn all_others_end_at_once() {
    let server = home(&["two", "three"]).await;
    let ended = server.end("home", "two", "").await.ok();
    assert_eq!(ended, json!({ "ended": ids(&["one", "three"]) }));
    server.list("home", "one").await.is("unauthorized");
    server.list("home", "two").await.ok();
}

#[tokio::test]
async fn only_a_device_that_left_comes_back() {
    let server = home(&["two"]).await;
    server.end("home", "two", &path("two")).await.ok();
    server.code("home", "one", "back", Some("two")).await.ok();
    let join = |token: &str| json!({ "code": secret("back"), "device": device("two"), "token": secret(token) });
    let ask = |token: &str| server.ask("POST", "/v1/join").json(&join(token));
    // An ended token is never used again.
    ask("two").send().await.is("taken");
    ask("two-again").send().await.ok();
    server.list("home", "two").await.is("unauthorized");
    server.list("home", "two-again").await.ok();
    assert_eq!(server.devices("home", "one").await, ids(&["one", "two"]));

    // If somebody else removes it after it left, it is removed for good.
    server.end("home", "two-again", &path("two")).await.ok();
    server.end("home", "one", &path("two")).await.ok();
    server
        .code("home", "one", "more", Some("two"))
        .await
        .is("taken");
}

#[tokio::test]
async fn a_vault_goes_with_its_last_device() {
    let server = Server::start().await;
    server.person("home", "one").await;
    server.end("home", "one", &path("one")).await.ok();
    server.person("home", "two").await;
    server.put("home", "two", "file").await.ok();
    // But not if something is in it.
    server.end("home", "two", &path("two")).await.ok();
    server
        .join(&server.invite(), Some("home"), "three")
        .await
        .is("taken");
}

#[tokio::test]
async fn only_the_last_ended_codes_are_remembered() {
    let server = home(&[]).await;
    for number in 0..30 {
        let code = format!("code {number}");
        server.code("home", "one", &code, None).await.ok();
    }
    let codes = server.everything();
    let codes = codes.iter().filter(|line| line.starts_with("codes "));
    // With the invite, the unused one, and the one that the last request ended
    assert!(codes.count() <= 23);
}

#[tokio::test]
async fn a_device_without_a_file_goes_after_a_day() {
    let server = home(&[]).await;
    for name in ["two", "three", "four"] {
        server.add("home", "one", name).await;
    }
    server.put("home", "three", "file").await.ok();
    let hash = server.file("GET", "home", "three").send().await;
    let hash = hash.header("etag").unwrap();
    // One that deleted its file has stored one.
    server
        .file("DELETE", "home", "three")
        .header("If-Match", hash)
        .send()
        .await
        .ok();
    server.end("home", "one", &path("four")).await.ok();
    let before = cursor(&server.list("home", "one").await.ok());

    server.advance(DAY - 1);
    server.list("home", "two").await.ok();
    server.advance(1);
    server.list("home", "two").await.is("unauthorized");
    let list = server.list("home", "one").await.ok();
    assert_ne!(cursor(&list), before);
    assert_eq!(server.devices("home", "one").await, ids(&["one", "three"]));

    // As if it had left: it comes back only with a code for exactly its id.
    server.code("home", "one", "two-new", None).await.ok();
    let body =
        json!({ "code": secret("two-new"), "device": device("four"), "token": secret("new") });
    server
        .ask("POST", "/v1/join")
        .json(&body)
        .send()
        .await
        .is("taken");
    let body =
        json!({ "code": secret("two-new"), "device": device("two"), "token": secret("new") });
    let join = server.ask("POST", "/v1/join").json(&body);
    join.send().await.is("taken");
    server.code("home", "one", "back", Some("two")).await.ok();
    let body = json!({ "code": secret("back"), "device": device("two"), "token": secret("new") });
    server.ask("POST", "/v1/join").json(&body).send().await.ok();
}

/// The database can be written again only later. The list lacks the device at once.
#[tokio::test]
async fn the_cursor_changes_with_the_list_also_before_it_is_tidied() {
    let server = home(&[]).await;
    server.add("home", "one", "empty").await;
    server.advance(DAY - 1);
    let before = cursor(&server.list("home", "one").await.ok());
    let database = server.database();
    database.execute_batch("BEGIN IMMEDIATE").unwrap();
    server.advance(1);
    let start = std::time::Instant::now();
    let list = server.list("home", "one").await.ok();
    assert!(start.elapsed().as_secs() < 2);
    assert_eq!(list["devices"].as_array().unwrap().len(), 1);
    assert_ne!(cursor(&list), before);
    let changes = server.changes("home", "one", &before).send().await.ok();
    assert_eq!(cursor(&changes), cursor(&list));
    database.execute_batch("ROLLBACK").unwrap();
    server.advance(MINUTE);
    assert_ne!(
        cursor(&server.list("home", "one").await.ok()),
        cursor(&list)
    );
}

/// Its old row is what remembers the code.
#[tokio::test]
async fn a_used_code_stays_used_after_its_device_came_back() {
    let server = home(&[]).await;
    server.code("home", "one", "open", None).await.ok();
    server.join(&secret("open"), None, "two").await.ok();
    server.put("home", "two", "file").await.ok();
    server.end("home", "two", &path("two")).await.ok();
    server.code("home", "one", "back", Some("two")).await.ok();
    let body =
        json!({ "code": secret("back"), "device": device("two"), "token": secret("two-new") });
    server.ask("POST", "/v1/join").json(&body).send().await.ok();
    // Something that is tidied away
    server.add("home", "one", "empty").await;
    server.advance(2 * DAY);
    server.list("home", "one").await.ok();
    server.code("home", "one", "open", None).await.ok();
    server.join(&secret("open"), None, "three").await.is("code");
}

#[tokio::test]
async fn a_vault_that_was_given_up_can_be_made_again() {
    let server = Server::start().await;
    server.person("home", "one").await;
    server.advance(DAY);
    server.list("home", "one").await.is("unauthorized");
    let body = json!({
        "code": server.invite(), "vault": vault("home"), "device": device("one"),
        "token": secret("new"),
    });
    server.ask("POST", "/v1/join").json(&body).send().await.ok();
}

#[tokio::test]
async fn a_vault_goes_when_only_devices_without_access_are_left() {
    let server = Server::start().await;
    server.person("home", "one").await;
    server.add("home", "one", "two").await;
    server.end("home", "two", &path("two")).await.ok();
    server.advance(DAY);
    server.list("home", "one").await.is("unauthorized");
    let left = server.everything();
    assert!(
        left.iter().all(|line| line.starts_with("tokens ")),
        "{left:?}"
    );
}

#[tokio::test]
async fn codes_and_invites_end() {
    let server = home(&[]).await;
    let (used, late) = (server.invite(), server.invite());
    server.advance(7 * DAY - 1);
    server.join(&used, Some("next"), "next").await.ok();
    server.code("home", "one", "used", None).await.ok();
    server.advance(1);
    server.join(&late, Some("last"), "last").await.is("code");
    server.advance(10 * MINUTE - 2);
    server.join(&secret("used"), None, "two").await.ok();
    server.code("home", "one", "late", None).await.ok();
    server.advance(10 * MINUTE);
    server.join(&secret("late"), None, "three").await.is("code");
}

#[tokio::test]
async fn an_upload_ends_with_its_token() {
    let server = home(&["two"]).await;
    let before = server.file("GET", "home", "two").send().await;
    let tag = before.header("etag").unwrap();
    let ask = server
        .file("PUT", "home", "two")
        .header("If-Match", tag)
        .bytes(file("home", "two", "after the end"));
    let mut upload = ask.begin(5).await;
    settled().await;
    server.end("home", "one", &path("two")).await.ok();
    upload
        .write_all(&ask.body[ask.body.len() - 5..])
        .await
        .unwrap();
    Answer::read(upload).await.unwrap().is("unauthorized");

    let after = server.file("GET", "home", "two").token("one");
    let after = crate::tools::Ask {
        headers: after.headers[1..].to_vec(),
        ..after
    };
    assert_eq!(after.send().await.body, before.body);
}

#[tokio::test]
async fn ending_all_others_leaves_no_way_in() {
    let server = home(&["two"]).await;
    server.code("home", "one", "own", None).await.ok();
    server.code("home", "two", "other", None).await.ok();
    server.end("home", "one", "").await.ok();
    for code in ["own", "other"] {
        server.join(&secret(code), None, "three").await.is("code");
    }
    assert_eq!(server.devices("home", "one").await, ids(&["one"]));
}

#[tokio::test]
async fn waiting_ends_with_a_change() {
    let server = home(&["two"]).await;
    server.person("foreign", "stranger").await;
    let first = cursor(&server.list("home", "one").await.ok());
    let wait = |after: String| {
        let ask = server.changes("home", "one", &after);
        tokio::spawn(async move { cursor(&ask.send().await.ok()) })
    };

    let waiting = wait(first.clone());
    settled().await;
    // Neither a change elsewhere, nor one that changes nothing here, nor a look at it
    server.put("foreign", "stranger", "file").await.ok();
    server.code("home", "one", "code", None).await.ok();
    server.advance(2 * HOUR);
    server.list("home", "two").await.ok();
    settled().await;
    assert!(!waiting.is_finished());

    server.join(&secret("code"), None, "three").await.is("code");
    server.file("GET", "home", "two").send().await;
    let tag = format!("\"{}\"", crate::tools::hash(&file("home", "two", "file")));
    server
        .file("DELETE", "home", "two")
        .header("If-Match", &tag)
        .send()
        .await
        .ok();
    let second = waiting.await.unwrap();
    assert_ne!(second, first);
    // It is answered at once if it is another one already.
    assert_eq!(wait(first).await.unwrap(), second);

    let waiting = wait(second.clone());
    settled().await;
    server.end("home", "one", &path("two")).await.ok();
    assert_ne!(waiting.await.unwrap(), second);
}

#[tokio::test]
async fn waiting_ends_with_the_token() {
    let server = home(&["two", "three"]).await;
    let first = cursor(&server.list("home", "one").await.ok());
    let wait = |name: &str| {
        let ask = server.changes("home", name, &first);
        tokio::spawn(async move { ask.send().await })
    };
    let (two, three) = (wait("two"), wait("three"));
    settled().await;
    server.end("home", "one", &path("two")).await.ok();
    two.await.unwrap().is("unauthorized");
    three.await.unwrap().ok();

    let first = cursor(&server.list("home", "one").await.ok());
    let ask = server.changes("home", "three", &first);
    let waiting = tokio::spawn(async move { ask.send().await });
    settled().await;
    server
        .ask("DELETE", &format!("/v1/vaults/{}", vault("home")))
        .token("one")
        .json(&json!({ "confirm": vault("home") }))
        .send()
        .await
        .ok();
    waiting.await.unwrap().is("unauthorized");
}

/// Its id is in use, however often it left before.
#[tokio::test]
async fn coming_back_uses_up_no_id() {
    let limits = Limits {
        used_up: 1,
        ..Limits::default()
    };
    let server = Server::with(limits).await;
    server.person("home", "one").await;
    server.add("home", "one", "two").await;
    let mut token = "two".to_owned();
    for again in ["first", "second"] {
        server.end("home", &token, &path("two")).await.ok();
        server.code("home", "one", again, Some("two")).await.ok();
        // As from the command line, which takes no notice of the limit
        let sql = "UPDATE codes SET made_by = NULL WHERE state = 0";
        server.database().execute(sql, []).unwrap();
        token = format!("two-{again}");
        let body =
            json!({ "code": secret(again), "device": device("two"), "token": secret(&token) });
        server.ask("POST", "/v1/join").json(&body).send().await.ok();
    }
    server.add("home", "one", "three").await;
}
