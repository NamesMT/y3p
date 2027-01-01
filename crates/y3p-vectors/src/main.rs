//! Writes the test vectors in `vectors/`: one JSON file for each area. vectors/README.md
//! explains them.
//!
//! ```sh
//! cargo run -p y3p-vectors              # write the files
//! cargo run -p y3p-vectors -- --check   # fail if that would change one
//! ```
//!
//! Errors are what the spec says, written here by hand. Keys, slots, files and codes are put
//! together here from the parts that the spec names, and not by the functions of the core that
//! make them. What the spec has as an example must also be in its text. The results of joining
//! and merging come from the core, and so do those of a case about an open vault: `run.rs` gets
//! them, and beside each case is written by hand what the spec says about them.
//! The test in `crates/y3p-core/tests/vectors.rs` compares all of it with the core,
//! in both directions. Only `sync` is for the clients.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::panic,
    clippy::string_slice,
    clippy::unwrap_used
)]

mod body;
mod carry;
mod cases;
mod cbor;
mod clock;
mod codes;
mod comparing;
mod contents;
mod devices;
mod edit;
mod example;
mod file;
mod joining;
mod lock;
mod notation;
mod output;
mod recovery_codes;
mod rounds;
#[allow(dead_code)]
mod run;
mod site_passkeys;
mod slots;
mod sync;
mod uploads;
mod vaults;

use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use crate::cases::Cases;

/// The name of an area, and what makes its cases.
type Area = (&'static str, fn() -> Cases);

const AREAS: [Area; 29] = [
    ("cbor", cbor::cbor),
    ("nfkc", codes::nfkc),
    ("kit", codes::kit),
    ("totp", codes::totp),
    ("password-slot", slots::password),
    ("recovery-slot", slots::recovery),
    ("slots", slots::all),
    ("file", file::file),
    ("pairing", carry::pairing),
    ("storage-update", carry::storage_update),
    ("local-secret", carry::local_secret),
    ("passkey", carry::passkey),
    ("site-passkey", site_passkeys::ceremonies),
    ("body", body::body),
    ("fields", joining::fields),
    ("merge", joining::merge),
    ("erase", joining::erase),
    ("split", joining::split),
    ("clock", clock::clock),
    ("edit", edit::edit),
    ("lock", lock::lock),
    ("key-search", devices::key_search),
    ("remember", rounds::remember),
    ("round", rounds::round),
    ("restore", devices::restore),
    ("upload", uploads::upload_cases),
    ("compare", comparing::compare),
    ("copy", comparing::copy),
    ("sync", sync::sync),
];

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let check = match &args[..] {
        [] => false,
        [arg] if arg == "--check" => true,
        _ => {
            eprintln!("usage: y3p-vectors [--check]");
            return ExitCode::FAILURE;
        }
    };
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors");
    let mut wrong = vec![];
    let mut written = BTreeSet::new();
    for (area, cases) in AREAS {
        let name = format!("{area}.json");
        let path = folder.join(&name);
        let text = cases().into_text();
        if check {
            if fs::read_to_string(&path).ok().as_ref() != Some(&text) {
                wrong.push(format!("{name} would change"));
            }
        } else {
            fs::write(&path, text).unwrap();
        }
        written.insert(name);
    }
    for file in fs::read_dir(&folder).unwrap() {
        let name = file.unwrap().file_name().into_string().unwrap();
        if name != "README.md" && !written.contains(&name) {
            wrong.push(format!("{name} is not a file of an area"));
        }
    }
    for problem in &wrong {
        eprintln!("vectors: {problem}");
    }
    if wrong.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
