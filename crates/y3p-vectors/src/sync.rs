//! Sections 1, 2 and 4 of sync.md. The core has nothing of this: the client's adapters test
//! themselves with it.

use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};

use crate::cases::Cases;
use crate::output::hex;

const VAULT: &str = "000102030405060708090a0b0c0d0e0f";
const DEVICE: &str = "a1a2a3a4a5a6a7a8";
const TIME: &str = "1369353600000";
const KEY_ID: &str = "AKIAIOSFODNN7EXAMPLE";
const SECRET: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";

pub fn sync() -> Cases {
    let mut cases = Cases::default();
    names(&mut cases);
    listed(&mut cases);
    addresses(&mut cases);
    requests(&mut cases);
    signatures(&mut cases);
    cases
}

fn names(cases: &mut Cases) {
    let long = "x".repeat(100);
    let longest = [long.as_str(); 5].join("/")[..500].to_owned();
    let too_long = format!("{longest}y");
    for (name, folder, allowed) in [
        ("no folder", "", true),
        ("a folder", "my/y3p", true),
        ("every kind of character", "A-z_0.9/...", true),
        ("a part of 100 characters", &long, true),
        ("a folder of 500 characters", &longest, true),
        ("a part of 101 characters", &"x".repeat(101), false),
        ("a folder of 501 characters", &too_long, false),
        ("a slash at the start", "/a", false),
        ("a slash at the end", "a/", false),
        ("an empty part", "a//b", false),
        ("the part .", "a/./b", false),
        ("the part ..", "../b", false),
        ("a space", "a b", false),
        ("an encoded character", "a%2fb", false),
        ("a letter that is not ASCII", "\u{e9}", false),
        ("a line end", "a\n", false),
    ] {
        let start = if folder.is_empty() {
            String::new()
        } else {
            format!("{folder}/")
        };
        let file = allowed.then(|| format!("{start}{VAULT}/devices/{DEVICE}.y3p"));
        cases.gives(
            format!("folder: {name}"),
            json!({ "folder": folder, "vault_id": VAULT, "device_id": DEVICE }),
            json!({ "object_key": file }),
        );
    }
}

fn listed(cases: &mut Cases) {
    let known = format!("my/{VAULT}/devices/{DEVICE}.y3p");
    for (name, key) in [
        ("upper case", known.replace(DEVICE, "A1A2A3A4A5A6A7A8")),
        (
            "a digit too many",
            known.replace(DEVICE, &format!("{DEVICE}0")),
        ),
        ("a digit missing", known.replace(DEVICE, &DEVICE[1..])),
        ("another ending", known.replace(".y3p", ".y3p.tmp")),
        ("another vault", known.replace(VAULT, &"1".repeat(32))),
        ("another folder", known.replace("my/", "your/")),
        ("an object", known.replace("devices", "objects")),
        ("one folder deeper", known.replace("devices/", "devices/a/")),
        ("a way out", known.replace(DEVICE, "../a1a2a3a4a5a6a")),
    ] {
        cases.gives(
            format!("listed, not a file: {name}"),
            json!({ "folder": "my", "vault_id": VAULT, "listed": key }),
            json!({ "device_id": null }),
        );
    }
    cases.gives(
        "listed: a file",
        json!({ "folder": "my", "vault_id": VAULT, "listed": known }),
        json!({ "device_id": DEVICE }),
    );
}

fn addresses(cases: &mut Cases) {
    for (name, address, used) in [
        (
            "a host",
            "https://sync.example",
            Some("https://sync.example"),
        ),
        (
            "a port and a path",
            "https://example.org:8443/a/y3p",
            Some("https://example.org:8443/a/y3p"),
        ),
        (
            "a slash at the end",
            "https://example.org/y3p/",
            Some("https://example.org/y3p"),
        ),
        (
            "a host in upper case",
            "https://Sync.Example/Y3p",
            Some("https://sync.example/Y3p"),
        ),
        (
            "http on this computer",
            "http://localhost:8420",
            Some("http://localhost:8420"),
        ),
        (
            "http on 127.0.0.1",
            "http://127.0.0.1:8420",
            Some("http://127.0.0.1:8420"),
        ),
        ("http elsewhere", "http://sync.example", None),
        ("http in the home network", "http://192.168.1.2", None),
        (
            "http on a host that begins like this computer",
            "http://localhost.example",
            None,
        ),
        ("another protocol", "ftp://localhost", None),
        ("no protocol", "sync.example", None),
        ("a user", "https://me@sync.example", None),
        (
            "a user and a password",
            "https://me:word@sync.example",
            None,
        ),
        ("a query", "https://sync.example/?a=b", None),
        ("an empty query", "https://sync.example?", None),
        ("a fragment", "https://sync.example/#a", None),
        ("the part ..", "https://sync.example/a/../b", None),
        ("an encoded ..", "https://sync.example/%2e%2e/b", None),
        ("an empty part", "https://sync.example/a//b", None),
        ("a backslash", "https://sync.example\\@evil.example", None),
    ] {
        cases.gives(
            format!("address: {name}"),
            json!({ "address": address }),
            json!({ "address": used }),
        );
    }
}

/// The address of a request, from the settings.
fn requests(cases: &mut Cases) {
    let file = format!("my/{VAULT}/devices/{DEVICE}.y3p");
    let list = |token: &str| {
        let mut query = String::new();
        if !token.is_empty() {
            query = format!("continuation-token={}&", encode(token));
        }
        format!(
            "{query}encoding-type=url&list-type=2&max-keys=1000&prefix={}",
            encode(&format!("my/{VAULT}/devices/"))
        )
    };
    for (name, address, path_style, bucket, at) in [
        (
            "path style",
            "https://s3.example",
            true,
            "my.bucket",
            "https://s3.example/my.bucket",
        ),
        (
            "path style below a path",
            "https://s3.example:9000/s3",
            true,
            "bucket",
            "https://s3.example:9000/s3/bucket",
        ),
        (
            "the bucket in the host",
            "https://s3.example:9000",
            false,
            "bucket",
            "https://bucket.s3.example:9000",
        ),
        (
            "the bucket in the host, with a path",
            "https://s3.example/s3",
            false,
            "bucket",
            "https://bucket.s3.example/s3",
        ),
    ] {
        let with_input = |more: Json| {
            let input = json!({ "address": address, "path_style": path_style, "bucket": bucket, "folder": "my", "vault_id": VAULT });
            crate::cases::with(input, more)
        };
        cases.gives(
            format!("S3 address: a file, {name}"),
            with_input(json!({ "device_id": DEVICE })),
            json!({ "url": format!("{at}/{file}") }),
        );
        // An address never has a query right after the host.
        let slash = if at.matches('/').count() == 2 {
            "/"
        } else {
            ""
        };
        for (what, token) in [("the list", ""), ("the next page", "1/a+b=")] {
            let more = if token.is_empty() {
                json!({})
            } else {
                json!({ "continuation": token })
            };
            cases.gives(
                format!("S3 address: {what}, {name}"),
                with_input(more),
                json!({ "url": format!("{at}{slash}?{}", list(token)) }),
            );
        }
    }
}

struct Request<'a> {
    region: &'a str,
    method: &'a str,
    url: &'a str,
    headers: &'a [(&'a str, &'a str)],
    body: &'a [u8],
}

fn signatures(cases: &mut Cases) {
    let get = |url, headers| Request {
        region: "us-east-1",
        method: "GET",
        url,
        headers,
        body: b"",
    };
    // AWS publishes these three, with the signature.
    for (name, request, signature) in [
        (
            "a part of an object",
            get(
                "https://examplebucket.s3.amazonaws.com/test.txt",
                &[("range", "bytes=0-9")],
            ),
            "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41",
        ),
        (
            "a query without a value",
            get("https://examplebucket.s3.amazonaws.com/?lifecycle=", &[]),
            "fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543",
        ),
        (
            "a list",
            get(
                "https://examplebucket.s3.amazonaws.com/?max-keys=2&prefix=J",
                &[],
            ),
            "34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7",
        ),
    ] {
        let expect = sign(&request);
        assert_eq!(expect["signature"], signature, "{name}");
        add_signature(cases, &format!("an example of AWS, {name}"), &request);
    }
    let file = format!("http://127.0.0.1:3900/bucket/my/{VAULT}/devices/{DEVICE}.y3p");
    let put = |headers| Request {
        region: "garage",
        method: "PUT",
        url: &file,
        headers,
        body: b"Y3PV",
    };
    add_signature(cases, "a file", &put(&[]));
    add_signature(
        cases,
        "a file, if there is none",
        &put(&[("if-none-match", "*")]),
    );
    add_signature(
        cases,
        "a file, if it is this one",
        &put(&[("if-match", "\"0a1b\"")]),
    );
    add_signature(
        cases,
        "deleting, with a port",
        &Request {
            method: "DELETE",
            body: b"",
            ..put(&[])
        },
    );
}

fn add_signature(cases: &mut Cases, name: &str, request: &Request<'_>) {
    let headers = request.headers.iter();
    let headers: Vec<_> = headers
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    let input = json!({
        "region": request.region,
        "key_id": KEY_ID,
        "secret": SECRET,
        "time_ms": TIME,
        "method": request.method,
        "url": request.url,
        "headers": headers,
        "body": hex(request.body),
    });
    cases.gives(format!("signature: {name}"), input, sign(request));
}

/// The steps of AWS Signature Version 4 for S3.
fn sign(request: &Request<'_>) -> Json {
    let (_, after) = request.url.split_once("://").unwrap();
    let (host, path) = after.split_once('/').unwrap();
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let hash = hex(&Sha256::digest(request.body));
    let mut headers = vec![
        ("host", host),
        ("x-amz-content-sha256", &hash),
        ("x-amz-date", "20130524T000000Z"),
    ];
    headers.extend(request.headers);
    headers.sort_unstable();
    let names: Vec<_> = headers.iter().map(|(name, _)| *name).collect();
    let names = names.join(";");
    let lines: String = headers
        .iter()
        .map(|(name, value)| format!("{name}:{value}\n"))
        .collect();
    let method = request.method;
    let canonical = format!("{method}\n/{path}\n{query}\n{lines}\n{names}\n{hash}");
    let scope = format!("20130524/{}/s3/aws4_request", request.region);
    let canonical_hash = hex(&Sha256::digest(&canonical));
    let to_sign = format!("AWS4-HMAC-SHA256\n20130524T000000Z\n{scope}\n{canonical_hash}");
    let mut key = format!("AWS4{SECRET}").into_bytes();
    for part in scope.split('/') {
        key = mac(&key, part);
    }
    let signature = hex(&mac(&key, &to_sign));
    json!({
        "canonical": canonical,
        "to_sign": to_sign,
        "signature": signature,
        "authorization": format!(
            "AWS4-HMAC-SHA256 Credential={KEY_ID}/{scope},SignedHeaders={names},Signature={signature}"
        ),
    })
}

fn mac(key: &[u8], text: &str) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).unwrap();
    mac.update(text.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
