//! Recovery codes of websites, fields 18 and 258 (format.md, section 8), in the cases of the other
//! areas.

use serde_json::{Value as Json, json};
use y3p_core::Error::{InvalidValue, Locked, NotAllowedForType, TooLarge};

use crate::cases::{Cases, with};
use crate::contents::{bytes, empty, entry, history, record, shared, single, stamp, text, trashed};
use crate::example::lock_key;
use crate::lock::{locked, sealed};
use crate::output::hex;
use crate::vaults::{file, notes_at, plain};

const EDIT: &str = "edit";
const COMPARE: &str = "compare";
const LOCK: &str = "lock";
const CODES: &str = "/shared/3/0/1/3/18";
const USED: &str = "/shared/3/0/1/3/258";

fn e() -> Json {
    bytes(0x0e, 16)
}

fn only(entry: Json) -> Json {
    shared([(&e(), entry)], [])
}

fn one(at: &str, value: Json) -> Json {
    history("", [(at, value, "")])
}

fn id(number: u8) -> Json {
    bytes(number, 16)
}

/// The value of field 18.
fn list(codes: &[(u8, &str)]) -> Json {
    let codes = codes
        .iter()
        .map(|(number, code)| json!([id(*number), text(code)]));
    codes.collect()
}

/// The edit that writes these, each with whether the user marked it.
fn write(codes: &[(u8, &str, bool)]) -> Json {
    let codes = codes
        .iter()
        .map(|(number, code, used)| json!([id(*number), text(code), used]));
    json!({ "codes": codes.collect::<Json>() })
}

fn mark(number: u8) -> Json {
    json!({ "used_code": id(number) })
}

fn used(marks: &[(u8, &str)]) -> Json {
    let marks = marks.iter();
    let marks = marks.map(|(number, at)| json!([id(*number), stamp(at), "1"]));
    json!(["3", marks.collect::<Json>()])
}

fn does(shared: &Json, last: u64, action: Json) -> Json {
    let vault = file("A", 4, 1, shared, &notes_at(last, 0));
    json!({ "vault": vault, "time_ms": "1000", "clock_wrong": true, "do": action })
}

fn change(changes: Json) -> Json {
    json!({ "change": { "id": plain(&e()), "changes": changes } })
}

fn show() -> Json {
    json!({ "show": { "id": plain(&e()), "field": 18 } })
}

fn shows(shared: &Json) -> Json {
    let vault = file("A", 4, 1, shared, &notes_at(20, 0));
    json!({ "vault": vault, "do": show() })
}

/// Red and blue by `A:5`, and red was used at `A:6`.
fn example(kind: u64) -> Json {
    let codes = list(&[(1, "red"), (2, "blue")]);
    let fields = [(18, one("A:5", codes)), (258, used(&[(1, "A:6")]))];
    entry(kind, "A:6", record(fields))
}

pub fn editing(cases: &mut Cases) {
    let add = |kind: u64, changes: Json| json!({ "add": { "id": plain(&e()), "type": kind, "changes": changes } });
    for kind in [1, 2] {
        let codes = write(&[(2, "b", true), (3, "c", false), (1, "a", true)]);
        let expect = record([
            (1, single("A:11", text("Mail"))),
            (18, one("A:12", list(&[(2, "b"), (3, "c"), (1, "a")]))),
            (258, used(&[(1, "A:13"), (2, "A:14")])),
        ]);
        let hand = json!({ "/shared/3/0/1": entry(kind, "A:14", expect) });
        let input = does(
            &empty(),
            10,
            add(kind, json!([codes, { "field": 1, "value": text("Mail") }])),
        );
        let name = format!("new entry of type {kind} with recovery codes, two of them used");
        cases.runs(EDIT, name, input, hand);
    }
    let name = "check 3: recovery codes in a token";
    let input = does(&empty(), 10, add(3, json!([write(&[(1, "a", false)])])));
    cases.stops(EDIT, name, input, NotAllowedForType);
    let name = "check 3: a recovery code of a token is marked as used";
    let input = does(&only(example(3)), 10, change(json!([mark(2)])));
    cases.stops(EDIT, name, input, NotAllowedForType);

    let here = only(example(2));
    let name = "recovery codes: one is marked as used";
    let hand = json!({ (USED): used(&[(1, "A:6"), (2, "A:11")]), "/notes/3": "11" });
    cases.runs(EDIT, name, does(&here, 10, change(json!([mark(2)]))), hand);
    let name = "recovery codes: a mark that is there already takes no tick";
    let hand = json!({});
    cases.runs(EDIT, name, does(&here, 10, change(json!([mark(1)]))), hand);
    let name = "recovery codes: a mark for an id that no list has";
    let hand = json!({ (USED): used(&[(1, "A:6"), (9, "A:11")]) });
    cases.runs(EDIT, name, does(&here, 10, change(json!([mark(9)]))), hand);

    // The core does not compare texts: an id keeps its mark. `false` is no order to remove one.
    let codes = write(&[(2, "blue", true), (1, "Red", false), (3, "new", false)]);
    let name = "recovery codes: corrected, moved and added";
    let written = list(&[(2, "blue"), (1, "Red"), (3, "new")]);
    let hand = json!({
        (format!("{CODES}/2/1")): [stamp("A:11"), written, crate::contents::list("A:5")],
        (USED): used(&[(1, "A:6"), (2, "A:12")]),
    });
    cases.runs(EDIT, name, does(&here, 10, change(json!([codes]))), hand);
    let name = "recovery codes: all removed";
    let hand = json!({ (format!("{CODES}/2/1/1")): "t:", (USED): used(&[(1, "A:6")]) });
    cases.runs(
        EDIT,
        name,
        does(&here, 10, change(json!([write(&[])]))),
        hand,
    );

    let many = |count: u8| -> Json {
        write(
            &(0..count)
                .map(|number| (number, "x", false))
                .collect::<Vec<_>>(),
        )
    };
    let long = "x".repeat(257);
    for (name, changes) in [
        ("100 codes", many(100)),
        ("a code of 256 bytes", write(&[(1, &long[1..], false)])),
        (
            "the same text twice",
            write(&[(1, "a", false), (2, "a", false)]),
        ),
    ] {
        let input = does(&here, 10, change(json!([changes])));
        cases.runs(
            EDIT,
            format!("recovery codes: {name}"),
            input,
            json!({ "/notes/3": "11" }),
        );
    }
    for (name, changes, error) in [
        (
            "check 5: an id twice",
            write(&[(1, "a", false), (1, "b", false)]),
            InvalidValue,
        ),
        (
            "check 5: a code without a text",
            write(&[(1, "", false)]),
            InvalidValue,
        ),
        ("check 6: 101 codes", many(101), TooLarge),
        (
            "check 6: a code of 257 bytes",
            write(&[(1, &long, false)]),
            TooLarge,
        ),
    ] {
        let input = does(&here, 10, change(json!([changes])));
        cases.stops(EDIT, format!("recovery codes, {name}"), input, error);
    }
    let name = "recovery codes, check 5: the same mark twice in one edit";
    let twice = does(&here, 10, change(json!([mark(2), mark(2)])));
    cases.stops(EDIT, name, twice, InvalidValue);
    let name = "recovery codes, check 5: the same mark twice, and it is there already";
    let twice = does(&here, 10, change(json!([mark(1), mark(1)])));
    cases.stops(EDIT, name, twice, InvalidValue);
}

/// What the client shows, and the extra lock.
pub fn locking(cases: &mut Cases) {
    let all = list(&[(1, "red"), (2, "blue")]);
    let with_marks = |value: Json| {
        let fields = [
            (16, locked("A:7")),
            (18, one("A:5", value)),
            (258, used(&[(1, "A:6")])),
        ];
        only(entry(2, "A:7", record(fields)))
    };
    let shown = json!([[
        stamp("A:5"),
        [[id(1), "t:red", true], [id(2), "t:blue", false]]
    ]]);
    let name = "recovery codes: each version with the marks of now";
    cases.runs(
        LOCK,
        name,
        shows(&only(example(2))),
        json!({ "/versions": shown }),
    );
    let key = json!({ "lock_key": hex(&lock_key()) });
    let closed = with_marks(sealed(18, 1, &all));
    let name = "recovery codes: sealed, with the key";
    cases.runs(
        LOCK,
        name,
        with(shows(&closed), key.clone()),
        json!({ "/versions": shown }),
    );
    for (name, value) in [
        ("other text", text("red")),
        ("null", Json::Null),
        ("an empty list", json!([])),
        ("an id of 15 bytes", json!([[bytes(1, 15), text("red")]])),
        ("an id twice", list(&[(1, "red"), (1, "blue")])),
        ("an empty code", list(&[(1, "")])),
        (
            "a pair with a third part",
            json!([[id(1), text("red"), "0"]]),
        ),
    ] {
        let name = format!("recovery codes: {name} is unreadable, and the file is valid");
        let input = shows(&only(entry(2, "A:5", record([(18, one("A:5", value))]))));
        cases.runs(LOCK, name, input, json!({ "/versions/0/1": null }));
    }

    let name = "recovery codes: one is marked in a locked entry, without the key";
    let hand = json!({
        (format!("{CODES}/2/0/1")): sealed(18, 1, &all),
        (USED): used(&[(1, "A:6"), (2, "A:11")]),
    });
    cases.runs(
        LOCK,
        name,
        does(&closed, 10, change(json!([mark(2)]))),
        hand,
    );
    let name = "recovery codes: another list in a locked entry, without the key";
    let input = does(&closed, 10, change(json!([write(&[(3, "new", false)])])));
    cases.stops(LOCK, name, input.clone(), Locked);
    let name = "recovery codes: another list in a locked entry, with the key";
    let sealing = json!({ "nonces": [hex(&[2; 24])] });
    let hand = json!({ (format!("{CODES}/2/1/1")): sealed(18, 2, &list(&[(3, "new")])) });
    cases.runs(LOCK, name, with(with(input, key.clone()), sealing), hand);

    // It counts for every type, and here the user can end its conflict.
    let both = [
        ("A:5", sealed(18, 1, &all), ""),
        ("B:6", sealed(18, 2, &list(&[(3, "red")])), ""),
    ];
    let fields = record([(16, locked("A:7")), (18, history("", both))]);
    let torn = only(entry(3, "A:7 B:6", fields));
    let unlock = json!({ "unlock": plain(&e()) });
    let name = "recovery codes: unlock a token while two devices disagree about them";
    cases.stops(
        LOCK,
        name,
        with(does(&torn, 10, unlock), key.clone()),
        NotAllowedForType,
    );
    let pick = json!({ "pick": { "id": plain(&e()), "field": 18, "version": stamp("A:5") } });
    let name = "recovery codes: a version is picked in a token";
    let hand = json!({ (format!("{CODES}/2/2/1")): sealed(18, 1, &all) });
    cases.runs(LOCK, name, does(&torn, 10, pick), hand);
}

pub fn comparing(cases: &mut Cases) {
    let of = |versions: Json, marks: Json| {
        entry(2, "A:9 B:9 D:9", record([(18, versions), (258, marks)]))
    };
    let red = || one("D:5", list(&[(1, "red")]));
    let blue = || one("A:5", list(&[(2, "blue")]));
    let input = |mine: &Json, theirs: &Json| {
        let here = file("N", 4, 1, &only(mine.clone()), &notes_at(90, 0));
        let copy = file("D", 3, 2, &only(theirs.clone()), &notes_at(1, 0));
        json!({ "vault": here, "clock_wrong": true, "copy": copy })
    };
    let marks = json!({ "field": 258 });
    let listed = json!({ "field": 18, "version": stamp("D:5") });
    let pick = |fields: Json| json!({ "picks": [{ "id": plain(&e()), "fields": fields }] });
    for (name, mine, theirs, fields) in [
        (
            "the same",
            of(red(), used(&[(1, "A:6")])),
            of(red(), used(&[(1, "B:7")])),
            json!([]),
        ),
        (
            "marked only here",
            of(red(), used(&[(1, "A:6")])),
            of(red(), used(&[])),
            json!([]),
        ),
        (
            "marked only in the copy",
            of(red(), used(&[])),
            of(red(), used(&[(1, "A:6")])),
            json!([marks.clone()]),
        ),
        (
            "the same text with another id",
            of(one("D:5", list(&[(2, "red")])), used(&[])),
            of(red(), used(&[])),
            json!([listed.clone()]),
        ),
        (
            "another list, and a mark",
            of(blue(), used(&[])),
            of(red(), used(&[(1, "A:6")])),
            json!([listed.clone(), marks.clone()]),
        ),
    ] {
        let hand = if fields == json!([]) {
            json!({ "/differences": [] })
        } else {
            json!({ "/differences/0/fields": fields, "/differences/0/can_take": true })
        };
        cases.runs(
            COMPARE,
            format!("recovery codes: {name}"),
            input(&mine, &theirs),
            hand,
        );
    }
    let name = "recovery codes: in the trash of the copy, only marked there";
    let gone = trashed(of(red(), used(&[(1, "A:6")])), 9, "A:9 B:9 D:9");
    let hand = json!({ "/differences": [] });
    cases.runs(COMPARE, name, input(&of(red(), used(&[])), &gone), hand);

    let (mine, theirs) = (
        of(blue(), used(&[(2, "A:6")])),
        of(red(), used(&[(1, "A:7")])),
    );
    let name = "recovery codes: picking only the list takes its marks along";
    let hand = json!({
        (format!("{CODES}/2/1/1")): list(&[(1, "red")]),
        (USED): used(&[(1, "N:92"), (2, "A:6")]),
    });
    let some = with(input(&mine, &theirs), pick(json!([listed])));
    cases.runs(COMPARE, name, some, hand.clone());
    let name = "recovery codes: the whole entry";
    let all = json!({ "picks": [{ "id": plain(&e()) }] });
    cases.runs(
        COMPARE,
        name,
        with(input(&mine, &theirs), all),
        hand.clone(),
    );
    let name =
        "recovery codes: a list from an entry in the trash of the copy takes its marks along";
    let gone = trashed(theirs.clone(), 9, "A:9 B:9 D:9");
    for picks in [
        pick(json!([{ "field": 18, "version": stamp("D:5") }])),
        json!({ "picks": [{ "id": plain(&e()) }] }),
    ] {
        let name = match picks.pointer("/picks/0/fields") {
            Some(_) => name.to_owned(),
            None => format!("{name}, the whole entry"),
        };
        cases.runs(
            COMPARE,
            name,
            with(input(&mine, &gone), picks),
            hand.clone(),
        );
    }
    let name = "recovery codes: picking only the marks";
    let hand = json!({
        (format!("{CODES}/2/1")): null,
        (USED): used(&[(1, "N:91"), (2, "A:6")]),
    });
    cases.runs(
        COMPARE,
        name,
        with(input(&mine, &theirs), pick(json!([marks]))),
        hand,
    );
}
