//! Sections 12 and 13 of merging.md: comparing with another copy, bringing values back, what a
//! backup lacks, and copying entries to another vault.

use serde_json::{Value as Json, json};
use y3p_core::Error::{
    self, ClockExhausted, InvalidValue, Locked, NeedsNewerVersion, NotAllowedForType, NotFound,
    ReadOnly, TooLarge,
};

use crate::cases::{Cases, with};
use crate::contents::{
    bytes, device, empty, entry, history, items, list, mark, record, set, shared, single, stamp,
    text, trashed,
};
use crate::example::lock_key;
use crate::lock::{OTHER_LOCK_KEY, OTHER_VAULT, locked, sealed, sealed_in, sealed_there};
use crate::output::hex;
use crate::vaults::{file, notes_at, plain};

const COMPARE: &str = "compare";
const COPY: &str = "copy";
const MAX_TICK: u64 = (1 << 63) - 1;

fn e() -> Json {
    bytes(0x0e, 16)
}

/// The vault of device N. The clock looks wrong, so each new tick is one more than the last.
fn here(shared: &Json, last: u64) -> Json {
    json!({ "vault": file("N", 4, 1, shared, &notes_at(last, 0)), "clock_wrong": true })
}

/// Another copy of the same vault, by device D.
fn copy_of(shared: &Json) -> Json {
    json!({ "copy": file("D", 3, 2, shared, &notes_at(1, 0)) })
}

/// The open vault from which this one was made, with other keys.
fn old_vault(shared: &Json) -> Json {
    let copy = file("D", 3, 2, shared, &notes_at(1, 0));
    json!({ "copy": with(copy, json!({ "vault_id": hex(&[9; 16]) })) })
}

fn only(entry: Json) -> Json {
    shared([(&e(), entry)], [])
}

/// An entry with a password.
fn password(included: &str, field: Json) -> Json {
    entry(2, included, record([(7, field)]))
}

fn whole() -> Json {
    json!({ "picks": [{ "id": plain(&e()) }] })
}

fn pick(fields: Json) -> Json {
    json!({ "picks": [{ "id": plain(&e()), "fields": fields }] })
}

/// 11 versions that nothing replaced, and a newer one of B that the first of them names as seen.
fn current_is_replaced(device: &str) -> Json {
    let row = |tick: u64| {
        let seen = if tick == 1 { "B:20" } else { "" };
        json!([
            stamp(&format!("{device}:{tick}")),
            text(&tick.to_string()),
            list(seen)
        ])
    };
    let mut rows: Vec<_> = (1..=11).map(row).collect();
    rows.push(json!([stamp("B:20"), "t:now", []]));
    let mut included = [format!("{device}:11"), "B:20".to_owned()];
    included.sort();
    password(&included.join(" "), json!(["1", [], rows]))
}

pub fn compare() -> Cases {
    let mut cases = Cases::default();
    finding(&mut cases);
    unknown_outside_entries(&mut cases);
    differences(&mut cases);
    bringing_back(&mut cases);
    refusing(&mut cases);
    other_keys(&mut cases);
    backups(&mut cases);
    comparing_locked(&mut cases);
    bringing_back_locked(&mut cases);
    comparing_later_secrets(&mut cases);
    crate::site_passkeys::comparing(&mut cases);
    crate::recovery_codes::comparing(&mut cases);
    cases
}

/// An entry with these versions of a password, locked by `A:7`.
fn locked_with<const N: usize>(included: &str, versions: [(&str, Json, &str); N]) -> Json {
    let fields = [(7, history("", versions)), (16, locked("A:7"))];
    entry(2, included, record(fields))
}

/// The nonces that a case seals with, each of one byte.
fn sealing(nonces: &[u8]) -> Json {
    let nonces = nonces.iter().map(|nonce| hex(&[*nonce; 24]));
    json!({ "nonces": nonces.collect::<Json>() })
}

/// Section 6 of lock.md.
fn comparing_locked(cases: &mut Cases) {
    let key = json!({ "lock_key": hex(&lock_key()) });
    let both = json!({ "lock_key": hex(&lock_key()), "copy_lock_key": hex(&lock_key()) });
    let value = "/shared/3/0/1/3/7/2";
    let mine = || only(locked_with("A:7", [("A:5", sealed(7, 1, &text("x")), "")]));
    let before = |value: &str| only(password("A:5", history("", [("A:5", text(value), "")])));

    let input = with(here(&mine(), 90), copy_of(&before("x")));
    let name = "locked here, and the same value in a copy from before";
    let hand = json!({ "/differences": [] });
    cases.runs(
        COMPARE,
        name,
        with(input.clone(), key.clone()),
        hand.clone(),
    );
    cases.stops(COMPARE, "locked here, without the key", input, Locked);
    let input = with(here(&before("x"), 90), copy_of(&mine()));
    let name = "locked in the copy, without its key";
    cases.stops(COMPARE, name, with(input.clone(), key.clone()), Locked);
    let name = "locked in the copy, with the same value: the lock is no difference";
    cases.runs(COMPARE, name, with(input, both.clone()), hand);

    let input = || with(here(&mine(), 90), copy_of(&before("y")));
    let name = "locked here: another value is sealed at the end";
    let hand = json!({
        (format!("{value}/0")): [stamp("A:5"), sealed(7, 1, &text("x")), []],
        (format!("{value}/1/0")): stamp("N:91"),
        (format!("{value}/1/1")): sealed(7, 2, &text("y")),
        "/notes/3": "91",
    });
    let picked = with(with(input(), whole()), with(key.clone(), sealing(&[2])));
    cases.runs(COMPARE, name, picked, hand);

    let by_value = [("A:5", sealed(7, 1, &text("x")), "")];
    let fields = record([(7, history("", by_value)), (16, single("A:7", "0".into()))]);
    let by_value = only(entry(2, "A:7", fields));
    let input = with(with(here(&by_value, 90), copy_of(&before("y"))), whole());
    let name = "locked here only by its value: field 16 stays";
    let hand = json!({
        (format!("{value}/1/1")): sealed(7, 2, &text("y")),
        "/shared/3/0/1/3/16": single("A:7", "0".into()),
        "/notes/3": "91",
    });
    let keys = with(key.clone(), sealing(&[2]));
    cases.runs(COMPARE, name, with(input, keys), hand);

    // It was locked when the copy was made.
    let theirs = only(locked_with("A:7", [("A:5", sealed(7, 1, &text("y")), "")]));
    let input = with(with(here(&before("x"), 90), copy_of(&theirs)), whole());
    let name = "locked only in the copy: the entry is locked, and all of it sealed";
    let hand = json!({
        (format!("{value}/0/1")): sealed(7, 2, &text("x")),
        (format!("{value}/1/1")): sealed(7, 3, &text("y")),
        "/shared/3/0/1/3/16": locked("N:92"),
        "/notes/3": "92",
    });
    let keys = with(both.clone(), sealing(&[2, 3]));
    cases.runs(COMPARE, name, with(input.clone(), keys), hand);
    let name = "locked only in the copy: the key of the vault is needed too";
    let only_there = json!({ "copy_lock_key": hex(&lock_key()) });
    cases.stops(COMPARE, name, with(input, only_there), Locked);

    // The lock was taken off, or somebody put a plain value on top.
    let versions = [
        ("A:5", sealed(7, 1, &text("x")), ""),
        ("A:6", text("y"), "A:5"),
    ];
    let fields = record([(7, history("", versions)), (16, single("A:7", "0".into()))]);
    let theirs = only(entry(2, "A:7", fields));
    let input = with(with(here(&empty(), 90), copy_of(&theirs)), whole());
    let name = "a sealed earlier version under a plain one in the copy: all of it is sealed";
    let hand = json!({
        (format!("{value}/0/1")): sealed(7, 2, &text("x")),
        (format!("{value}/1/1")): sealed(7, 3, &text("y")),
        "/shared/3/0/1/3/16/2": "1",
    });
    let keys = with(both.clone(), sealing(&[2, 3]));
    cases.runs(COMPARE, name, with(input, keys), hand);

    let damaged = only(locked_with("A:7", [("A:5", bytes(1, 104), "")]));
    let input = with(here(&mine(), 90), copy_of(&damaged));
    let name = "a sealed value that does not open is a difference, and cannot be taken";
    let hand = json!({ "/differences/0/can_take": false });
    cases.runs(COMPARE, name, with(input.clone(), both.clone()), hand);
    let name = "check 3: a sealed value that does not open";
    let input = with(with(input, whole()), both.clone());
    cases.stops(COMPARE, name, input, NotAllowedForType);
    let input = with(here(&damaged, 90), copy_of(&damaged));
    let name = "a sealed value that does not open equals the same bytes";
    cases.runs(
        COMPARE,
        name,
        with(input, both),
        json!({ "/differences": [] }),
    );

    let there = sealed_there(&[0x0e; 16], 7, 1, &text("y"));
    let there = only(locked_with("A:7", [("A:5", there, "")]));
    let keys = json!({ "lock_key": hex(&lock_key()), "copy_lock_key": hex(&OTHER_LOCK_KEY) });
    let input = with(with(here(&mine(), 90), old_vault(&there)), whole());
    let name = "merging.md 14: a locked entry of the old vault, which has another lock key";
    let hand = json!({ (format!("{value}/1/1")): sealed(7, 2, &text("y")) });
    cases.runs(COMPARE, name, with(input, with(keys, sealing(&[2]))), hand);
}

/// Two picks, and the order of the checks (lock.md, section 6).
fn bringing_back_locked(cases: &mut Cases) {
    let both = json!({ "lock_key": hex(&lock_key()), "copy_lock_key": hex(&lock_key()) });
    let there = json!({ "copy_lock_key": hex(&lock_key()) });
    let (first, second) = (bytes(1, 16), bytes(2, 16));
    let one = |value: &str| password("A:5", history("", [("A:5", text(value), "")]));
    let mine = shared([(&first, one("x")), (&second, one("x"))], []);
    let theirs = |id: u8| {
        let value = sealed_in(&[id; 16], 7, 1, &text("y"));
        locked_with("A:7", [("A:5", value, "")])
    };
    let theirs = shared([(&first, theirs(1)), (&second, theirs(2))], []);
    let picks = json!({ "picks": [{ "id": plain(&first) }, { "id": plain(&second) }] });
    let input = |last| with(with(here(&mine, last), copy_of(&theirs)), picks.clone());
    let fields = |id: u8, nonce: u8, at: [&str; 2]| {
        let sealed = |nonce, value: &str| sealed_in(&[id; 16], 7, nonce, &text(value));
        let versions = [
            ("A:5", sealed(nonce, "x"), ""),
            (at[0], sealed(nonce + 1, "y"), "A:5"),
        ];
        record([(7, history("", versions)), (16, locked(at[1]))])
    };
    let name = "two entries that are locked only in the copy: one is done before the next";
    let hand = json!({
        "/shared/3/0/1/3": fields(1, 2, ["N:91", "N:92"]),
        "/shared/3/1/1/3": fields(2, 4, ["N:93", "N:94"]),
        "/notes/3": "94",
    });
    let keys = with(both, sealing(&[2, 3, 4, 5]));
    cases.runs(COMPARE, name, with(input(90), keys), hand);
    let name = "the key of the vault is missing, before check 7";
    let without = with(input(MAX_TICK), there.clone());
    cases.stops(COMPARE, name, without, Locked);

    let row = |tick: u64| {
        let nonce = u8::try_from(tick).unwrap();
        let value = sealed(7, nonce, &text(&tick.to_string()));
        json!([stamp(&format!("A:{tick}")), value, []])
    };
    let rows: Vec<_> = (1..=11).map(row).collect();
    let fields = record([(7, json!(["1", [], rows])), (16, locked("A:12"))]);
    let copy = copy_of(&only(entry(2, "A:12", fields)));
    let input = with(with(here(&only(one("x")), 90), copy), whole());
    let name = "the key of the vault is missing, after check 6";
    cases.stops(COMPARE, name, with(input, there), TooLarge);
}

/// The secrets of later versions, fields 19 to 255 (format.md, section 8).
fn comparing_later_secrets(cases: &mut Cases) {
    let both = json!({ "lock_key": hex(&lock_key()), "copy_lock_key": hex(&lock_key()) });
    let of = |field: Json| entry(2, "A:9", record([(19, field)]));
    let one = |value: Json| history("", [("A:5", value, "")]);
    let x = |nonce| one(sealed(19, nonce, &text("x")));
    let same = || json!({ "/differences": [] });
    let listed = || {
        json!({
            "/differences/0/id": plain(&e()),
            "/differences/0/can_take": false,
            "/differences/0/fields": [],
        })
    };
    let compare = |mine: Json, theirs: Json| with(here(&only(mine), 90), copy_of(&only(theirs)));

    for (name, mine, theirs, hand) in [
        ("the same value in other bytes", x(1), x(2), same()),
        (
            "sealed here, and the same value plain",
            x(1),
            one(text("x")),
            same(),
        ),
        (
            "another value",
            x(1),
            one(sealed(19, 2, &text("y"))),
            listed(),
        ),
        (
            "a value that does not open",
            x(1),
            one(bytes(1, 104)),
            listed(),
        ),
        (
            "the same that does not open",
            one(bytes(1, 104)),
            one(bytes(1, 104)),
            same(),
        ),
        (
            "null in place of empty text",
            one(text("")),
            one(Json::Null),
            listed(),
        ),
        (
            "null on both sides",
            one(Json::Null),
            one(Json::Null),
            same(),
        ),
        (
            "empty text in place of null",
            one(Json::Null),
            one(text("")),
            same(),
        ),
        (
            "sealed null and plain null",
            one(sealed(19, 1, &Json::Null)),
            one(Json::Null),
            same(),
        ),
    ] {
        let input = with(compare(of(mine), of(theirs)), both.clone());
        cases.runs(COMPARE, format!("unknown secret: {name}"), input, hand);
    }
    let name = "unknown secret: sealed only in the copy, without its key";
    cases.stops(COMPARE, name, compare(of(one(text("x"))), of(x(1))), Locked);
    let name = "check 3: another value in an unknown secret";
    let input = compare(of(x(1)), of(one(text("y"))));
    let input = with(with(input, whole()), both.clone());
    cases.stops(COMPARE, name, input, NotAllowedForType);

    // Section 12, "Which entries are listed", the last row.
    let replaced = history("", [("A:5", text("x"), ""), ("A:6", text("y"), "A:5")]);
    let none = || entry(2, "A:9", json!({}));
    let numbered = |number, field| entry(2, "A:9", record([(number, field)]));
    let as_single = || single("A:5", text("x"));
    for (name, mine, theirs, hand) in [
        ("missing here", none(), of(one(text("x"))), listed()),
        (
            "null, and missing here",
            none(),
            of(one(Json::Null)),
            listed(),
        ),
        (
            "no history here",
            of(as_single()),
            of(one(text("x"))),
            listed(),
        ),
        ("empty text", none(), of(one(text(""))), same()),
        (
            "an earlier version here",
            of(replaced),
            of(one(text("x"))),
            same(),
        ),
        ("a single value 19", none(), of(as_single()), same()),
        ("history 256", none(), numbered(256, one(text("x"))), same()),
    ] {
        let input = compare(mine, trashed(theirs, 9, "A:9"));
        let name = format!("in the trash of the copy, unknown secret: {name}");
        cases.runs(COMPARE, name, input, hand);
    }
}

/// Section 7 of lock.md: from the vault 0909… with a lock key of its own.
fn copying_locked(cases: &mut Cases) {
    let first = bytes(1, 16);
    let source = |entry: Json| {
        let source = file("A", 3, 2, &shared([(&first, entry)], []), &notes_at(9, 0));
        with(
            here(&empty(), 90),
            json!({
                "source": with(source, json!({ "vault_id": hex(&OTHER_VAULT) })),
                "new_ids": [hex(&[0xc1; 16])],
            }),
        )
    };
    let there = |nonce, value: &str| sealed_there(&[1; 16], 7, nonce, &text(value));
    let from = json!({ "source_lock_key": hex(&OTHER_LOCK_KEY) });
    let to = json!({ "lock_key": hex(&lock_key()) });
    let both = with(from.clone(), to.clone());
    let versions = [("A:5", there(1, "x"), ""), ("A:6", there(2, "y"), "A:5")];
    let entry_ = locked_with("A:7", versions);
    let sealed_here = |nonce, value: &str| sealed_in(&[0xc1; 16], 7, nonce, &text(value));
    let hand = json!({
        "/shared/3/0/1/3/7": history(
            "",
            [("N:91", sealed_here(3, "x"), ""), ("N:92", sealed_here(4, "y"), "N:91")],
        ),
        "/shared/3/0/1/3/16": locked("N:93"),
        "/left": [],
    });
    let name = "a locked entry is locked in the target, with the lock key of that";
    let input = with(source(entry_.clone()), with(both.clone(), sealing(&[3, 4])));
    cases.runs(COPY, name, input, hand);
    let name = "a locked entry without the key of the source";
    cases.stops(COPY, name, with(source(entry_.clone()), to), Locked);
    let name = "a locked entry without the key of the target";
    cases.stops(COPY, name, with(source(entry_), from.clone()), Locked);

    let opened = [("A:5", there(1, "x"), ""), ("A:6", text("y"), "A:5")];
    let fields = record([(7, history("", opened)), (16, single("A:7", "0".into()))]);
    let input = source(entry(2, "A:7", fields));
    let name = "a sealed earlier version under a plain one: all is sealed in the target";
    let hand = json!({
        "/shared/3/0/1/3/7": history(
            "",
            [("N:91", sealed_here(3, "x"), ""), ("N:92", sealed_here(4, "y"), "N:91")],
        ),
        "/shared/3/0/1/3/16": locked("N:93"),
    });
    let keys = with(both.clone(), sealing(&[3, 4]));
    cases.runs(COPY, name, with(input.clone(), keys), hand);
    let name = "a sealed earlier version under a plain one, without the key of the target";
    cases.stops(COPY, name, with(input, from), Locked);

    let damaged = locked_with("A:7", [("A:5", bytes(1, 104), "")]);
    let mut input = with(source(damaged), both);
    input["new_ids"] = json!([]);
    let hand = json!({ "/copied": [], "/left": ["01".repeat(16)], "/shared": null });
    let name = "left out, a sealed value that does not open";
    cases.runs(COPY, name, input, hand.clone());

    let later = sealed_there(&[1; 16], 19, 1, &text("x"));
    let later = record([(19, history("", [("A:5", later, "")]))]);
    let mut input = source(entry(2, "A:7", later));
    input["new_ids"] = json!([]);
    let name = "left out, a locked entry with an unknown secret: no key is needed";
    cases.runs(COPY, name, input, hand);
}

fn finding(cases: &mut Cases) {
    let e = e();
    let named = |name: &str| entry(2, "A:5", record([(1, single("A:5", text(name)))]));
    let erased = shared([], [(&e, "A:5")]);
    let back = shared([(&e, named("y"))], [(&e, "A:4")]);
    for (name, mine, here_) in [
        ("live", only(named("y")), "live"),
        ("in the trash", only(trashed(named("y"), 9, "A:5")), "trash"),
        ("missing", empty(), "missing"),
        ("erased", erased, "erased"),
        ("erased and still there", back, "live"),
    ] {
        let input = with(here(&mine, 90), copy_of(&only(named("x"))));
        let hand = json!({ "/differences/0/here": here_, "/differences/1": null });
        cases.runs(COMPARE, format!("here, {name}"), input, hand);
    }
}

/// What a client says nothing about, unless it asks: format.md, section 10.
fn unknown_outside_entries(cases: &mut Cases) {
    let with_device = |fields: Json| set(&empty(), "/2/0", json!([device("C"), fields]));
    let removal = || mark(json!(["1", bytes(1, 8), "5"]));
    for (what, contents, is_unknown) in [
        ("nothing", empty(), false),
        (
            "a vault name",
            set(&empty(), "/1/1", single("A:1", text("x"))),
            false,
        ),
        ("kits", set(&empty(), "/1/3", items([])), false),
        ("settings field 2", set(&empty(), "/1/2", items([])), true),
        ("settings field 4", set(&empty(), "/1/4", removal()), true),
        (
            "a removed device",
            with_device(record([(4, removal())])),
            false,
        ),
        (
            "device field 5",
            with_device(record([(5, removal())])),
            true,
        ),
        (
            "an unknown collection, which is empty",
            set(&empty(), "/16", json!([])),
            false,
        ),
        (
            "a record in collection 16",
            set(&empty(), "/16", json!([[bytes(1, 1), {}]])),
            true,
        ),
        (
            "an unknown field of an entry",
            only(entry(2, "A:1", record([(11, removal())]))),
            false,
        ),
    ] {
        let input = with(here(&empty(), 90), copy_of(&contents));
        let hand = if is_unknown {
            json!(["copy"])
        } else {
            Json::Null
        };
        let name = format!("unknown outside of entries, in the copy: {what}");
        cases.runs(COMPARE, name, input, json!({ "/unknown_in": hand }));
        let input = with(here(&contents, 90), copy_of(&empty()));
        let hand = if is_unknown {
            json!(["vault"])
        } else {
            Json::Null
        };
        let name = format!("unknown outside of entries, in the vault: {what}");
        cases.runs(COMPARE, name, input, json!({ "/unknown_in": hand }));
    }
    let mut newer = with(here(&empty(), 90), copy_of(&empty()));
    newer["copy"]["min_reader"] = 2.into();
    let name = "unknown outside of entries: the copy needs a newer version";
    cases.runs(COMPARE, name, newer, json!({ "/unknown_in": ["copy"] }));
}

fn differences(cases: &mut Cases) {
    let mut differs = |name: &str, mine: Json, theirs: Json, fields: Option<Json>| {
        let input = with(here(&only(mine), 90), copy_of(&only(theirs)));
        let hand = match fields {
            Some(fields) => json!({ "/differences/0/fields": fields }),
            None => json!({ "/differences": [] }),
        };
        cases.runs(COMPARE, format!("differences, {name}"), input, hand);
    };
    let fields = |fields: Json| entry(2, "A:9 B:9", fields);
    let name = |value: Json| fields(record([(1, single("A:5", value))]));
    let nothing = || fields(json!({}));
    differs(
        "equal values with other stamps",
        name(text("x")),
        { fields(record([(1, single("B:9", text("x")))])) },
        None,
    );
    differs(
        "a name",
        name(text("x")),
        name(text("y")),
        Some(json!([{ "field": 1 }])),
    );
    differs(
        "a name that is empty in the copy",
        name(text("x")),
        name(text("")),
        None,
    );
    differs(
        "missing, null and empty are equal",
        nothing(),
        name(Json::Null),
        None,
    );
    let single_at = |field: u64, value: Json| fields(record([(field, single("A:5", value))]));
    let account = || single_at(2, text("me"));
    let hand = || Some(json!([{ "field": 2 }]));
    differs("an account only here", account(), nothing(), hand());
    differs("an account only in the copy", nothing(), account(), hand());
    let hue = |value: &str| single_at(4, value.into());
    differs(
        "the hue 0 is not empty",
        nothing(),
        hue("0"),
        Some(json!([{ "field": 4 }])),
    );

    let sites = |sites: Json| fields(record([(10, json!(["3", sites]))]));
    let site = |address: &str, value: Json| json!([text(address), stamp("A:5"), value]);
    let all = Some(json!([
        { "address": "https://b.example" },
        { "address": "https://c.example" },
        { "address": "https://aa.example" },
    ]));
    let mine = sites(json!([
        site("https://a.example", "0".into()),
        site("https://b.example", "0".into()),
        site("https://aa.example", "0".into()),
    ]));
    let theirs = sites(json!([
        site("https://a.example", "0".into()),
        site("https://b.example", "1".into()),
        site("https://c.example", "0".into()),
        site("https://d.example", Json::Null),
    ]));
    differs(
        "websites, in the order of the encoded address",
        mine,
        theirs,
        all,
    );

    let one = |at: &str, value: &str| password("A:9 B:9", history("", [(at, text(value), "")]));
    let version = |at: &str| json!({ "field": 7, "version": stamp(at) });
    differs(
        "a password",
        one("A:5", "x"),
        one("B:6", "y"),
        Some(json!([version("B:6")])),
    );
    differs(
        "an empty password in the copy",
        one("A:5", "x"),
        one("B:6", ""),
        None,
    );
    let two = password(
        "A:9 B:9",
        history("", [("A:5", text("x"), ""), ("A:6", text("y"), "A:5")]),
    );
    let earlier = with(version("B:6"), json!({ "earlier": stamp("A:5") }));
    let name_ = "a password that is an earlier one here";
    differs(name_, two.clone(), one("B:6", "x"), Some(json!([earlier])));
    differs(
        "an earlier password in the copy is not compared",
        one("A:6", "y"),
        two,
        None,
    );
    let open = password(
        "A:9 B:9",
        history(
            "",
            [
                ("A:5", text("x"), ""),
                ("B:6", text("x"), ""),
                ("B:7", text("y"), ""),
            ],
        ),
    );
    let hand = Some(json!([version("B:6")]));
    differs(
        "a losing value: the newest of equal ones",
        one("A:5", "y"),
        open.clone(),
        hand,
    );
    differs(
        "a losing value that is a version here",
        {
            password(
                "A:9 B:9",
                history("", [("A:5", text("x"), ""), ("A:6", text("y"), "A:5")]),
            )
        },
        open,
        None,
    );
    let code = |digits: &str| {
        let code = json!([bytes(1, 20), "1", digits, "30"]);
        entry(1, "A:9", record([(6, history("", [("A:5", code, "")]))]))
    };
    let hand = Some(json!([{ "field": 6, "version": stamp("A:5") }]));
    differs(
        "one-time codes with other digits",
        code("6"),
        code("8"),
        hand,
    );

    let both = |digits: &str| {
        let mut both = code(digits);
        both["1"] = "2".into();
        both
    };
    let hand = Some(json!([{ "field": 6, "version": stamp("A:5") }]));
    let name_ = "a one-time code beside a password can be taken";
    differs(name_, both("6"), both("8"), hand);

    // The copy has it in the trash.
    let gone = |entry: Json| trashed(entry, 9, "A:9 B:9");
    let name_ = "in the trash of the copy, with a password that is nowhere here";
    let hand = Some(json!([version("B:6")]));
    differs(name_, one("A:5", "x"), gone(one("B:6", "y")), hand);
    let name_ = "in the trash of the copy, with an earlier password";
    let mine = password(
        "A:9 B:9",
        history("", [("A:5", text("x"), ""), ("A:6", text("y"), "A:5")]),
    );
    differs(name_, mine, gone(one("B:6", "x")), None);
    let name_ =
        "in the trash of the copy, a losing password that is nowhere here, and an earlier one";
    let mine = password(
        "A:9 B:9",
        history(
            "",
            [("A:5", text("blue"), ""), ("A:6", text("green"), "A:5")],
        ),
    );
    let theirs = password(
        "A:9 B:9",
        history("", [("B:6", text("red"), ""), ("B:7", text("blue"), "")]),
    );
    let earlier = with(version("B:7"), json!({ "earlier": stamp("A:5") }));
    let hand = Some(json!([version("B:6"), earlier]));
    differs(name_, mine, gone(theirs), hand);
    let name_ = "in the trash of the copy, with another name";
    differs(name_, name(text("x")), gone(name(text("y"))), None);
    differs(
        "in the trash here",
        gone(name(text("x"))),
        name(text("x")),
        Some(json!([])),
    );

    // What cannot be taken.
    let mut cannot = |name: &str, mine: Json, theirs: Json| {
        let input = with(here(&only(mine), 90), copy_of(&only(theirs)));
        let hand = json!({ "/differences/0/can_take": false });
        cases.runs(COMPARE, format!("only shown, {name}"), input, hand);
    };
    let later = |value: &str| {
        fields(record([
            (1, single("A:5", text(value))),
            (11, single("A:5", text(value))),
        ]))
    };
    cannot("an unknown type", nothing(), entry(9, "A:5", json!({})));
    cannot(
        "another type here",
        entry(3, "A:9", json!({})),
        name(text("x")),
    );
    cannot("an unknown field in the copy", name(text("x")), later("y"));
    cannot("an unknown field here", later("x"), name(text("y")));
    let wrong_field = entry(
        3,
        "A:9",
        record([(7, history("", [("A:5", text("x"), "")]))]),
    );
    cannot(
        "a field that its type does not have",
        entry(3, "A:9", json!({})),
        wrong_field,
    );
    let newer = with(
        copy_of(&only(name(text("y"))))["copy"].clone(),
        json!({ "min_reader": 2 }),
    );
    let input = with(here(&only(name(text("x"))), 90), json!({ "copy": newer }));
    let hand = json!({ "/differences/0/can_take": false });
    cases.runs(
        COMPARE,
        "only shown, a copy that needs a newer version",
        input,
        hand,
    );
}

fn bringing_back(cases: &mut Cases) {
    // The example at the end of section 12.
    let field = "/shared/3/0/1/3/7";
    let mine = password("A:60", history("", [("A:60", text("green"), "")]));
    let theirs = password(
        "B:80 D:100",
        history("", [("B:80", text("red"), ""), ("D:100", text("blue"), "")]),
    );
    let version = |at: &str| json!({ "field": 7, "version": stamp(at) });
    let example = || {
        with(
            here(&only(mine.clone()), 90),
            copy_of(&only(theirs.clone())),
        )
    };
    let name = "merging.md 12: the example, compared";
    let hand = json!({ "/differences/0/fields": [version("B:80"), version("D:100")] });
    cases.runs(COMPARE, name, example(), hand);
    let after = history(
        "",
        [
            ("A:60", text("green"), ""),
            ("N:101", text("red"), "A:60 B:80"),
            ("N:102", text("blue"), "A:60 B:80 D:100 N:101"),
        ],
    );
    let hand = json!({
        (field): after,
        "/shared/3/0/1/2": list("A:60 N:102"),
        "/notes/3": "102",
    });
    let name = "merging.md 12: the example, brought back";
    cases.runs(COMPARE, name, with(example(), whole()), hand);
    let name = "only the losing value";
    let hand = json!({ (format!("{field}/2/1")): [stamp("N:101"), "t:red", list("A:60 B:80")] });
    cases.runs(
        COMPARE,
        name,
        with(example(), pick(json!([version("B:80")]))),
        hand,
    );

    // The value that is current in the copy ends up in use.
    let conflict = password(
        "B:80 D:100",
        history(
            "",
            [("B:80", text("red"), ""), ("D:100", text("green"), "")],
        ),
    );
    let input = with(here(&only(mine.clone()), 90), copy_of(&only(conflict)));
    let hand = json!({
        (format!("{field}/2/1/1")): "t:red",
        (format!("{field}/2/2")): [stamp("N:102"), "t:green", list("A:60 B:80 D:100 N:101")],
        (format!("{field}/2/3")): null,
    });
    let name = "a whole entry: the current value is written once more";
    cases.runs(COMPARE, name, with(input, whole()), hand);
    let no_current = password(
        "B:80 D:100",
        history("", [("B:80", text("red"), ""), ("D:100", text(""), "")]),
    );
    let input = with(here(&only(mine.clone()), 90), copy_of(&only(no_current)));
    let hand = json!({ (format!("{field}/2/2/1")): "t:green" });
    let name = "a whole entry: the current value of the copy is empty";
    cases.runs(COMPARE, name, with(input, whole()), hand);

    let losing = |at: &str| {
        let versions = [(at, text("red"), ""), ("D:100", text(""), "")];
        password("B:80 D:100", history("", versions))
    };
    let current = |at: &str, value: &str| password(at, history("", [(at, text(value), "")]));
    let input = with(
        here(&only(current("B:80", "green")), 90),
        copy_of(&only(losing("B:80"))),
    );
    let after = [
        ("B:80", text("green"), ""),
        ("N:101", text("red"), "B:80"),
        ("N:102", text("green"), "B:80 N:101"),
    ];
    let hand = json!({ (field): history("", after) });
    let name = "a whole entry: the losing value of the copy has the stamp of the current one here";
    cases.runs(COMPARE, name, with(input, whole()), hand);
    let input = with(
        here(&only(current("A:60", "")), 90),
        copy_of(&only(losing("B:80"))),
    );
    let after = [
        ("A:60", text(""), ""),
        ("N:101", text("red"), "A:60 B:80"),
        ("N:102", text(""), "A:60 B:80 D:100 N:101"),
    ];
    let hand = json!({ (field): history("", after) });
    let name = "a whole entry: the current value is empty here and in the copy";
    cases.runs(COMPARE, name, with(input, whole()), hand);

    // Fields without a history, in the order of their numbers.
    let mine = entry(
        2,
        "A:5",
        record([
            (1, single("A:1", text("Mail"))),
            (2, single("A:2", text("me"))),
            (10, items([(text("https://a.example"), "A:3", "0".into())])),
        ]),
    );
    let theirs = entry(
        2,
        "D:5",
        record([
            (1, single("D:1", text("Post"))),
            (3, single("D:2", text("mail"))),
            (10, items([(text("https://b.example"), "D:3", "1".into())])),
        ]),
    );
    let both = || {
        with(
            here(&only(mine.clone()), 90),
            copy_of(&only(theirs.clone())),
        )
    };
    let after = record([
        (1, single("N:91", text("Post"))),
        (2, single("N:92", Json::Null)),
        (3, single("N:93", text("mail"))),
        (
            10,
            items([
                (text("https://a.example"), "N:94", Json::Null),
                (text("https://b.example"), "N:95", "1".into()),
            ]),
        ),
    ]);
    let hand = json!({ "/shared/3/0/1/3": after, "/shared/3/0/1/2": list("A:5 N:95") });
    let name = "a whole entry: what the copy does not have gets null";
    cases.runs(COMPARE, name, with(both(), whole()), hand);
    let some = pick(json!([{ "address": "https://b.example" }, { "field": 1 }]));
    let hand = json!({
        "/shared/3/0/1/3/1": single("N:91", text("Post")),
        "/shared/3/0/1/3/2": single("A:2", text("me")),
        "/notes/3": "92",
    });
    cases.runs(COMPARE, "two fields", with(both(), some), hand);

    // In the trash here.
    let gone = trashed(mine.clone(), 9, "A:5");
    let input = || {
        with(
            here(&only(gone.clone()), 90),
            copy_of(&only(theirs.clone())),
        )
    };
    let hand = json!({
        "/shared/3/0/1/2": list("A:5 N:92"),
        "/shared/3/0/1/3/1": single("N:92", text("Post")),
        "/shared/3/0/1/4": ["9", list("A:5")],
    });
    let name = "an entry in the trash is restored first";
    cases.runs(
        COMPARE,
        name,
        with(input(), pick(json!([{ "field": 1 }]))),
        hand,
    );
    let name = "an entry in the trash, without a field";
    let hand = json!({ "/shared/3/0/1/2": list("A:5 N:91"), "/shared/3/0/1/3": mine["3"] });
    cases.runs(COMPARE, name, with(input(), pick(json!([]))), hand);

    // Not here at all.
    let versions = [
        ("D:1", text("a"), ""),
        ("D:2", text("b"), "D:1"),
        ("B:7", text("c"), ""),
    ];
    let theirs = entry(
        2,
        "B:7 D:4",
        record([
            (1, single("D:3", Json::Null)),
            (7, history("", versions)),
            (10, items([(text("https://a.example"), "D:4", Json::Null)])),
        ]),
    );
    let from = |shared: &Json| {
        with(
            here(shared, 90),
            copy_of(&only(trashed(theirs.clone(), 9, "B:7 D:4"))),
        )
    };
    let after = entry(
        2,
        "N:95",
        record([
            (1, single("N:91", Json::Null)),
            (
                7,
                history(
                    "",
                    [
                        ("N:92", text("a"), "D:1"),
                        ("N:93", text("b"), "D:2 N:92"),
                        ("N:94", text("c"), "B:7 D:2 N:93"),
                    ],
                ),
            ),
            (10, items([(text("https://a.example"), "N:95", Json::Null)])),
        ]),
    );
    let hand = json!({ "/shared/3": [[e(), after]] });
    let name = "an entry that is missing: all of it, without a trash date";
    cases.runs(COMPARE, name, with(from(&empty()), whole()), hand);
    let hand = json!({ "/shared/3/0/0": e(), "/shared/4": [[e(), list("A:5")]] });
    let name = "an entry that was erased";
    cases.runs(
        COMPARE,
        name,
        with(from(&shared([], [(&e(), "A:5")])), whole()),
        hand,
    );
    let nothing = only(entry(2, "", record([])));
    let gone = shared([], [(&e(), "")]);
    cases.runs(
        COMPARE,
        "an entry without fields that was erased: a new tick keeps it",
        with(with(here(&gone, 90), copy_of(&nothing)), whole()),
        json!({ "/shared/3/0/0": e(), "/shared/3/0/1/2": list("N:91"), "/shared/4": [[e(), []]] }),
    );

    // 12 versions that nothing replaced, and 3 that somebody did.
    let rows: Vec<_> = (1..=15)
        .map(|tick| {
            let seen = if tick == 15 { "D:3" } else { "" };
            json!([
                stamp(&format!("D:{tick}")),
                text(&tick.to_string()),
                list(seen)
            ])
        })
        .collect();
    let long = password("D:15", json!(["1", [], rows]));
    let input = with(here(&empty(), 90), copy_of(&only(long.clone())));
    let result = cases.runs(
        COMPARE,
        "an entry that is missing: at most 11 versions, first those that nothing replaced",
        with(input, whole()),
        json!({ (format!("{field}/2/0/1")): "t:5", (format!("{field}/2/10/1")): "t:15" }),
    );
    let versions = result.pointer(&format!("{field}/2")).unwrap();
    assert_eq!(versions.as_array().unwrap().len(), 11);
    let input = with(
        here(
            &only(password("A:1", history("", [("A:1", text("x"), "")]))),
            90,
        ),
        copy_of(&only(long)),
    );
    let name = "more than 10 versions for one history here";
    cases.stops(COMPARE, name, with(input, whole()), TooLarge);

    let input = with(here(&empty(), 90), copy_of(&only(current_is_replaced("D"))));
    let name = "an entry that is missing: the current version comes along, although it is replaced";
    let hand = json!({ (format!("{field}/2/0/1")): "t:2", (format!("{field}/2/10/1")): "t:now" });
    cases.runs(COMPARE, name, with(input, whole()), hand);

    // Nobody had replaced the value here, so it stays.
    let rows: Vec<_> = (1..=10)
        .map(|tick| json!([stamp(&format!("D:{tick}")), text(&tick.to_string()), []]))
        .collect();
    let mut old: Vec<_> = (1..=9)
        .map(|tick| {
            let seen = if tick == 1 {
                String::new()
            } else {
                format!("A:{}", tick - 1)
            };
            json!([
                stamp(&format!("A:{tick}")),
                text(&format!("old {tick}")),
                list(&seen)
            ])
        })
        .collect();
    old.push(json!([stamp("B:9"), "t:offline", []]));
    let mine = password("A:9 B:9", json!(["1", [], old]));
    let input = with(
        here(&only(mine), 90),
        copy_of(&only(password("D:10", json!(["1", [], rows])))),
    );
    let hand = json!({
        (format!("{field}/1")): list("A:8"),
        (format!("{field}/2/0/1")): "t:old 9",
        (format!("{field}/2/1/1")): "t:offline",
    });
    let name = "10 versions: what was open here stays";
    cases.runs(COMPARE, name, with(input, whole()), hand);
}

fn refusing(cases: &mut Cases) {
    let named = |name: &str| entry(2, "A:5", record([(1, single("A:5", text(name)))]));
    let (mine, theirs) = (only(named("x")), only(named("y")));
    let input = |last: u64, more: Json| with(with(here(&mine, last), copy_of(&theirs)), more);
    let mut stops = |name: &str, input: Json, error: Error| {
        cases.stops(COMPARE, format!("bringing back, {name}"), input, error);
    };
    let field = || pick(json!([{ "field": 1 }]));
    let other = bytes(9, 16);
    let unknown = || json!({ "picks": [{ "id": plain(&other) }] });
    let mut removed = input(90, unknown());
    removed["vault"]["removed"] = true.into();
    stops("check 1 before 2", removed, ReadOnly);
    stops(
        "check 2: not in the comparison",
        input(90, unknown()),
        NotFound,
    );
    let same = with(with(here(&mine, 90), copy_of(&mine)), whole());
    stops("check 2: no difference", same, NotFound);
    let later = only(entry(9, "A:5", json!({})));
    let no_field = || pick(json!([{ "field": 2 }]));
    let cannot = with(with(here(&mine, 90), copy_of(&later)), no_field());
    stops("check 3 before 4", cannot, NotAllowedForType);
    let twice = pick(json!([{ "field": 2 }, { "field": 2 }]));
    stops("check 4 before 5", input(90, twice), NotFound);
    stops(
        "check 5: no pick",
        input(90, json!({ "picks": [] })),
        InvalidValue,
    );
    stops(
        "check 5: no field",
        input(90, pick(json!([]))),
        InvalidValue,
    );
    let twice = pick(json!([{ "field": 1 }, { "field": 1 }]));
    stops(
        "check 5: the same field twice",
        input(90, twice),
        InvalidValue,
    );
    let id = plain(&e()).to_owned();
    let twice = json!({ "picks": [{ "id": id }, { "id": id }] });
    stops(
        "check 5: the same entry twice",
        input(90, twice),
        InvalidValue,
    );
    stops(
        "check 7: no tick is left",
        input(MAX_TICK, field()),
        ClockExhausted,
    );
    let exhausted = json!({ "4": [[bytes(9, 16), list(&format!("D:{MAX_TICK}"))]] });
    let used_up = with(theirs.clone(), exhausted);
    let used_up = with(with(here(&mine, 90), copy_of(&used_up)), field());
    stops(
        "check 7: the copy has used up the ticks",
        used_up,
        ClockExhausted,
    );
    let wrong = json!({ "copy": { "device_id": "d1".repeat(8), "file": "00" } });
    stops(
        "a file that does not open",
        with(here(&mine, 90), wrong),
        Error::UnknownFormat,
    );
}

/// Somebody made fresh keys, and copied everything with the ids.
fn other_keys(cases: &mut Cases) {
    let used_up = format!("D:{MAX_TICK}");
    let mine = password(
        "N:12",
        history("", [("N:11", text("x"), ""), ("N:12", text("y"), "N:11")]),
    );
    let theirs = password(
        &format!("A:6 {used_up}"),
        history(
            "",
            [
                ("A:5", text("x"), ""),
                ("A:6", text("y"), "A:5"),
                (&used_up, text("z"), "A:6"),
            ],
        ),
    );
    let input = || {
        with(
            here(&only(mine.clone()), 90),
            old_vault(&only(theirs.clone())),
        )
    };
    let name = "merging.md 14: comparing with the vault with the old keys";
    let version = json!({ "field": 7, "version": stamp(&used_up) });
    let hand = json!({ "/differences/0/fields": [version], "/mark": null });
    cases.runs(COMPARE, name, input(), hand);
    let hand = json!({
        "/shared/3/0/1/3/7/2/2": [stamp("N:91"), "t:z", list("N:12")],
        "/notes/3": "91",
    });
    let name = "merging.md 14: its ticks and stamps mean nothing here";
    cases.runs(COMPARE, name, with(input(), whole()), hand);
    let missing = with(here(&empty(), 90), old_vault(&only(mine)));
    let hand = json!({
        "/shared/3/0/1/3/7": history("", [("N:91", text("x"), ""), ("N:92", text("y"), "N:91")]),
    });
    let name = "merging.md 14: an entry that is only in the old vault";
    cases.runs(COMPARE, name, with(missing, whole()), hand);
}

fn backups(cases: &mut Cases) {
    let (e, f, g) = (bytes(5, 16), bytes(6, 16), bytes(7, 16));
    let named = |included: &str, at: &str| entry(2, included, record([(1, single(at, text("x")))]));
    let mark = json!(["1", list("A:50 B:20"), [e, f]]);
    let backup = shared(
        [
            (&e, named("A:50", "A:50")),
            (&f, named("B:20", "B:20")),
            (&g, trashed(named("A:9", "A:9"), 9, "A:9")),
        ],
        [(&bytes(8, 16), "B:19")],
    );
    let input = with(here(&backup, 90), copy_of(&backup));
    let name = "the mark of a backup";
    cases.runs(
        COMPARE,
        name,
        input,
        json!({ "/mark": mark, "/differences": [] }),
    );

    let mut lacks = |name: &str, contents: &Json, mark: &Json, important: Json, others: u64| {
        let input = with(here(contents, 90), json!({ "mark": mark }));
        let hand = json!({ "/important": important, "/others": others });
        cases.runs(COMPARE, name, input, hand);
    };
    let passwords = history("", [("B:30", text("late"), ""), ("A:45", text("new"), "")]);
    let now = shared(
        [
            (&e, password("A:45 B:30", passwords)),
            (&f, named("A:51 B:20", "A:51")),
        ],
        [],
    );
    lacks(
        "merging.md 12: what a backup lacks, the example",
        &now,
        &mark,
        json!([plain(&e)]),
        1,
    );
    lacks("nothing has changed", &backup, &mark, json!([]), 0);
    let live = shared([(&g, named("A:9", "A:9"))], []);
    lacks(
        "an entry that was in the trash of the backup",
        &live,
        &mark,
        json!([plain(&g)]),
        0,
    );
    let unknown = |at: &str| record([(1, single("A:9", text("x"))), (11, single(at, text("x")))]);
    for (name, kind, included, fields, important) in [
        ("an unknown field", 2, "A:51", unknown("A:51"), true),
        (
            "the name beside an unknown field",
            2,
            "A:51",
            unknown("A:9"),
            true,
        ),
        ("an unknown type", 9, "A:51", json!({}), true),
        (
            "an unknown field that the backup has",
            2,
            "A:50",
            unknown("A:50"),
            false,
        ),
        (
            "an unknown type that the backup has",
            9,
            "A:50",
            json!({}),
            false,
        ),
    ] {
        let now = shared([(&e, entry(kind, included, fields))], []);
        let important = if important {
            json!([plain(&e)])
        } else {
            json!([])
        };
        let name = format!("what a backup lacks: {name}");
        lacks(&name, &now, &mark, important, 0);
    }
    let gone = shared([(&g, trashed(named("C:9", "C:9"), 9, "C:9"))], []);
    lacks(
        "an entry in the trash does not count",
        &gone,
        &mark,
        json!([]),
        0,
    );
    for (name, mark, error) in [
        ("another format", json!(["2"]), NeedsNewerVersion),
        ("an id twice", json!(["1", [], [e, e]]), InvalidValue),
        ("without ids", json!(["1", []]), InvalidValue),
        ("no array", json!({}), InvalidValue),
    ] {
        let input = with(here(&backup, 90), json!({ "mark": mark }));
        cases.stops(
            COMPARE,
            format!("a mark that is none, {name}"),
            input,
            error,
        );
    }
}

pub fn copy() -> Cases {
    let mut cases = Cases::default();
    let (first, second) = (bytes(1, 16), bytes(2, 16));
    let source = |shared: &Json| {
        let source = file("A", 3, 2, shared, &notes_at(9, 0));
        json!({ "source": with(source, json!({ "vault_id": hex(&[9; 16]) })) })
    };
    let to = |shared: &Json, last: u64| here(shared, last);
    let new = |numbers: &[u8]| {
        let ids: Json = numbers.iter().map(|byte| hex(&[*byte; 16])).collect();
        json!({ "new_ids": ids })
    };
    let picked = |ids: &[&Json]| json!({ "ids": ids.iter().map(|id| plain(id)).collect::<Json>() });

    // The example of section 13.
    let versions = [("A:5", text("red"), ""), ("B:6", text("blue"), "")];
    let conflict = shared([(&first, password("A:5 B:6", history("", versions)))], []);
    let after = history(
        "",
        [("N:91", text("red"), ""), ("N:92", text("blue"), "N:91")],
    );
    let hand = json!({
        "/shared/3": [[bytes(0xc1, 16), password("N:92", after)]],
        "/copied": [["01".repeat(16), "c1".repeat(16)]],
        "/conflicts": ["01".repeat(16)],
        "/left": [],
    });
    let name = "merging.md 13: the example";
    let input = with(with(to(&empty(), 90), source(&conflict)), new(&[0xc1]));
    cases.runs(COPY, name, input, hand);

    let full = entry(
        2,
        "A:9",
        record([
            (1, single("A:1", text("Mail"))),
            (2, single("A:2", Json::Null)),
            (5, history("A:1", [("A:3", text("note"), "A:1")])),
            (
                10,
                items([
                    (text("https://a.example"), "A:4", Json::Null),
                    (text("https://b.example"), "A:5", "1".into()),
                ]),
            ),
        ]),
    );
    let gone = trashed(
        entry(3, "A:9", record([(1, single("A:9", text("Old")))])),
        700,
        "A:9 B:5",
    );
    let both = shared([(&first, full), (&second, gone)], [(&bytes(3, 16), "A:4")]);
    let all = with(source(&both), json!({ "with_trash": true }));
    let copied = entry(
        2,
        "N:93",
        record([
            (1, single("N:91", text("Mail"))),
            (5, history("", [("N:92", text("note"), "")])),
            (10, items([(text("https://b.example"), "N:93", "1".into())])),
        ]),
    );
    let old = trashed(
        entry(3, "N:94", record([(1, single("N:94", text("Old")))])),
        700,
        "N:94",
    );
    let hand =
        json!({ "/shared/3": [[first, copied], [second, old]], "/shared/4": [], "/notes/3": "94" });
    let name = "merging.md 14: everything, with the ids kept";
    cases.runs(COPY, name, with(to(&empty(), 90), all.clone()), hand);
    let hand = json!({ "/copied": [["01".repeat(16), "01".repeat(16)]], "/shared/3/1": null });
    let name = "all without the trash";
    cases.runs(COPY, name, with(to(&empty(), 90), source(&both)), hand);
    let order = with(
        with(all.clone(), picked(&[&second, &first])),
        new(&[0xc2, 0xc1]),
    );
    let hand = json!({
        "/copied": [["02".repeat(16), "c2".repeat(16)], ["01".repeat(16), "c1".repeat(16)]],
        "/shared/3/1/1/3/1": single("N:91", text("Old")),
    });
    let name = "in the order in which they were picked";
    cases.runs(COPY, name, with(to(&empty(), 90), order), hand);

    let rows: Vec<_> = (1..=15)
        .map(|tick| {
            let seen = if tick == 15 {
                "A:14"
            } else if tick == 5 {
                "A:4"
            } else {
                ""
            };
            json!([
                stamp(&format!("A:{tick}")),
                text(&tick.to_string()),
                list(seen)
            ])
        })
        .collect();
    let mut open = rows;
    // Nothing replaced that of B. All of A's but the last are replaced.
    open.insert(1, json!([stamp("B:1"), "t:open", []]));
    let long = shared([(&first, password("A:15 B:1", json!(["1", [], open])))], []);
    let hand = json!({
        "/shared/3/0/1/3/7/2/0/1": "t:open",
        "/shared/3/0/1/3/7/2/1/1": "t:6",
        "/shared/3/0/1/3/7/2/10/1": "t:15",
        "/shared/3/0/1/3/7/2/11": null,
    });
    let name = "at most 11 versions: the open ones, then the newest";
    cases.runs(COPY, name, with(to(&empty(), 90), source(&long)), hand);

    let long = shared([(&first, current_is_replaced("A"))], []);
    let hand = json!({
        "/shared/3/0/1/3/7/2/0/1": "t:2",
        "/shared/3/0/1/3/7/2/10/1": "t:now",
        "/shared/3/0/1/3/7/2/11": null,
    });
    let name = "at most 11 versions: the current one, although it is replaced";
    cases.runs(COPY, name, with(to(&empty(), 90), source(&long)), hand);

    let later = |kind: u64, fields: Json| shared([(&first, entry(kind, "A:9", fields))], []);
    let unknown_field = record([(11, single("A:9", text("x")))]);
    let token = record([(8, history("", [("A:9", text("x"), "")]))]);
    for (name, contents) in [
        ("an unknown type", later(9, json!({}))),
        ("an unknown field", later(2, unknown_field)),
        ("a field that its type does not have", later(2, token)),
    ] {
        let hand = json!({ "/copied": [], "/left": ["01".repeat(16)], "/shared": null });
        let input = with(to(&empty(), 90), source(&contents));
        cases.runs(COPY, format!("left out, {name}"), input, hand);
    }
    let code = json!([bytes(1, 20), "1", "6", "30"]);
    let code = record([(6, history("", [("A:9", code, "")]))]);
    let input = with(to(&empty(), 90), source(&later(2, code)));
    let hand = json!({ "/left": [], "/shared/3/0/1/3/6/2/0/0": stamp("N:91") });
    cases.runs(COPY, "a one-time code beside a password", input, hand);
    let mut newer = source(&both);
    newer["source"]["min_reader"] = 2.into();
    let hand = json!({ "/copied": [], "/left": ["01".repeat(16)] });
    let name = "left out, everything of a source that needs a newer version";
    cases.runs(COPY, name, with(to(&empty(), 90), newer), hand);

    // The checks.
    let mut stops = |name: &str, input: Json, error: Error| cases.stops(COPY, name, input, error);
    let mut removed = with(to(&empty(), 90), source(&both));
    removed["source"]
        .as_object_mut()
        .unwrap()
        .remove("vault_id");
    stops("check 2: the same vault", removed.clone(), InvalidValue);
    removed["vault"]["removed"] = true.into();
    stops("check 1 before 2: a removed target", removed, ReadOnly);
    let none = bytes(9, 16);
    let input = |ids: &[&Json]| with(with(to(&empty(), 90), source(&both)), picked(ids));
    stops(
        "check 3 before 4: no such entry",
        input(&[&none, &second]),
        NotFound,
    );
    stops(
        "check 4 before 5: in the trash",
        input(&[&second, &first, &first]),
        NotAllowedForType,
    );
    stops(
        "check 5: the same entry twice",
        input(&[&first, &first]),
        InvalidValue,
    );
    stops("check 5: no entry", input(&[]), InvalidValue);
    let name = "all entries of an empty vault";
    let nothing = with(to(&empty(), 90), source(&empty()));
    let has = shared([(&first, entry(2, "N:1", json!({})))], []);
    let erased = shared([], [(&first, "N:1")]);
    stops(
        "check 5 before 6: an id that is kept is in the target",
        with(to(&has, MAX_TICK), source(&both)),
        InvalidValue,
    );
    stops(
        "check 5: an id that is kept was erased in the target",
        with(to(&erased, 90), source(&both)),
        InvalidValue,
    );
    stops(
        "check 6: not enough ticks",
        with(to(&empty(), MAX_TICK - 2), source(&both)),
        ClockExhausted,
    );
    cases.runs(
        COPY,
        name,
        nothing,
        json!({ "/copied": [], "/left": [], "/shared": null }),
    );
    copying_locked(&mut cases);
    crate::site_passkeys::copying(&mut cases);
    cases
}
