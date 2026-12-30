//! Section 2 of merging.md: ticks, dates and the clock. And what a device does when it opens
//! its saved file (section 7).

use serde_json::{Value as Json, json};
use y3p_core::Error::ClockExhausted;

use crate::cases::{Cases, with};
use crate::contents::{
    bytes, empty, entry, history, items, list, record, set, single, text, trashed,
};
use crate::vaults::{
    empty_kit, file, known, made_up, note, notes_at, password_slot, upload, uploaded, with_slots,
};

const AREA: &str = "clock";
const DAY: u64 = 86_400_000;
const MAX_TICK: u64 = (1 << 63) - 1;

pub fn clock() -> Cases {
    let mut cases = Cases::default();
    next_ticks(&mut cases);
    checks(&mut cases);
    raising(&mut cases);
    opening(&mut cases);
    cases
}

fn next_ticks(cases: &mut Cases) {
    let mut next = |name: &str, last: u64, time: u64, wrong: bool, tick: u64| {
        let mut input = json!({ "last_tick": last.to_string(), "time_ms": time.to_string() });
        if wrong {
            input["clock_wrong"] = true.into();
        }
        let name = format!("next tick, {name}");
        if tick == 0 {
            cases.stops(AREA, name, input, ClockExhausted);
        } else {
            cases.runs(AREA, name, input, json!({ "/tick": tick.to_string() }));
        }
    };
    let spec = 65_536_007;
    next(
        "merging.md 2: the last tick is ahead",
        spec,
        1000,
        false,
        65_536_008,
    );
    next(
        "merging.md 2: the clock is ahead",
        spec,
        2000,
        false,
        131_072_000,
    );
    next("both are equal", 65_535_999, 1000, false, 65_536_000);
    next(
        "the clock is the last tick",
        65_536_000,
        1000,
        false,
        65_536_001,
    );
    next("the clock looks wrong", 5, 1000, true, 6);
    next("a new vault in 1970", 0, 0, false, 1);
    let last_ms = (1 << 47) - 1;
    next("the last millisecond", 5, last_ms, false, last_ms * 65_536);
    next("the clock is 2^47 ms", 5, 1 << 47, false, 0);
    next("the clock is 2^64 - 1 ms", 5, u64::MAX, false, 0);
    next("the clock is 2^47 ms and looks wrong", 5, 1 << 47, true, 6);
    next("the greatest one", MAX_TICK - 1, 1000, false, MAX_TICK);
    next("none is left", MAX_TICK, 1000, false, 0);
    next(
        "none is left and the clock looks wrong",
        MAX_TICK,
        1000,
        true,
        0,
    );
}

fn checks(cases: &mut Cases) {
    const NOW: u64 = 1_798_761_600_000;
    let mut check = |name: &str, more: Json, dates: &[u64], wrong: bool| {
        let dates: Json = dates.iter().map(u64::to_string).collect();
        let input = json!({ "time_ms": NOW.to_string(), "latest_dates": dates });
        let name = format!("looks wrong, {name}");
        cases.runs(
            AREA,
            name,
            with(input, more),
            json!({ "/clock_wrong": wrong }),
        );
    };
    let storage = |time: u64| json!({ "storage_ms": time.to_string() });
    let right = |time: u64, passed: u64| json!({ "last_right": { "time_ms": time.to_string(), "passed_ms": passed.to_string() } });
    check("nothing is known", json!({}), &[], false);
    check(
        "1: storage is 24 hours ahead",
        storage(NOW + DAY),
        &[],
        false,
    );
    check(
        "1: storage is further ahead",
        storage(NOW + DAY + 1),
        &[],
        true,
    );
    check(
        "1: storage is 24 hours behind",
        storage(NOW - DAY),
        &[],
        false,
    );
    check(
        "1: storage is further behind",
        storage(NOW - DAY - 1),
        &[],
        true,
    );
    check(
        "2: the time that passed",
        right(NOW - 3 * DAY, 3 * DAY),
        &[],
        false,
    );
    check(
        "2: 24 hours too many",
        right(NOW - 3 * DAY, 2 * DAY),
        &[],
        false,
    );
    check(
        "2: jumped ahead",
        right(NOW - 3 * DAY, 2 * DAY - 1),
        &[],
        true,
    );
    check("2: 24 hours too few", right(NOW, DAY), &[], false);
    check("2: jumped back", right(NOW, DAY + 1), &[], true);
    check(
        "3: 24 hours behind another device",
        json!({}),
        &[5, NOW + DAY],
        false,
    );
    check("3: further behind", json!({}), &[NOW + DAY + 1, 5], true);
    check(
        "3: far ahead of all devices is right",
        json!({}),
        &[5],
        false,
    );
    check(
        "3: a date too far ahead of storage is left out",
        storage(NOW),
        &[NOW + DAY + 1],
        false,
    );
    check(
        "3: one that is 24 hours ahead of storage counts",
        storage(NOW + 1),
        &[NOW + DAY + 1],
        true,
    );
    check(
        "3: the greatest date there is",
        json!({}),
        &[u64::MAX],
        true,
    );
}

/// Opens a saved vault while the clock is far behind everything in it.
fn raising(cases: &mut Cases) {
    let mut raise = |name: &str, last: u64, shared: &Json, slots: [Vec<u8>; 2], tick: &str| {
        let vault = with_slots(file("B", 1, 1, shared, &notes_at(last, 0)), &slots);
        let input = json!({ "vault": vault });
        let name = format!("raising the clock, {name}");
        cases.runs(AREA, name, input, json!({ "/notes/3": tick }));
    };
    let slots = |password, kit| [password_slot("B", password, 0), empty_kit("A", kit)];
    let none = || slots(1, 1);
    raise(
        "nothing is higher than notes 3",
        40,
        &empty(),
        slots(31, 39),
        "40",
    );
    raise("password slot", 30, &empty(), slots(31, 1), "31");
    raise("recovery slot", 30, &empty(), slots(1, 32), "32");
    let id = bytes(1, 16);
    let with_fields = |fields: Json, included: &str| {
        set(&empty(), "/3/0", json!([id, entry(2, included, fields)]))
    };
    let setting = |field: Json| set(&empty(), "/1/20", field);
    for (name, shared) in [
        (
            "erased list",
            set(&empty(), "/4/0", json!([id, list("A:38")])),
        ),
        ("included list", with_fields(json!({}), "A:38")),
        (
            "trash list",
            set(
                &empty(),
                "/3/0",
                json!([id, trashed(entry(2, "A:2", json!({})), 9, "C:38")]),
            ),
        ),
        (
            "single in an unknown setting",
            setting(single("A:38", text("x"))),
        ),
        ("version", setting(history("", [("A:38", text("x"), "")]))),
        (
            "seen list",
            setting(history("", [("A:3", text("x"), "B:38")])),
        ),
        ("cleared list", setting(history("A:38", []))),
        ("item", setting(items([(text("x"), "A:38", Json::Null)]))),
        (
            "device record",
            set(
                &empty(),
                "/2/0",
                json!([bytes(1, 8), record([(1, single("A:38", text("x")))])]),
            ),
        ),
        (
            "unknown collection",
            set(
                &empty(),
                "/16",
                json!([[bytes(1, 1), record([(1, single("A:38", text("x")))])]]),
            ),
        ),
    ] {
        raise(name, 30, &shared, none(), "38");
    }
    let key = json!([bytes(1, 16), bytes(2, 8), "38"]);
    let no_ticks = setting(items([(key, "A:3", json!(["38", bytes(1, 8)]))]));
    let name = "numbers inside a key and a value are no ticks";
    raise(name, 30, &no_ticks, none(), "30");
    let mark = json!(["2", ["38", bytes(1, 8), "99"]]);
    let marked = set(&empty(), "/2/0", json!([bytes(1, 8), { "4": mark }]));
    raise("a mark has no tick", 30, &marked, none(), "30");
}

fn opening(cases: &mut Cases) {
    let plain = notes_at(30, 500);
    let saved = file("A", 7, 1, &empty(), &plain);
    let open = |vault: &Json, time: &str| json!({ "vault": vault, "time_ms": time });
    let marked = |file: &Json, mark: &str| with(file.clone(), json!({ "mark": mark }));
    let one = json!([upload(&saved)]);

    let name = "opening, no mark";
    let hand = json!({ "/notes/1": [], "/notes/7": null, "/notes/4": "1000" });
    cases.runs(AREA, name, open(&saved, "1000"), hand);
    let name = "opening, marked as started";
    let hand = json!({ "/notes/1": one, "/notes/7": null });
    cases.runs(AREA, name, open(&marked(&saved, "started"), "1000"), hand);
    let name = "opening, marked as finished";
    let hand = json!({ "/notes/1": one, "/notes/7": uploaded(&saved) });
    cases.runs(AREA, name, open(&marked(&saved, "finished"), "1000"), hand);

    // The one before it finished, and this one did not: the example at the end of section 9.
    let sixth = file("A", 6, 2, &crate::vaults::tag(20, "A:3"), &plain);
    let notes = note(plain.clone(), "1", json!([upload(&sixth)]));
    let seventh = file("A", 7, 1, &empty(), &note(notes, "7", uploaded(&sixth)));
    let name = "merging.md 9: file 7 was started and did not finish";
    let hand = json!({
        "/notes/1": [upload(&sixth), upload(&seventh)],
        "/notes/7": uploaded(&sixth),
    });
    cases.runs(AREA, name, open(&marked(&seventh, "started"), "1000"), hand);

    let many: Vec<_> = (1..=1000).map(|n| made_up(n, 9, n)).collect();
    let many: Vec<_> = many
        .into_iter()
        .zip(1_u64..)
        .map(|(mut upload, n)| {
            upload[1] = format!("h:{n:016x}").into();
            upload
        })
        .collect();
    let full = file(
        "A",
        1001,
        1,
        &empty(),
        &note(notes_at(1000, 0), "1", many.into()),
    );
    let result = cases.runs(
        AREA,
        "opening, the first of 1,000 uploads goes",
        open(&marked(&full, "started"), "0"),
        json!({ "/notes/1/0/0": "2", "/notes/1/999": upload(&full), "/notes/1/1000": null }),
    );
    assert_eq!(result["notes"]["1"].as_array().unwrap().len(), 1000);

    let name = "opening, the clock is behind the latest date";
    let hand = json!({ "/notes/4": "500", "/clock_wrong": false });
    cases.runs(AREA, name, open(&saved, "400"), hand);
    let other = file("B", 1, 3, &empty(), &notes_at(5, DAY + 401));
    let notes = note(plain, "2", json!([known(&other)]));
    let behind = file("A", 7, 1, &empty(), &notes);
    let name = "opening, another device is far ahead: notes 4 stays";
    let hand = json!({ "/notes/4": "500", "/clock_wrong": true });
    cases.runs(AREA, name, open(&behind, "400"), hand);
}
