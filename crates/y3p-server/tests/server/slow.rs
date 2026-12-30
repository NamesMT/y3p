//! Clients that are slow, stop, or send something else.

use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::sleep;
use y3p_server::Limits;

use crate::tools::{Answer, Ask, Server, connect, file, hash, secret, vault};

/// Sends the request with exactly these bytes as its body, without a length.
pub async fn raw(ask: &Ask, body: &[u8]) -> Answer {
    let head = Ask {
        body: Vec::new(),
        ..ask.clone()
    }
    .head();
    let mut stream = connect(ask.address).await;
    let _ = stream.write_all(&[head.as_bytes(), body].concat()).await;
    Answer::read(stream).await.unwrap()
}

async fn home(limits: Limits) -> Server {
    let server = Server::with(limits).await;
    server.person("home", "one").await;
    server
}

fn upload(server: &Server, size: usize) -> Ask {
    let mut body = file("home", "one", "");
    body.resize(size, 7);
    let ask = server
        .file("PUT", "home", "one")
        .header("If-None-Match", "*");
    ask.bytes(body)
}

const IDLE: Duration = Duration::from_millis(400);

fn quick() -> Limits {
    Limits {
        idle: IDLE,
        request: IDLE * 4,
        headers: IDLE * 4,
        ..Limits::default()
    }
}

#[tokio::test]
async fn a_client_that_stops_is_cut_off() {
    let server = home(quick()).await;
    let whole = upload(&server, 100);
    for sent in ["", "GET /v1/in", &whole.head(), &(whole.head() + "Y3PV")] {
        let start = Instant::now();
        let mut stream = connect(server.address).await;
        stream.write_all(sent.as_bytes()).await.unwrap();
        assert!(Answer::read(stream).await.is_none());
        let took = start.elapsed();
        assert!(took >= IDLE && took < IDLE * 3, "{sent}: {took:?}");
    }
    server
        .file("GET", "home", "one")
        .send()
        .await
        .is("notFound");
}

#[tokio::test]
async fn a_client_that_is_always_a_bit_late_is_cut_off() {
    let server = home(quick()).await;
    let start = Instant::now();
    let ask = upload(&server, 100);
    let mut stream = ask.begin(60).await;
    for byte in &ask.body[40..] {
        sleep(IDLE / 4).await;
        if stream.write_all(&[*byte]).await.is_err() {
            break;
        }
    }
    let took = start.elapsed();
    assert!(took >= IDLE * 4 && took < IDLE * 7, "{took:?}");
    server
        .file("GET", "home", "one")
        .send()
        .await
        .is("notFound");
}

#[tokio::test]
async fn a_slow_client_that_goes_on_is_served() {
    let server = home(quick()).await;
    let ask = upload(&server, 100);
    let mut stream = ask.begin(4).await;
    for byte in &ask.body[96..] {
        sleep(IDLE / 2).await;
        stream.write_all(&[*byte]).await.unwrap();
    }
    Answer::read(stream).await.unwrap().ok();
}

#[tokio::test]
async fn a_client_that_does_not_read_is_cut_off() {
    let server = home(quick()).await;
    // More than what the system takes for a connection, so the server has to wait.
    upload(&server, 4 * 1024 * 1024).send().await.ok();
    let mut streams = Vec::new();
    for _ in 0..4 {
        streams.push(server.file("GET", "home", "one").begin(0).await);
    }
    sleep(IDLE * 3).await;
    for mut stream in streams {
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes).await;
        assert!(bytes.len() < 4 * 1024 * 1024 + 100);
    }
}

#[tokio::test]
async fn a_body_that_is_cut_off_changes_nothing() {
    let server = home(Limits::default()).await;
    let before = server.everything();
    let ask = upload(&server, 1000);
    drop(ask.begin(1).await);
    let mut half = ask.begin(1).await;
    half.shutdown().await.unwrap();
    let _ = Answer::read(half).await;
    // Parts of the body, without the last one
    let ask = Ask {
        body: Vec::new(),
        ..ask
    }
    .header("Transfer-Encoding", "chunked");
    let mut stream = ask.begin(0).await;
    let body = file("home", "one", "");
    let part = [format!("{:x}\r\n", body.len()).as_bytes(), &body, b"\r\n"].concat();
    stream.write_all(&part).await.unwrap();
    stream.shutdown().await.unwrap();
    let _ = Answer::read(stream).await;
    assert_eq!(server.everything(), before);
}

#[tokio::test]
async fn an_early_answer_arrives() {
    let server = home(Limits::default()).await;
    // Refused before the body is read: the client still gets the word.
    for _ in 0..5 {
        let mut ask = upload(&server, 4 * 1024 * 1024);
        ask.headers[0].1 = format!("Bearer {}", secret("unknown"));
        for (ask, word) in [
            (ask, "unauthorized"),
            (upload(&server, 5 * 1024 * 1024), "tooLarge"),
        ] {
            // Not every system reads an answer after it could not send.
            let mut stream = connect(server.address).await;
            stream.write_all(ask.head().as_bytes()).await.unwrap();
            stream.write_all(&ask.body).await.unwrap();
            Answer::read(stream).await.unwrap().is(word);
        }
    }
    // One that asks first is told without the body.
    let mut ask = upload(&server, 1000).header("Expect", "100-continue");
    ask.headers[0].1 = format!("Bearer {}", secret("unknown"));
    let answer = Answer::read(ask.begin(1000).await).await;
    answer.unwrap().is("unauthorized");
}

#[tokio::test]
async fn what_is_no_http_gets_no_answer_of_ours() {
    let server = home(Limits::default()).await;
    for text in [
        "hello\r\n\r\n",
        "GET / HTTP/9.9\r\n\r\n",
        "\u{16}\u{3}\u{1}",
    ] {
        let mut stream = connect(server.address).await;
        stream.write_all(text.as_bytes()).await.unwrap();
        stream.shutdown().await.unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer).await;
        assert!(!answer.contains("200"), "{answer}");
    }
    server.ask("GET", "/v1/info").send().await.ok();
}

#[tokio::test]
async fn a_token_has_one_form() {
    let server = home(Limits::default()).await;
    let path = format!("/v1/vaults/{}", vault("home"));
    let token = secret("one");
    let ask = |text: &str| server.ask("GET", &path).header("Authorization", text);
    ask(&format!("Bearer {token}")).send().await.ok();
    for text in [
        "",
        "Bearer",
        "Bearer ",
        &token,
        &format!("Basic {token}"),
        &format!("Bearer {token}="),
        &format!("Bearer {token} {token}"),
        &format!("Bearer {}", hash(token.as_bytes())),
    ] {
        ask(text).send().await.is("unauthorized");
    }
    let twice = ask(&format!("Bearer {token}")).header("Authorization", &format!("Bearer {token}"));
    twice.send().await.is("unauthorized");
}

#[tokio::test]
async fn stopping_ends_what_waits() {
    let mut server = home(Limits::default()).await;
    let cursor = server.list("home", "one").await.ok()["cursor"].clone();
    let ask = server.changes("home", "one", cursor.as_str().unwrap());
    let waiting = tokio::spawn(async move { ask.send().await });
    let upload = upload(&server, 100);
    let mut begun = upload.begin(1).await;
    sleep(Duration::from_millis(200)).await;
    let start = Instant::now();
    server.stop.take().unwrap().send(()).unwrap();
    assert_eq!(waiting.await.unwrap().ok()["cursor"], cursor);
    // One that has begun can end.
    begun.write_all(&[7]).await.unwrap();
    Answer::read(begun).await.unwrap().ok();
    (&mut server.task).await.unwrap();
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(TcpStream::connect(server.address).await.is_err());
}
