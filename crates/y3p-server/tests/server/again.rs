//! The same request again, after its answer was lost.

use serde_json::{Value, json};

use crate::tools::{DAY, MINUTE, Server, device, secret, vault};

async fn home() -> Server {
    let server = Server::start().await;
    server.person("home", "one").await;
    server.put("home", "one", "file").await.ok();
    server
}

async fn post(server: &Server, path: &str, by: Option<&str>, body: &Value) -> crate::tools::Answer {
    let ask = server.ask("POST", path).json(body);
    let ask = match by {
        Some(by) => ask.token(by),
        None => ask,
    };
    ask.send().await
}

/// Sends the request with one value changed after the other, and expects this word each time.
async fn with_changes(server: &Server, path: &str, by: Option<&str>, body: &Value, word: &str) {
    for key in body.as_object().unwrap().keys() {
        let mut changed = body.clone();
        changed[key] = match key.as_str() {
            "vault" => vault("changed"),
            "device" => device("changed"),
            _ => secret("changed"),
        }
        .into();
        let before = server.everything();
        let answer = post(server, path, by, &changed).await;
        assert_eq!(answer.word(), word, "{path} {key}");
        assert_eq!(server.everything(), before);
    }
}

#[tokio::test]
async fn an_invite() {
    let server = Server::start().await;
    let body = json!({
        "code": server.invite(), "vault": vault("home"), "device": device("one"),
        "token": secret("one"),
    });
    let first = post(&server, "/v1/join", None, &body).await.ok();
    assert_eq!(first, json!({ "vault": vault("home") }));
    let before = server.everything();
    assert_eq!(post(&server, "/v1/join", None, &body).await.ok(), first);
    server.put("home", "one", "file").await.ok();

    server.advance(8 * DAY + 1);
    assert_eq!(post(&server, "/v1/join", None, &body).await.ok(), first);
    with_changes(&server, "/v1/join", None, &body, "code").await;
    assert_eq!(server.everything().len(), before.len() + 1);

    // The vault goes, and does not come back.
    server.advance(MINUTE);
    let path = format!("/v1/vaults/{}", vault("home"));
    let confirm = json!({ "confirm": vault("home") });
    server
        .ask("DELETE", &path)
        .token("one")
        .json(&confirm)
        .send()
        .await
        .ok();
    post(&server, "/v1/join", None, &body).await.is("code");
    let left = server.everything();
    assert!(
        left.iter().all(|line| line.starts_with("tokens ")),
        "{left:?}"
    );

    // Its id is free again.
    server
        .join(&server.invite(), Some("home"), "two")
        .await
        .ok();
}

#[tokio::test]
async fn a_device_code() {
    let server = home().await;
    server.code("home", "one", "code", None).await.ok();
    let body = json!({ "code": secret("code"), "device": device("two"), "token": secret("two") });
    let first = post(&server, "/v1/join", None, &body).await.ok();
    assert_eq!(first, json!({ "vault": vault("home") }));
    server.put("home", "two", "file").await.ok();
    server.advance(3 * DAY);
    let before = server.everything();
    assert_eq!(post(&server, "/v1/join", None, &body).await.ok(), first);
    with_changes(&server, "/v1/join", None, &body, "code").await;
    assert_eq!(server.everything(), before);

    // Also not after the device left, although it could come back with another code.
    let path = format!("/{}", device("two"));
    server.end("home", "two", &path).await.ok();
    post(&server, "/v1/join", None, &body).await.is("code");
    server.list("home", "two").await.is("unauthorized");
}

#[tokio::test]
async fn another_vault() {
    let server = home().await;
    let body = json!({ "vault": vault("next"), "device": device("next"), "token": secret("next") });
    assert_eq!(
        post(&server, "/v1/vaults", Some("one"), &body).await.ok(),
        json!({})
    );
    let before = server.everything();
    assert_eq!(
        post(&server, "/v1/vaults", Some("one"), &body).await.ok(),
        json!({})
    );
    assert_eq!(server.everything(), before);
    with_changes(&server, "/v1/vaults", Some("one"), &body, "taken").await;

    let path = format!("/v1/vaults/{}", vault("next"));
    let confirm = json!({ "confirm": vault("next") });
    server
        .ask("DELETE", &path)
        .token("next")
        .json(&confirm)
        .send()
        .await
        .ok();
    post(&server, "/v1/vaults", Some("one"), &body)
        .await
        .is("taken");
    server.list("next", "next").await.is("unauthorized");
    let new = json!({ "vault": vault("next"), "device": device("next"), "token": secret("new") });
    post(&server, "/v1/vaults", Some("one"), &new).await.ok();
}

#[tokio::test]
async fn a_new_id_for_a_copied_device() {
    let server = home().await;
    server.add("home", "one", "two").await;
    let path = format!("/v1/vaults/{}/devices", vault("home"));
    let body = json!({ "device": device("copy"), "token": secret("copy") });
    assert_eq!(
        post(&server, &path, Some("one"), &body).await.ok(),
        json!({})
    );
    let before = server.everything();
    assert_eq!(
        post(&server, &path, Some("one"), &body).await.ok(),
        json!({})
    );
    assert_eq!(server.everything(), before);
    with_changes(&server, &path, Some("one"), &body, "taken").await;
    // Another device did not ask for it.
    post(&server, &path, Some("two"), &body).await.is("taken");
    // The old id and token stay.
    server.list("home", "one").await.ok();
    server.list("home", "copy").await.ok();

    server
        .end("home", "one", &format!("/{}", device("copy")))
        .await
        .ok();
    post(&server, &path, Some("one"), &body).await.is("taken");
    server.list("home", "copy").await.is("unauthorized");
}

#[tokio::test]
async fn a_new_id_that_was_never_used() {
    let server = home().await;
    let path = format!("/v1/vaults/{}/devices", vault("home"));
    let body = json!({ "device": device("copy"), "token": secret("copy") });
    post(&server, &path, Some("one"), &body).await.ok();
    server.advance(DAY);
    // Its access ended and does not come back.
    post(&server, &path, Some("one"), &body).await.is("taken");
    let body = json!({ "device": device("copy"), "token": secret("other") });
    post(&server, &path, Some("one"), &body).await.is("taken");
}

#[tokio::test]
async fn a_request_for_a_code() {
    let server = home().await;
    let path = format!("/v1/vaults/{}/device-codes", vault("home"));
    let body = json!({ "code": secret("code"), "device": device("two") });
    let first = post(&server, &path, Some("one"), &body).await.ok();
    assert_eq!(first, json!({ "ends": server.now() + 10 * MINUTE }));
    server.advance(MINUTE);
    assert_eq!(post(&server, &path, Some("one"), &body).await.ok(), first);
    // With another code this is a new request, which ends the first one.
    let mut other = body.clone();
    other["device"] = device("three").into();
    post(&server, &path, Some("one"), &other).await.is("taken");

    // After its time it is the same answer, and not a new code.
    server.advance(9 * MINUTE);
    assert_eq!(post(&server, &path, Some("one"), &body).await.ok(), first);
    server.join(&secret("code"), None, "two").await.is("code");

    let next = json!({ "code": secret("next"), "device": device("two") });
    let second = post(&server, &path, Some("one"), &next).await.ok();
    server.join(&secret("next"), None, "two").await.ok();
    server.advance(MINUTE);
    assert_eq!(post(&server, &path, Some("one"), &next).await.ok(), second);
}
