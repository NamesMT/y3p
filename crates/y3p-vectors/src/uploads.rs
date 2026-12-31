//! Sections 9 and 14 of merging.md, and what comes before writing a pairing code (section 4 of
//! codes.md).

use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use y3p_core::Error::{ReadOnly, StorageChanged, TooLarge};

use crate::cases::{Cases, with};
use crate::contents::{bytes, device, empty};
use crate::output::hex;
use crate::vaults::{
    digest, file, id, known_backup, made_up, note, notes_at, short, small_slots, tag, upload,
    uploaded, with_marks,
};

const AREA: &str = "upload";
const MINUTE: u64 = 60_000;

/// The saved file of device A: number 9, after number 8 was uploaded.
struct World {
    eighth: Json,
    ninth: Json,
}

fn world() -> World {
    let eighth = file("A", 8, 8, &tag(20, "A:5"), &notes_at(5, 0));
    let notes = note(notes_at(6, 0), "1", json!([upload(&eighth)]));
    let notes = note(notes, "7", uploaded(&eighth));
    let ninth = file("A", 9, 9, &tag(20, "A:6"), &notes);
    World { eighth, ninth }
}

fn marked(file: &Json, mark: &str) -> Json {
    with(file.clone(), json!({ "mark": mark }))
}

pub fn upload_cases() -> Cases {
    let mut cases = Cases::default();
    needs(&mut cases);
    before(&mut cases);
    marks(&mut cases);
    notices(&mut cases);
    pairing(&mut cases);
    cases
}

fn needs(cases: &mut Cases) {
    let World { eighth, ninth } = world();
    let mut need = |name: &str, vault: Json, time: u64, answer: Json| {
        let input = json!({ "vault": vault, "time_ms": time.to_string() });
        let name = format!("needs an upload, {name}");
        cases.runs(AREA, name, input, json!({ "/upload": answer }));
    };
    need("nothing was uploaded yet", eighth.clone(), 0, json!("now"));
    need("the contents changed", ninth.clone(), 0, json!("now"));
    need(
        "this file finished",
        marked(&ninth, "finished"),
        0,
        json!("no"),
    );
    need(
        "this file started",
        marked(&ninth, "started"),
        0,
        json!("now"),
    );
    let same = file("A", 9, 9, &eighth["shared"], &ninth["notes"]);
    need("only the notes changed", same, 0, json!("no"));
    let removed = with(ninth.clone(), json!({ "removed": true }));
    need("a removed device", removed, 0, json!("removed"));

    let long = with(eighth.clone(), json!({ "padding": 4_200_000 }));
    need("the file is over 4 MiB", long, 0, json!("too large"));

    let last = |file: &Json, repeats: u32| {
        json!({ "last_finished": {
            "content_digest": hex(&digest(file)),
            "time_ms": (100 * MINUTE).to_string(),
            "repeats": repeats,
        } })
    };
    for (repeats, minutes) in [(0, 1), (1, 2), (5, 32), (6, 60), (70, 60)] {
        let vault = with(ninth.clone(), last(&ninth, repeats));
        let end = (100 + minutes) * MINUTE;
        let after = json!({ "after": end.to_string() });
        need(
            &format!("{repeats} repeats, too early"),
            vault.clone(),
            end - 1,
            after,
        );
        need(
            &format!("{repeats} repeats, in time"),
            vault,
            end,
            json!("now"),
        );
    }
    let vault = with(ninth.clone(), last(&ninth, 3));
    let early = 100 * MINUTE - 1;
    need(
        "the clock is before the last upload",
        vault,
        early,
        json!("now"),
    );
    let vault = with(ninth, last(&eighth, 3));
    need(
        "the last one had other contents",
        vault,
        100 * MINUTE,
        json!("now"),
    );
}

fn before(cases: &mut Cases) {
    let World { eighth, ninth } = world();
    let mut check = |name: &str, stored: Json, next: &str| {
        let input = json!({ "vault": ninth, "stored": stored, "do": "check" });
        let name = format!("step 1, {name}");
        cases.runs(AREA, name, input, json!({ "/next": next }));
    };
    let raw = |hex: Json| json!({ "device_id": id("A"), "file": hex });
    let zeros = json!({ "repeat": "00", "times": 4_194_304 });
    check("there is no file", Json::Null, "continue");
    check("the last upload", eighth.clone(), "continue");
    check(
        "the saved file, which has no mark",
        ninth.clone(),
        "continue",
    );
    check(
        "a file of a copy",
        file("A", 9, 5, &empty(), &notes_at(5, 0)),
        "round",
    );
    check("damaged", raw("593350560002".into()), "continue");
    check(
        "another format version",
        raw("593350560003".into()),
        "NotRecognised",
    );
    check(
        "another object type",
        raw("59335056000202".into()),
        "NotRecognised",
    );
    let large = raw(json!(["59335056000201", zeros]));
    check("over 4 MiB", large, "NotRecognised");
    let large = raw(json!(["00000000000000", zeros]));
    check("over 4 MiB, another file", large, "continue");
    let large = raw(json!(["59335056000301", zeros]));
    check("over 4 MiB, another format version", large, "NotRecognised");
    let newer = with(eighth, json!({ "min_reader": 2 }));
    check("for a newer version", newer, "NeedsNewerVersion");
}

fn marks(cases: &mut Cases) {
    let World { eighth, ninth } = world();
    let both = json!([upload(&eighth), upload(&ninth)]);
    let input =
        |vault: &Json, action: &str| json!({ "vault": vault, "do": action, "time_ms": "5000" });
    let started = json!({
        "/mark": "started",
        "/notes/1": both,
        "/notes/7": uploaded(&eighth),
        "/last_finished": null,
    });
    cases.runs(
        AREA,
        "step 2, started",
        input(&ninth, "start"),
        started.clone(),
    );
    let finished = |repeats: u32| {
        json!({
            "/mark": "finished",
            "/notes/1": both,
            "/notes/7": uploaded(&ninth),
            "/last_finished": {
                "content_digest": hex(&digest(&ninth)),
                "time_ms": "5000",
                "repeats": repeats,
            },
        })
    };
    cases.runs(
        AREA,
        "step 4, finished",
        input(&ninth, "finish"),
        finished(0),
    );
    let last = |file: &Json| {
        let last = json!({ "content_digest": hex(&digest(file)), "time_ms": "9", "repeats": 4 });
        with(ninth.clone(), json!({ "last_finished": last }))
    };
    let name = "step 4, the same contents again";
    cases.runs(AREA, name, input(&last(&ninth), "finish"), finished(5));
    let name = "step 4, other contents: the repeats begin again";
    cases.runs(AREA, name, input(&last(&eighth), "finish"), finished(0));
    let removed = with(ninth.clone(), json!({ "removed": true }));
    let name = "step 2, a removed device stops";
    let hand = json!({ "/upload": "removed" });
    cases.runs(AREA, name, input(&removed, "start"), hand);

    let name = "export, a file without a mark counts as started";
    cases.runs(AREA, name, input(&ninth, "export"), started);
    let name = "export, finished stays";
    let hand = json!({ "/mark": "finished", "/notes": null });
    cases.runs(
        AREA,
        name,
        input(&marked(&ninth, "finished"), "export"),
        hand,
    );
    let name = "export, also on a removed device";
    let hand = json!({ "/mark": "started", "/notes/1": both });
    cases.runs(AREA, name, input(&removed, "export"), hand);
}

fn notices(cases: &mut Cases) {
    let World { ninth, .. } = world();
    let input =
        |vault: &Json, action: &str| json!({ "vault": vault, "do": action, "time_ms": "5000" });
    for (action, kind) in [("moved", "1"), ("fresh keys", "2")] {
        let hand = json!({ "/notice/6": [kind, "5000"], "/next/6": null });
        let name = format!("merging.md 14: the notice, {action}");
        cases.runs(AREA, name, input(&ninth, action), hand);
    }
    let removed = with(ninth.clone(), json!({ "removed": true }));
    let name = "merging.md 14: the notice of a removed device";
    cases.stops(AREA, name, input(&removed, "moved"), ReadOnly);

    // The file with the notice is the saved one.
    let notes = note(notes_at(6, 0), "6", json!(["1", "900"]));
    let left = file("A", 10, 3, &tag(20, "A:6"), &notes);
    let name = "merging.md 14: the notice is started";
    let hand = json!({ "/mark": "started", "/notes/1": [upload(&left)], "/notes/6": null });
    cases.runs(AREA, name, input(&left, "start"), hand);
    let name = "merging.md 14: the notice is never finished";
    let hand = json!({ "/mark": "started", "/notes/7": null, "/last_finished": null });
    cases.runs(AREA, name, input(&left, "finish"), hand);
}

fn pairing(cases: &mut Cases) {
    let World { eighth, ninth } = world();
    let input =
        |vault: &Json, stored: &Json| json!({ "vault": vault, "stored": stored, "do": "pairing" });
    let slots = hex(&Sha256::digest(small_slots()));
    let own = |file: &Json| {
        json!([
            id("A"),
            file["sequence"],
            short(file).as_str().unwrap()[2..]
        ])
    };
    let done = marked(&ninth, "finished");
    let name = "pairing code, only this device";
    let hand = json!({ "/slots_fingerprint": slots, "/known": [own(&ninth)] });
    cases.runs(AREA, name, input(&done, &ninth), hand);
    let name = "pairing code, storage has an older upload";
    cases.stops(AREA, name, input(&done, &eighth), StorageChanged);
    let name = "pairing code, storage has another file";
    let other = file("A", 9, 5, &empty(), &notes_at(5, 0));
    cases.stops(AREA, name, input(&done, &other), StorageChanged);

    // B has two records, C only a backup, and D was removed.
    let c = file("C", 3, 3, &empty(), &notes_at(5, 0));
    let of = |name: &str, sequence: u64, byte: u8| {
        json!([device(name), sequence.to_string(), bytes(byte, 8), "0", []])
    };
    let records = json!([
        of("B", 7, 1),
        of("B", 5, 2),
        known_backup(&c),
        of("D", 2, 4)
    ]);
    let shared = with_marks(&empty(), &[("D", 2, 50)]);
    let vault = file("A", 9, 9, &shared, &note(notes_at(6, 0), "2", records));
    let name = "pairing code, the newest known file of each device that was not removed";
    let hand = json!({ "/known": [own(&vault), [id("B"), "7", "01".repeat(8)]] });
    cases.runs(AREA, name, input(&marked(&vault, "finished"), &vault), hand);
    // The upload in notes 7 is not the last one in notes 1: that was only exported.
    let mut notes = note(
        notes_at(6, 0),
        "1",
        json!([upload(&eighth), made_up(9, 1, 6)]),
    );
    notes["7"] = uploaded(&eighth);
    let vault = file("A", 10, 9, &eighth["shared"], &notes);
    let name = "pairing code, a later file was only exported";
    cases.runs(
        AREA,
        name,
        input(&vault, &eighth),
        json!({ "/known": [own(&eighth)] }),
    );
    let long = with(ninth.clone(), json!({ "padding": 4_200_000 }));
    let name = "pairing code, the saved file is over 4 MiB";
    cases.stops(AREA, name, input(&long, &eighth), TooLarge);
}
