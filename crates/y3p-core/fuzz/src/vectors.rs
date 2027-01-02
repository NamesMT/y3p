//! The files, bodies and codes in `vectors/` as seeds, each for the targets that read it.
//! vectors/README.md explains them.

#[path = "../../../y3p-vectors/src/notation.rs"]
mod notation;

use serde_json::{Value as Json, json};
use y3p_core::cbor::{Value, encode};
use y3p_core::crypto::HashSetting;

use self::notation::{bytes, unhex, value};
use crate::codes::Code;
use crate::part;
use crate::seeds::Add;

/// libFuzzer makes inputs that are as long as the longest seed. This is enough for a file
/// with one block.
const MAX_SEED_BYTES: usize = 40_000;

pub(crate) fn add_vectors(add: &mut Add<'_>) {
    // A target says whether it accepts a seed, and the case whether it has to.
    let mut add = |target, name: &str, result: Expected, parts: &[&[u8]]| {
        if parts.iter().map(|part| part.len()).sum::<usize>() <= MAX_SEED_BYTES {
            add(target, &format!("{}vector_{name}", result.prefix()), parts);
        }
    };
    add_values(&mut add);
    add_files(&mut add);
    add_bodies(&mut add);
    add_codes(&mut add);
    add_site_passkeys(&mut add);
}

type AddVector<'a> = dyn FnMut(&'static str, &str, Expected, &[&[u8]]) + 'a;

#[derive(Clone, Copy)]
enum Expected {
    Accepted,
    Refused,
    /// The target does something else than the case.
    Either,
}

impl Expected {
    fn of(case: &Json) -> Self {
        if case["expect"].get("error").is_none() {
            Self::Accepted
        } else {
            Self::Refused
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Accepted => "",
            Self::Refused => "bad_",
            Self::Either => "other_",
        }
    }
}

/// The cases of a file, each with a name for a seed.
fn cases(area: &str, text: &str) -> Vec<(String, Json)> {
    let mut json: Json = serde_json::from_str(text).unwrap();
    let Json::Array(cases) = json["cases"].take() else {
        panic!("{area} has no cases");
    };
    let cases = cases.into_iter().enumerate();
    cases
        .map(|(at, case)| (format!("{area}_{at}"), case))
        .collect()
}

macro_rules! cases {
    ($area:literal) => {
        cases(
            $area,
            include_str!(concat!("../../../../vectors/", $area, ".json")),
        )
    };
}

/// Bytes that do not refer to another case.
fn plain(json: &Json) -> Vec<u8> {
    bytes(json, &|name| panic!("a part of {name}"))
}

fn encoded(json: &Json) -> Vec<u8> {
    encode(&value(json)).unwrap().to_vec()
}

fn add_values(add: &mut AddVector<'_>) {
    for (name, case) in cases!("cbor") {
        let input = &case["input"];
        // The target also says whether the value is a field.
        let result = match Expected::of(&case) {
            Expected::Accepted => Expected::Either,
            refused => refused,
        };
        if let Some(cbor) = input.get("cbor") {
            add("cbor", &name, result, &[&plain(cbor)]);
        }
        for side in ["a", "b"] {
            if let Some(side_value) = input.get(side) {
                let name = &format!("{name}_{side}");
                add("cbor", name, result, &[&encoded(side_value)]);
            }
        }
    }
    for (name, case) in cases!("fields") {
        for part in ["a", "b", "history"] {
            if let Some(field) = case["input"].get(part) {
                let name = &format!("{name}_{part}");
                add("cbor", name, Expected::Accepted, &[&encoded(field)]);
            }
        }
    }
}

fn add_files(add: &mut AddVector<'_>) {
    let files = cases!("file");
    let file_of = |name: &str| {
        let case = files.iter().find(|(_, case)| case["name"] == name);
        unhex(case.unwrap().1["expect"]["file"].as_str().unwrap())
    };
    for (name, case) in &files {
        let file = case["input"].get("file").or(case["expect"].get("file"));
        // Some cases are about files that are too large to be in them.
        let Some(file) = file.map(|file| bytes(file, &file_of)) else {
            continue;
        };
        // What is in the others is not a vault.
        let result = if case["name"] == "format.md 12" {
            Expected::Accepted
        } else {
            Expected::Either
        };
        add("open_file", name, result, &[&[0], &file]);
        // The target adds an empty body, so it gets only what comes before that.
        let length = file.get(97..101).map_or(0, |length| {
            let length = u32::from_be_bytes(length.try_into().unwrap());
            usize::try_from(length).unwrap()
        });
        let start = &file[..file.len().min(101 + length)];
        add("header", name, Expected::Either, &[&[0], start]);
    }

    let example = file_of("format.md 12");
    for (name, case) in cases!("slots") {
        let slots = plain(&case["input"]["slots"]);
        let length = u32::try_from(slots.len()).unwrap().to_be_bytes();
        let parts = [&[0], &example[..97], &length, &slots];
        add("header", &name, Expected::of(&case), &parts);
    }
}

/// A body with these shared contents and empty notes.
fn body(shared: &Json) -> Vec<u8> {
    let notes = json!({ "1": [], "2": [], "3": "0", "4": "0" });
    let mut pairs = value(shared).into_map().unwrap();
    pairs.push((5, value(&notes)));
    encode(&Value::Map(pairs)).unwrap().to_vec()
}

fn add_bodies(add: &mut AddVector<'_>) {
    for (name, case) in cases!("body") {
        let input = &case["input"];
        let min_reader = input["min_reader"].as_u64().unwrap();
        // For the target, all versions above 1 are the same.
        let min_reader = u8::try_from(min_reader).unwrap_or(u8::MAX);
        let cbor = plain(&input["cbor"]);
        // The target reads it as the body of another device.
        let result = if case["name"].as_str().unwrap().contains("this device") {
            Expected::Either
        } else {
            Expected::of(&case)
        };
        add("body", &name, result, &[&[min_reader], &cbor]);
    }
    for (name, case) in cases!("split") {
        let shared = body(&case["input"]["shared"]);
        add("body", &name, Expected::Accepted, &[&[1], &shared]);
    }
    for (name, case) in cases!("merge").into_iter().chain(cases!("erase")) {
        let input = &case["input"];
        let sides = match input.get("files") {
            Some(files) => files.as_array().unwrap().iter().collect(),
            None => [input.get("a"), input.get("b")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
        };
        for (at, pair) in sides.windows(2).enumerate() {
            let [a, b] = [pair[0], pair[1]].map(|side| part(&body(side)));
            let name = &format!("{name}_{at}");
            add("merge", name, Expected::Accepted, &[&a, &b]);
            // As files of the second and third device, with the sequence 9.
            let files = [&[0, 0, 1, 9][..], &a, &[2, 9], &b];
            add("round", name, Expected::Accepted, &files);
        }
    }
}

fn add_codes(add: &mut AddVector<'_>) {
    for (name, case) in cases!("kit") {
        let code = case["input"].get("code").or(case["expect"].get("code"));
        if let Some(code) = code {
            let code = code.as_str().unwrap();
            add("kit", &name, Expected::of(&case), &[code.as_bytes()]);
        }
    }
    for (name, case) in cases!("nfkc") {
        if let Some(text) = case["input"]["text"].as_str() {
            add("password", &name, Expected::of(&case), &[text.as_bytes()]);
        }
    }

    let pairing = cases!("pairing").into_iter().map(|case| (false, case));
    let update = cases!("storage-update")
        .into_iter()
        .map(|case| (true, case));
    for (is_update, (name, case)) in pairing.chain(update) {
        let start = |is_sealed| {
            let setting = HashSetting::Standard;
            let code = Code {
                is_sealed,
                is_update,
                setting,
            };
            [code.byte()]
        };
        let part = |name| case["input"].get(name).or(case["expect"].get(name));
        // The target has another password. Only codes over the limit are in parts.
        if let Some(code) = part("code").and_then(Json::as_str) {
            let name = &format!("{name}_whole");
            let parts = [&start(false)[..], code.as_bytes()];
            add("pairing", name, Expected::Refused, &parts);
        }
        if let Some(cbor) = part("cbor") {
            // Another vault is no error for the target.
            let result = if case["input"].get("unlocked_vault").is_some() {
                Expected::Accepted
            } else {
                Expected::of(&case)
            };
            let parts = [&start(true)[..], &plain(cbor)];
            add("pairing", &name, result, &parts);
        }
    }
}

fn add_site_passkeys(add: &mut AddVector<'_>) {
    for (name, case) in cases!("site-passkey") {
        let input = &case["input"];
        let prf = input["prf"].as_array().unwrap();
        let mut flags = u8::from(input["verified"] == true);
        flags |= u8::from(input["top_origin"].is_string()) << 1;
        flags |= u8::from(!prf.is_empty()) << 2;
        flags |= u8::from(prf.len() == 2) << 3;
        flags |= u8::from(input["backed_up"] == true) << 4;
        flags |= u8::from(input["open_vault_verifies"] == true) << 5;
        flags |= u8::from(input["certificate"].is_string()) << 6;
        let is_browser = input["create_hash"].is_string();
        flags |= u8::from(is_browser) << 7;
        let [create, sign_in] = if is_browser {
            ["create_hash", "sign_in_hash"]
        } else {
            ["create", "sign_in"]
        };
        let mut data = vec![flags];
        data.extend(part(&plain(&input["user_handle"])));
        data.extend(part(&plain(&input[create])));
        for value in prf {
            data.extend(part(&plain(value)));
        }
        data.extend(plain(&input[sign_in]));
        add("site_passkey", &name, Expected::Accepted, &[&data]);
    }
}
