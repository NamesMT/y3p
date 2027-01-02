//! The [Digital Asset Links](https://developers.google.com/digital-asset-links/v1/statements) of a
//! website: which apps on Android it trusts.

use serde_json::Value as Json;

/// What Android itself takes at most.
const MAX_BYTES: usize = 1024 * 1024;

/// Whether the `assetlinks.json` of a website names an app for a relation, such as
/// `delegate_permission/common.get_login_creds`.
///
/// `certificates` are the SHA-256 of the certificate that signs the app, and of those that did before.
/// One is enough, so an app that several have signed together has none here.
///
/// The document can hold anything. What is not clear counts for nothing, and neither does an `include`,
/// because nobody gets the other file. Whoever gets this one takes it from `https://`, the RP ID and
/// `/.well-known/assetlinks.json`, follows no redirect, and refuses every status but 200.
pub fn names_app(
    document: &[u8],
    relation: &str,
    package: &str,
    certificates: &[[u8; 32]],
) -> bool {
    if document.len() > MAX_BYTES {
        return false;
    }
    let Ok(Json::Array(statements)) = serde_json::from_slice(document) else {
        return false;
    };
    let has = |list: &Json, is_it: &dyn Fn(&str) -> bool| {
        let mut items = list.as_array().into_iter().flatten();
        items.any(|item| item.as_str().is_some_and(is_it))
    };
    statements.iter().any(|statement| {
        let [relations, target] = ["relation", "target"].map(|name| &statement[name]);
        statement.get("include").is_none()
            && has(relations, &|named| named == relation)
            && target["namespace"] == "android_app"
            && target["package_name"] == package
            && has(&target["sha256_cert_fingerprints"], &|text| {
                fingerprint(text).is_some_and(|found| certificates.contains(&found))
            })
    })
}

/// 32 bytes as `14:6D:E9:…`. Android takes small letters too.
fn fingerprint(text: &str) -> Option<[u8; 32]> {
    let byte = |pair: &str| {
        let is_hex = pair.len() == 2 && pair.bytes().all(|digit| digit.is_ascii_hexdigit());
        is_hex.then(|| u8::from_str_radix(pair, 16).ok()).flatten()
    };
    let bytes: Option<Vec<u8>> = text.split(':').map(byte).collect();
    bytes?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::{MAX_BYTES, names_app};

    const LOGIN: &str = "delegate_permission/common.get_login_creds";
    const PRINT: &str = "14:6D:E9:83:C5:73:06:50:D8:EE:B9:95:2F:34:FC:64:\
        16:A0:83:42:E6:1D:BE:A8:8A:04:96:B2:3F:CF:44:E5";
    const CERTIFICATE: [u8; 32] = [
        0x14, 0x6d, 0xe9, 0x83, 0xc5, 0x73, 0x06, 0x50, 0xd8, 0xee, 0xb9, 0x95, 0x2f, 0x34, 0xfc,
        0x64, 0x16, 0xa0, 0x83, 0x42, 0xe6, 0x1d, 0xbe, 0xa8, 0x8a, 0x04, 0x96, 0xb2, 0x3f, 0xcf,
        0x44, 0xe5,
    ];

    fn names(document: impl AsRef<[u8]>) -> bool {
        names_app(
            document.as_ref(),
            LOGIN,
            "com.example.app",
            &[[1; 32], CERTIFICATE],
        )
    }

    fn statement() -> Json {
        json!({
            "relation": ["delegate_permission/common.handle_all_urls", LOGIN],
            "target": {
                "namespace": "android_app",
                "package_name": "com.example.app",
                "sha256_cert_fingerprints": ["00:11", PRINT],
            },
        })
    }

    fn with(place: &str, value: Json) -> String {
        let mut list = json!([statement()]);
        *list.pointer_mut(&format!("/0/{place}")).unwrap() = value;
        list.to_string()
    }

    #[test]
    fn a_statement_names_an_app() {
        assert!(names(json!([statement()]).to_string()));
        // What is strange beside it takes nothing away.
        let others = json!([
            1, null, {}, [], { "include": "https://example.com/more.json" },
            { "relation": LOGIN, "target": { "namespace": "web", "site": "https://example.com" } },
            statement(),
        ]);
        assert!(names(others.to_string()));
        let small = PRINT.to_lowercase();
        assert!(names(with(
            "target/sha256_cert_fingerprints",
            json!([small])
        )));
    }

    #[test]
    fn all_of_it_has_to_fit() {
        for (place, value) in [
            (
                "relation",
                json!(["delegate_permission/common.handle_all_urls"]),
            ),
            ("relation", json!([format!("{LOGIN}s")])),
            ("relation", json!(LOGIN)),
            ("relation", json!([[LOGIN]])),
            ("relation", json!([])),
            ("target", json!([])),
            ("target/namespace", json!("web")),
            ("target/namespace", json!(null)),
            ("target/package_name", json!("com.example.app2")),
            ("target/package_name", json!("com.example.App")),
            ("target/package_name", json!(["com.example.app"])),
            ("target/sha256_cert_fingerprints", json!(PRINT)),
            ("target/sha256_cert_fingerprints", json!([])),
            (
                "target/sha256_cert_fingerprints",
                json!([PRINT.replace(':', "")]),
            ),
            (
                "target/sha256_cert_fingerprints",
                json!([PRINT.replace("14:", "+14:")]),
            ),
            (
                "target/sha256_cert_fingerprints",
                json!([PRINT.replace("06:", "+6:")]),
            ),
            (
                "target/sha256_cert_fingerprints",
                json!([PRINT.replace("06:", "6:")]),
            ),
            (
                "target/sha256_cert_fingerprints",
                json!([PRINT.replace("14:", "15:")]),
            ),
            (
                "target/sha256_cert_fingerprints",
                json!([PRINT.replace("14:", "")]),
            ),
            (
                "target/sha256_cert_fingerprints",
                json!([format!("{PRINT}:00")]),
            ),
            (
                "target/sha256_cert_fingerprints",
                json!([format!(" {PRINT}")]),
            ),
        ] {
            let document = with(place, value);
            assert!(!names(&document), "{document}");
        }
        // Each half in another statement is none.
        let other = |place: &str, value| {
            let list: Json = serde_json::from_str(&with(place, value)).unwrap();
            list[0].clone()
        };
        let halves = [
            other("relation", json!([])),
            other("target/package_name", json!("com.example.other")),
        ];
        assert!(!names(json!(halves).to_string()));
        let mut included = statement();
        included["include"] = json!("https://example.com/more.json");
        assert!(!names(json!([included]).to_string()));
        let document = json!([statement()]).to_string();
        assert!(!names_app(
            document.as_bytes(),
            LOGIN,
            "com.example.app",
            &[]
        ));
    }

    #[test]
    fn a_hostile_document_names_nobody() {
        let good = json!([statement()]).to_string();
        for document in [
            String::new(),
            "null".to_owned(),
            statement().to_string(),
            json!({ "statements": [statement()] }).to_string(),
            format!("{good} x"),
            format!("\u{feff}{good}"),
            good.replace("}]", "},]"),
            good.replace(']', ""),
            "[".repeat(MAX_BYTES),
        ] {
            assert!(!names(document));
        }
        assert!(!names([good.as_bytes(), &[0xff]].concat()));
        let padded = |length: usize| format!("{good}{}", " ".repeat(length - good.len()));
        assert!(names(padded(MAX_BYTES)));
        assert!(!names(padded(MAX_BYTES + 1)));
    }
}
