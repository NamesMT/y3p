//! Files and their conditions.

use serde_json::json;
use tokio::task::JoinSet;

use crate::tools::{Answer, Ask, Server, base64, device, file, hash, vault};

async fn home() -> Server {
    let server = Server::start().await;
    server.person("home", "one").await;
    server
}

fn write(server: &Server, text: &str, expected: Option<&[u8]>) -> Ask {
    let ask = server
        .file("PUT", "home", "one")
        .bytes(file("home", "one", text));
    match expected {
        Some(expected) => ask.header("If-Match", &format!("\"{}\"", hash(expected))),
        None => ask.header("If-None-Match", "*"),
    }
}

fn is_file(answer: &Answer, bytes: &[u8]) {
    assert_eq!(answer.status, 200);
    assert_eq!(
        answer.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(
        answer.header("etag").unwrap(),
        format!("\"{}\"", hash(bytes))
    );
    assert!(answer.body == bytes);
}

#[tokio::test]
async fn a_file_is_written_read_and_deleted() {
    let server = home().await;
    let (first, second) = (file("home", "one", "1"), file("home", "one", "2"));
    let answer = write(&server, "1", None).send().await;
    assert_eq!(answer.ok(), json!({ "hash": hash(&first) }));
    assert_eq!(
        answer.header("etag").unwrap(),
        format!("\"{}\"", hash(&first))
    );
    is_file(&server.file("GET", "home", "one").send().await, &first);

    // Refused, with the hash of the one that is there.
    let refused = write(&server, "2", Some(&second)).send().await;
    refused.is("changed");
    assert_eq!(
        refused.header("etag").unwrap(),
        format!("\"{}\"", hash(&first))
    );

    write(&server, "2", Some(&first)).send().await.ok();
    // The same again, although the condition is not true any more
    assert_eq!(
        write(&server, "2", Some(&first)).send().await.ok(),
        json!({ "hash": hash(&second) })
    );
    is_file(&server.file("GET", "home", "one").send().await, &second);

    let delete = |of: &[u8]| {
        let tag = format!("\"{}\"", hash(of));
        server
            .file("DELETE", "home", "one")
            .header("If-Match", &tag)
    };
    delete(&first).send().await.is("changed");
    delete(&second).send().await.ok();
    delete(&second).send().await.is("notFound");
    server
        .file("GET", "home", "one")
        .send()
        .await
        .is("notFound");
    let refused = write(&server, "1", Some(&second)).send().await;
    refused.is("changed");
    assert_eq!(refused.header("etag"), None);
}

#[tokio::test]
async fn the_largest_file_comes_back_whole() {
    let server = home().await;
    let mut large = file("home", "one", "");
    large.resize_with(4 * 1024 * 1024, {
        let mut next = 0_u32;
        move || {
            next = next.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            next.to_be_bytes()[0]
        }
    });
    let mut ask = write(&server, "", None);
    ask.body.clone_from(&large);
    ask.send().await.ok();
    is_file(&server.file("GET", "home", "one").send().await, &large);
}

#[tokio::test]
async fn any_version_of_the_format_is_stored() {
    let server = home().await;
    let mut other = file("home", "one", "");
    other[4..7].copy_from_slice(&[0, 9, 9]);
    let mut ask = write(&server, "", None);
    ask.body.clone_from(&other);
    ask.send().await.ok();
    is_file(&server.file("GET", "home", "one").send().await, &other);
    ask.body.pop();
    ask.send().await.is("invalid");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_of_two_uploads_wins() {
    let server = home().await;
    write(&server, "start", None).send().await.ok();
    let mut before = file("home", "one", "start");
    for round in 0..5 {
        let mut uploads = JoinSet::new();
        for by in 0..4 {
            let text = format!("{round} {by}");
            let ask = write(&server, &text, Some(&before));
            uploads.spawn(async move { (ask.send().await, ask.body) });
        }
        let mut stored = Vec::new();
        while let Some(upload) = uploads.join_next().await {
            let (answer, body) = upload.unwrap();
            match answer.word().as_str() {
                "ok" => stored.push(body),
                word => assert_eq!(word, "changed"),
            }
        }
        assert_eq!(stored.len(), 1);
        before = stored.remove(0);
        is_file(&server.file("GET", "home", "one").send().await, &before);
    }
}

#[tokio::test]
async fn every_change_gives_another_cursor() {
    let server = home().await;
    let mut seen = Vec::new();
    let mut look = async |server: &Server| {
        let cursor = server.list("home", "one").await.ok()["cursor"].clone();
        assert!(!seen.contains(&cursor));
        seen.push(cursor.clone());
        // Looking changes nothing.
        assert_eq!(server.list("home", "one").await.ok()["cursor"], cursor);
    };
    look(&server).await;
    write(&server, "1", None).send().await.ok();
    look(&server).await;
    write(&server, "2", Some(&file("home", "one", "1")))
        .send()
        .await
        .ok();
    look(&server).await;
    server.add("home", "one", "two").await;
    look(&server).await;
    server
        .end("home", "one", &format!("/{}", device("two")))
        .await
        .ok();
    look(&server).await;
    let tag = format!("\"{}\"", hash(&file("home", "one", "2")));
    server
        .file("DELETE", "home", "one")
        .header("If-Match", &tag)
        .send()
        .await
        .ok();
    look(&server).await;
}

#[tokio::test]
async fn only_the_hashes_of_secrets_are_stored() {
    let server = Server::start().await;
    let invite = server.invite();
    server.join(&invite, Some("home"), "one").await.ok();
    server.code("home", "one", "code", None).await.ok();
    let all = std::fs::read(server.folder.database()).unwrap();
    let log = std::fs::read(server.folder.0.join("y3p.sqlite-wal")).unwrap();
    let all = [all, log].concat();
    let has = |bytes: &[u8]| all.windows(bytes.len()).any(|part| part == bytes);
    let mut hashes = 0;
    for secret in [
        invite,
        crate::tools::secret("one"),
        crate::tools::secret("code"),
    ] {
        let bytes = decode(&secret);
        assert!(!has(secret.as_bytes()) && !has(&bytes));
        hashes += usize::from(has(&decode(&hash(&bytes))));
    }
    assert_eq!(hashes, 3);
    assert!(has(&decode_hex(&vault("home"))));
}

fn decode(text: &str) -> Vec<u8> {
    use base64ct::{Base64UrlUnpadded, Encoding};
    let bytes = Base64UrlUnpadded::decode_vec(text).unwrap();
    assert_eq!(base64(&bytes), text);
    bytes
}

fn decode_hex(text: &str) -> Vec<u8> {
    let bytes = (0..text.len()).step_by(2);
    bytes
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}
