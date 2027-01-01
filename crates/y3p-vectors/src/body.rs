//! Sections 8 and 9 of format.md.

use std::array::from_fn;

use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use y3p_core::Error::{self, Damaged, InvalidContents, NeedsNewerVersion};

use crate::cases::{Cases, with};
use crate::contents::{
    bytes, device, empty, encoded, entry, history, items, list, mark, notes, record, remove, set,
    single, stamp, text, trashed, uint,
};
use crate::example::{FORMAT, TICK, device as example_device, stated, stated_hex};
use crate::notation::unhex;
use crate::output::hex;
use crate::site_passkeys::{info, secret};
use crate::slots::{PREFIX, example_slots, no_recovery};

const MAX_TICK: u64 = (1 << 63) - 1;

/// The body of the example, from its readable form in the spec.
fn example_value() -> Json {
    let device = format!("h:{}", hex(&example_device()));
    let single = |tick: u64, value: Json| json!(["0", [uint(TICK + tick), device], value]);
    let kit = "h:2e768b94f6ada7e26aaa21c17facae794dba168086b9e565414f67229befdf50";
    let kit = json!([
        kit,
        [uint(TICK + 3), device],
        ["t:7K3Q", "1", "1798761600000"]
    ]);
    let secret = format!("h:{}", hex(b"12345678901234567890"));
    let code = json!([[uint(TICK + 8), device], [secret, "1", "6", "30"], []]);
    json!({
        "1": {
            "1": single(0, "t:Home".into()),
            "3": ["3", [kit]],
        },
        "2": [[device, {
            "1": single(4, "t:Laptop".into()),
            "2": single(5, "1798761600000".into()),
            "3": single(6, "2".into()),
        }]],
        "3": [["h:f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff", {
            "1": "1",
            "2": [[device, uint(TICK + 8)]],
            "3": { "1": single(7, "t:Example".into()), "6": ["1", [], [code]] },
        }]],
        "4": [],
        "5": {
            "1": [], "2": [], "3": uint(TICK + 8), "4": "1798761600000",
        },
    })
}

pub fn example() -> Vec<u8> {
    let cbor = encoded(&example_value());
    stated_hex(FORMAT, "The kit has the id `7K3Q`.```text", &cbor);
    cbor
}

/// The smallest body that a file can have.
fn small() -> Json {
    set(&empty(), "/5", notes())
}

/// The small body and an entry with one field, whose stamps can be up to `A:9` and `B:9`.
fn with_field(number: u64, field: Json) -> Json {
    let entry = entry(2, "A:9 B:9", record([(number, field)]));
    set(&small(), "/3/0", json!([bytes(1, 16), entry]))
}

fn setting(number: u64, field: Json) -> Json {
    set(&small(), &format!("/1/{number}"), field)
}

fn device_field(number: u64, field: Json) -> Json {
    set(
        &small(),
        "/2/0",
        json!([device("B"), record([(number, field)])]),
    )
}

fn upload(sequence: u64, fingerprint: u8, tick: u64) -> Json {
    json!([uint(sequence), bytes(fingerprint, 8), uint(tick)])
}

fn uploads(count: u64) -> Json {
    let uploads = 1..=count;
    let fingerprint = |sequence| u8::try_from(sequence % 251).unwrap();
    uploads
        .map(|sequence| upload(sequence, fingerprint(sequence), sequence))
        .collect()
}

fn known(id: &str, sequence: u64, fingerprint: u8, uploads: Json) -> Json {
    json!([
        device(id),
        uint(sequence),
        bytes(fingerprint, 8),
        "1000",
        uploads
    ])
}

/// A body with everything in it that this version can write.
fn full() -> Json {
    let kits = items([
        (bytes(1, 32), "A:3", json!(["t:7K3Q", "1", "1000"])),
        (bytes(2, 32), "A:4", Json::Null),
        (bytes(3, 32), "A:4", json!(["t:Z9XY", "2", "0"])),
    ]);
    let later_items = items([
        (json!([bytes(1, 16), device("B"), "5"]), "A:5", json!(true)),
        (json!([bytes(1, 16), device("B"), "500"]), "A:5", Json::Null),
    ]);
    let settings = record([
        (1, single("A:1", text("Home"))),
        (3, kits),
        (4, later_items),
        (20, mark(Json::Null)),
    ]);
    let laptop = record([
        (1, single("A:6", text("Laptop"))),
        (2, single("A:7", "1000".into())),
        (3, single("A:8", "1".into())),
        (4, mark(json!(["9", bytes(1, 8), "2000"]))),
    ]);
    let never_known = record([(4, mark(json!(["0", bytes(0, 8), "2000"])))]);
    let passwords = history(
        "A:10",
        [
            ("B:9", text("one"), "A:10"),
            ("A:17", text("two"), "A:10 B:9"),
        ],
    );
    let websites = items([
        (text("b.example"), "A:20", "0".into()),
        (text("aa.example"), "A:21", "1".into()),
        (text("bb.example"), "A:22", Json::Null),
    ]);
    let code = json!([bytes(1, 20), "3", "8", "300"]);
    let unknown_items = items([
        ("1".into(), "A:29", json!([])),
        (json!([]), "A:29", "1".into()),
        (Json::Null, "A:29", json!({ "0": "h:" })),
    ]);
    let fields = record([
        (1, single("A:11", text("Mail"))),
        (2, single("A:12", text("me"))),
        (3, single("A:13", text("star"))),
        (4, single("A:14", "359".into())),
        (
            5,
            history("", [("A:15", text("line 1\nline 2 \u{e9}"), "")]),
        ),
        (6, history("", [("A:16", code, "")])),
        (7, passwords),
        (8, history("", [("A:18", text("token"), "C:99")])),
        (9, single("A:19", "20000".into())),
        (10, websites),
        (11, single("A:23", json!({ "5": [false] }))),
        (12, history("", [])),
        (13, unknown_items),
        (u64::MAX, mark("0".into())),
    ]);
    let full_entry = trashed(entry(2, "A:30 B:9", fields), 3000, "A:29");
    let nulls = record([1, 2, 3, 4, 9].map(|number| (number, single("B:1", Json::Null))));
    let later_entry = entry(9, "B:1", nulls);
    let notes = json!({
        "1": [upload(1, 9, 0), upload(3, 1, 25)],
        "2": [
            known("B", 8, 1, json!([])),
            known("B", 7, 2, json!([upload(5, 4, 1), upload(6, 3, 2)])),
            known("C", 0, 1, json!([])),
        ],
        "3": "30",
        "4": "5000",
        "6": ["1", "6000"],
        "7": ["3", bytes(5, 32)],
        "16": text("later"),
        "17": null,
    });
    json!({
        "1": settings,
        "2": [[device("A"), laptop], [device("B"), {}], [device("C"), never_known]],
        "3": [[bytes(1, 16), full_entry], [bytes(2, 16), later_entry]],
        "4": [[bytes(3, 16), list("A:5")], [bytes(4, 16), []]],
        "5": notes,
        "16": [
            [bytes(2, 1), { "1": single("A:24", text("x")) }],
            [bytes(1, 2), {}],
        ],
        "40": [],
    })
}

fn digest(value: &Json, slots: &[u8]) -> [u8; 32] {
    let shared = encoded(&remove(value, "/5"));
    Sha256::digest([PREFIX, b"digest", &shared, slots].concat()).into()
}

struct Bodies(Cases);

impl Bodies {
    fn input(min_reader: u16, cbor: &[u8]) -> Json {
        json!({
            "min_reader": min_reader,
            "device_id": hex(&[0xa1; 8]),
            "cbor": hex(cbor),
        })
    }

    fn valid(&mut self, name: &str, body: &Json) {
        let input = Self::input(1, &encoded(body));
        self.0.gives(name, input, json!({ "value": body }));
    }

    fn digest(&mut self, name: &str, body: &Json, slots: &[u8]) {
        let input = Self::input(1, &encoded(body));
        let input = with(input, json!({ "slots": hex(slots) }));
        let digest = hex(&digest(body, slots));
        self.0.gives(
            name,
            input,
            json!({ "value": body, "content_digest": digest }),
        );
    }

    fn refused(&mut self, name: &str, body: &Json, error: Error) {
        self.refused_with(1, name, body, error);
    }

    fn refused_with(&mut self, min_reader: u16, name: &str, body: &Json, error: Error) {
        let input = Self::input(min_reader, &encoded(body));
        self.0
            .refused(name, with(input, json!({ "value": body })), error);
    }

    /// Bodies that are only different in one place, with values that are allowed there and
    /// others that are not.
    fn at(&mut self, what: &str, body: &Json, place: &str, good: &[Json], bad: &[(&str, Json)]) {
        for (number, value) in good.iter().enumerate() {
            let name = format!("{what}: allowed value {}", number + 1);
            self.valid(&name, &set(body, place, value.clone()));
        }
        for (why, value) in bad {
            let name = format!("step 8, {what}: {why}");
            self.refused(&name, &set(body, place, value.clone()), InvalidContents);
        }
    }

    /// A known field with each of the other kinds, and else nothing wrong.
    fn wrong_kinds(
        &mut self,
        what: &str,
        body: &Json,
        place: &str,
        right: (&str, &str),
        value: &Json,
    ) {
        let (right, at) = right;
        let value = || value.clone();
        for (kind, field) in [
            ("single", single(at, value())),
            ("history", history("", [(at, value(), "")])),
            ("mark", mark(value())),
            ("items", items([])),
        ] {
            if kind != right {
                let name = format!("step 8, wrong kind: {what} as {kind}");
                self.refused(&name, &set(body, place, field), InvalidContents);
            }
        }
    }
}

pub fn body() -> Cases {
    let mut bodies = Bodies(Cases::default());

    let (example, slots) = (example_value(), example_slots());
    let result = digest(&example, &slots);
    stated_hex(FORMAT, "| Content digest | `", &result);
    let length = encoded(&remove(&example, "/5")).len();
    stated(
        FORMAT,
        "(over",
        &format!("{length} bytes of CBOR and {} bytes", slots.len()),
    );
    bodies.digest("format.md 12", &example, &slots);
    let other_notes = set(&example, "/5", notes());
    bodies.digest(
        "content digest: other notes, the same digest",
        &other_notes,
        &slots,
    );
    let short_slots = [&slots[..222], &no_recovery(TICK + 2)].concat();
    bodies.digest(
        "content digest: other slots, another digest",
        &other_notes,
        &short_slots,
    );
    bodies.digest(
        "everything that can be there, also unknown parts",
        &full(),
        &slots,
    );
    bodies.valid("the smallest body", &small());

    steps(&mut bodies);
    shapes(&mut bodies);
    settings_and_devices(&mut bodies);
    entry_fields(&mut bodies);
    later_secrets(&mut bodies);
    site_passkeys(&mut bodies);
    used_recovery_codes(&mut bodies);
    all_notes(&mut bodies);
    newer(&mut bodies);
    bodies.0
}

/// Steps 1 to 7, and which of two comes first.
fn steps(bodies: &mut Bodies) {
    for (name, cbor) in [
        ("step 1: empty", ""),
        ("step 1 before 2: a byte after a number", "0000"),
    ] {
        let input = Bodies::input(1, &unhex(cbor));
        bodies.0.refused(name, input, Damaged);
    }
    let small = small();
    // An entry without fields.
    let entry = json!([bytes(1, 16), entry(1, "", json!({}))]);
    let one = set(&small, "/3/0", entry.clone());
    let two = set(&one, "/3/1", json!([bytes(2, 16), entry[1]]));
    let null = || Json::Null;

    let zero = set(&small, "/0", null());
    bodies.refused("step 2: not a map", &json!([]), InvalidContents);
    bodies.refused("step 2: key 0", &zero, InvalidContents);
    for key in ["/1", "/2", "/3", "/4", "/5"] {
        let name = format!("step 2: without key {}", &key[1..]);
        bodies.refused(&name, &remove(&small, key), InvalidContents);
    }
    bodies.refused(
        "step 2 before 3",
        &set(&zero, "/6", null()),
        InvalidContents,
    );
    let six = set(&small, "/6", null());
    bodies.refused("step 3: key 6", &six, NeedsNewerVersion);
    bodies.refused(
        "step 3: key 15",
        &set(&small, "/15", json!([])),
        NeedsNewerVersion,
    );
    bodies.refused(
        "step 3 before 4",
        &set(&six, "/5/0", null()),
        NeedsNewerVersion,
    );

    bodies.refused(
        "step 4: notes are not a map",
        &set(&small, "/5", null()),
        InvalidContents,
    );
    let zero = set(&small, "/5/0", null());
    bodies.refused("step 4: notes with key 0", &zero, InvalidContents);
    for key in ["1", "2", "3", "4"] {
        let body = remove(&small, &format!("/5/{key}"));
        bodies.refused(
            &format!("step 4: notes without key {key}"),
            &body,
            InvalidContents,
        );
    }
    let five = set(&small, "/5/5", json!([]));
    bodies.refused("step 4: notes with key 5", &five, InvalidContents);
    let body = set(&five, "/5/8", null());
    bodies.refused("step 4 before 5: keys 5 and 8", &body, InvalidContents);
    bodies.refused(
        "step 4 before 5",
        &set(&zero, "/5/8", null()),
        InvalidContents,
    );
    let eight = set(&small, "/5/8", null());
    bodies.refused("step 5: notes with key 8", &eight, NeedsNewerVersion);
    let fifteen = set(&small, "/5/15", null());
    bodies.refused("step 5: notes with key 15", &fifteen, NeedsNewerVersion);
    bodies.refused(
        "step 5 before 6",
        &set(&eight, "/3", null()),
        NeedsNewerVersion,
    );

    for (name, entries) in [
        ("entries are not an array", json!({})),
        ("entry without its id", json!([[entry[1]]])),
        ("entry with 3 parts", json!([[entry[0], entry[1], null]])),
        ("entry id of 15 bytes", json!([[bytes(1, 15), entry[1]]])),
        ("entry id of 17 bytes", json!([[bytes(1, 17), entry[1]]])),
        (
            "entry id as text",
            json!([["t:0123456789abcdef", entry[1]]]),
        ),
        ("entry that is not a map", json!([[entry[0], []]])),
        ("entry with key 0", set(&json!([entry]), "/0/1/0", null())),
    ] {
        let body = set(&small, "/3", entries);
        bodies.refused(&format!("step 6: {name}"), &body, InvalidContents);
    }
    let newer = set(&two, "/3/0/1/5", null());
    let name = "step 6 before 7: key 5 in the first entry, key 0 in the second one";
    bodies.refused(name, &set(&newer, "/3/1/1/0", null()), InvalidContents);
    bodies.refused("step 7: entry with key 5", &newer, NeedsNewerVersion);
    let name = "step 7 before 8: key 5 in an entry, and a wrong date in the notes";
    bodies.refused(name, &set(&newer, "/5/4", null()), NeedsNewerVersion);
    let sixteen = set(&one, "/3/0/1/16", null());
    bodies.refused("step 7: entry with key 16", &sixteen, NeedsNewerVersion);
    let greatest = set(&one, "/3/0/1/18446744073709551615", null());
    bodies.refused(
        "step 7: entry with the greatest key",
        &greatest,
        NeedsNewerVersion,
    );
    let name = "step 7 before 8: key 5 in the first entry, no key 1 in the second one";
    bodies.refused(name, &remove(&newer, "/3/1/1/1"), NeedsNewerVersion);
}

/// Forms, orders and repeats, and the rules of entries and histories.
fn shapes(bodies: &mut Bodies) {
    let small = small();
    let entry_of = |included: &str| entry(1, included, json!({}));
    let one = set(&small, "/3/0", json!([bytes(1, 16), entry_of("A:5")]));
    let id = |byte: u8| bytes(byte, 16);
    let trash = |trash: Json| set(&one, "/3/0/1/4", trash);
    let entries = |all: Json| set(&small, "/3", all);
    let erased = |all: Json| set(&small, "/4", all);
    let devices = |all: Json| set(&small, "/2", all);
    let unknown = |all: Json| set(&small, "/16", all);
    let field = |field: Json| with_field(11, field);
    let named = |tick: u64| setting(1, single(&format!("A:{tick}"), text("x")));
    let in_unknown = |field: Json| unknown(json!([[bytes(1, 1), { "1": field }]]));

    for (name, body) in [
        (
            "entry that is in the trash",
            trash(json!(["1000", list("A:5")])),
        ),
        (
            "trash list ahead of the entry",
            trash(json!(["0", list("A:9 C:9")])),
        ),
        (
            "empty trash list",
            trash(json!(["18446744073709551615", []])),
        ),
        ("entry type 0", set(&one, "/3/0/1/1", "0".into())),
        ("greatest entry type", set(&one, "/3/0/1/1", uint(u64::MAX))),
        (
            "unknown ids: shorter ones first, also an empty one",
            unknown(json!([
                [bytes(9, 0), {}],
                [bytes(9, 1), {}],
                [bytes(1, 2), {}],
                [bytes(2, 2), {}],
            ])),
        ),
        (
            "unknown collection with the greatest key",
            set(&small, "/18446744073709551615", json!([])),
        ),
        ("unknown field 0", with_field(0, mark("1".into()))),
        ("the last tick", named(MAX_TICK)),
        (
            "settings field 2, a single as in earlier drafts",
            setting(2, single("A:2", bytes(7, 16))),
        ),
        (
            "settings field 2, a history",
            setting(2, history("", [("A:2", text("x"), "")])),
        ),
        ("settings field 2, a mark", setting(2, mark(Json::Null))),
        (
            "settings field 2, items",
            setting(2, items([(text("x"), "A:2", "1".into())])),
        ),
        (
            "included list ends at the stamp",
            with_field(1, single("A:9", text("x"))),
        ),
        (
            "seen and cleared lists are not in the included list",
            with_field(7, history("C:5", [("A:9", text("x"), "C:99")])),
        ),
        (
            "seen list with the stamp of its own version",
            with_field(7, history("", [("A:9", text("x"), "A:9")])),
        ),
        (
            "two versions that have seen each other",
            with_field(
                7,
                history("", [("A:8", text("x"), "B:9"), ("B:9", text("y"), "A:8")]),
            ),
        ),
        (
            "version just after the cleared list",
            with_field(7, history("A:8 C:99", [("A:9", text("x"), "")])),
        ),
        (
            "two versions with one tick",
            with_field(
                7,
                history("", [("A:9", text("x"), ""), ("B:9", text("x"), "")]),
            ),
        ),
        (
            "history without versions",
            with_field(7, history("A:9", [])),
        ),
    ] {
        bodies.valid(name, &body);
    }
    for (name, body) in [
        ("settings are not a map", set(&small, "/1", json!([]))),
        ("devices are a map", devices(json!({}))),
        ("device id of 7 bytes", devices(json!([[bytes(1, 7), {}]]))),
        ("device id as text", devices(json!([["t:abcdefgh", {}]]))),
        (
            "device without a record",
            devices(json!([[device("A"), null]])),
        ),
        (
            "device with 3 parts",
            devices(json!([[device("A"), {}, null]])),
        ),
        (
            "devices not in order",
            devices(json!([[device("B"), {}], [device("A"), {}]])),
        ),
        (
            "device twice",
            devices(json!([[device("A"), {}], [device("A"), {}]])),
        ),
        (
            "entries not in order",
            entries(json!([[id(2), entry_of("")], [id(1), entry_of("")]])),
        ),
        (
            "entry twice",
            entries(json!([[id(1), entry_of("")], [id(1), entry_of("")]])),
        ),
        ("entry without a type", remove(&one, "/3/0/1/1")),
        ("entry without an included list", remove(&one, "/3/0/1/2")),
        ("entry without a record", remove(&one, "/3/0/1/3")),
        ("entry type as text", set(&one, "/3/0/1/1", text("1"))),
        ("record is an array", set(&one, "/3/0/1/3", json!([]))),
        ("trash is null", trash(Json::Null)),
        ("trash without a list", trash(json!(["1000"]))),
        ("trash with 3 parts", trash(json!(["1000", [], "1"]))),
        ("trash date null", trash(json!([null, []]))),
        (
            "trash list with tick 0",
            trash(json!(["1000", list("A:0")])),
        ),
        ("erased entries are a map", erased(json!({}))),
        ("erased id of 17 bytes", erased(json!([[bytes(1, 17), []]]))),
        (
            "erased entry without a list",
            erased(json!([[id(1), null]])),
        ),
        (
            "erased entries not in order",
            erased(json!([[id(2), []], [id(1), []]])),
        ),
        (
            "erased entry twice",
            erased(json!([[id(1), []], [id(1), []]])),
        ),
        (
            "entry that is erased",
            set(&one, "/4", json!([[id(1), one["3"][0][1]["2"]]])),
        ),
        (
            "list not in order",
            erased(json!([[id(1), list("B:1 A:2")]])),
        ),
        (
            "device twice in a list",
            erased(json!([[id(1), list("A:1 A:2")]])),
        ),
        ("tick 0 in a list", erased(json!([[id(1), list("A:0")]]))),
        (
            "tick 2^63 in a list",
            erased(json!([[id(1), list("A:9223372036854775808")]])),
        ),
        ("list as a stamp", erased(json!([[id(1), [stamp("A:1")]]]))),
        (
            "device id of 9 bytes in a list",
            erased(json!([[id(1), [[bytes(1, 9), "1"]]]])),
        ),
        ("unknown collection is a map", unknown(json!({}))),
        (
            "record of an unknown collection is a list",
            unknown(json!([[bytes(1, 1), []]])),
        ),
        (
            "unknown ids of one length not in order",
            unknown(json!([[bytes(2, 1), {}], [bytes(1, 1), {}]])),
        ),
        (
            "unknown collection with an id as text",
            unknown(json!([["t:a", {}]])),
        ),
        (
            "unknown ids: longer one first",
            unknown(json!([[bytes(1, 2), {}], [bytes(2, 1), {}]])),
        ),
        (
            "unknown collection with an id twice",
            unknown(json!([[bytes(1, 1), {}], [bytes(1, 1), {}]])),
        ),
        (
            "unknown kind of field in an unknown collection",
            in_unknown(json!(["4"])),
        ),
        (
            "tick 0 in an unknown collection",
            in_unknown(single("A:0", text("x"))),
        ),
        ("unknown kind of an unknown field", field(json!(["4", "1"]))),
        ("empty field", field(json!([]))),
        ("field is not an array", field("1".into())),
        (
            "field kind as text",
            field(json!(["t:0", stamp("A:1"), "1"])),
        ),
        ("single without a value", field(json!(["0", stamp("A:1")]))),
        (
            "single with 4 parts",
            field(json!(["0", stamp("A:1"), "1", "1"])),
        ),
        ("mark with 3 parts", field(json!(["2", "1", "1"]))),
        ("stamp with tick 0", field(single("A:0", "1".into()))),
        ("stamp with tick 2^63", named(MAX_TICK + 1)),
        (
            "stamp as a list",
            field(json!(["0", [device("A"), "1"], "1"])),
        ),
        (
            "version without a seen list",
            field(json!(["1", [], [[stamp("A:1"), "1"]]])),
        ),
        (
            "versions not in order",
            field(history(
                "",
                [("A:2", "1".into(), ""), ("A:1", "1".into(), "")],
            )),
        ),
        (
            "version twice",
            field(history(
                "",
                [("A:1", "1".into(), ""), ("A:1", "2".into(), "")],
            )),
        ),
        (
            "version in the cleared list",
            field(history("A:1", [("A:1", "1".into(), "")])),
        ),
        (
            "version before the end of the cleared list",
            with_field(7, history("A:8", [("A:7", text("x"), "")])),
        ),
        (
            "items not in the order of encoded keys",
            field(items([
                (text("aa"), "A:1", "1".into()),
                (text("b"), "A:1", "1".into()),
            ])),
        ),
        (
            "item twice",
            field(items([
                ("1".into(), "A:1", "1".into()),
                ("1".into(), "A:2", "1".into()),
            ])),
        ),
        (
            "item without a value",
            field(json!(["3", [["1", stamp("A:1")]]])),
        ),
        (
            "single after the included list",
            with_field(1, single("A:10", text("x"))),
        ),
        (
            "single by a device that is not in the included list",
            with_field(1, single("C:1", text("x"))),
        ),
        (
            "version after the included list",
            with_field(7, history("", [("B:10", text("x"), "")])),
        ),
        (
            "item after the included list",
            with_field(10, items([(text("x"), "A:10", Json::Null)])),
        ),
        (
            "unknown field after the included list",
            field(single("A:10", "1".into())),
        ),
    ] {
        bodies.refused(&format!("step 8: {name}"), &body, InvalidContents);
    }
}

fn settings_and_devices(bodies: &mut Bodies) {
    let name_of_vault = setting(1, single("A:2", text("")));
    bodies.at(
        "vault name",
        &name_of_vault,
        "/1/1/2",
        &["t:".into(), text(&"x".repeat(1025))],
        &[
            ("null", Json::Null),
            ("bytes", bytes(1, 1)),
            ("a number", "1".into()),
        ],
    );
    let kit = json!(["t:7K3Q", "1", "1000"]);
    let kits = setting(3, items([(bytes(1, 32), "A:2", kit)]));
    bodies.at(
        "kit",
        &kits,
        "/1/3/1/0/2",
        &[
            json!(["t:0000", "2", "0"]),
            json!(["t:Z9XY", "1", uint(u64::MAX)]),
            Json::Null,
        ],
        &[
            ("id of 3 symbols", json!(["t:7K3", "1", "1000"])),
            ("id in lower case", json!(["t:7k3q", "1", "1000"])),
            ("id with O", json!(["t:7K3O", "1", "1000"])),
            ("id with U", json!(["t:7K3U", "1", "1000"])),
            ("id of 5 symbols", json!(["t:7K3QA", "1", "1000"])),
            (
                "id of 4 bytes with another letter",
                json!(["t:7Ké", "1", "1000"]),
            ),
            ("with 4 parts", json!(["t:7K3Q", "1", "1000", "1"])),
            ("true", json!(true)),
            ("id as bytes", json!([bytes(0x30, 4), "1", "1000"])),
            ("type 0", json!(["t:7K3Q", "0", "1000"])),
            ("type 3", json!(["t:7K3Q", "3", "1000"])),
            ("without a date", json!(["t:7K3Q", "1"])),
            ("date null", json!(["t:7K3Q", "1", null])),
        ],
    );
    bodies.at(
        "key of a kit",
        &kits,
        "/1/3/1/0/0",
        &[],
        &[
            ("31 bytes", bytes(1, 31)),
            ("text", text("x")),
            ("null", Json::Null),
        ],
    );
    // Only 1 and 3 are known here. Every other number is unknown, and can be of each kind.
    for (kind, field) in [
        ("single", single("A:2", json!(true))),
        ("history", history("", [("A:2", Json::Null, "")])),
        ("mark", mark(json!(true))),
        ("items", items([("1".into(), "A:2", json!(true))])),
    ] {
        for number in [2, 4] {
            let name = format!("unknown setting {number} of kind {kind}");
            bodies.valid(&name, &setting(number, field.clone()));
        }
    }

    let name = device_field(1, single("A:2", text("")));
    bodies.at(
        "device name",
        &name,
        "/2/0/1/1/2",
        &["t:".into()],
        &[("null", Json::Null), ("a number", "1".into())],
    );
    let added = device_field(2, single("A:2", "0".into()));
    bodies.at(
        "added",
        &added,
        "/2/0/1/2/2",
        &[uint(u64::MAX)],
        &[("null", Json::Null), ("text", text("1"))],
    );
    let newest = device_field(3, single("A:2", "0".into()));
    bodies.at(
        "newest format version",
        &newest,
        "/2/0/1/3/2",
        &["0".into(), "65535".into()],
        &[
            ("65,536", "65536".into()),
            ("null", Json::Null),
            ("text", text("1")),
        ],
    );
    let removed = device_field(4, mark(Json::Null));
    let good = [
        json!(["0", bytes(0, 8), "0"]),
        json!(["1", bytes(0, 8), "5"]),
        json!([uint(u64::MAX), bytes(1, 8), uint(u64::MAX)]),
    ];
    bodies.at(
        "removed",
        &removed,
        "/2/0/1/4/1",
        &good,
        &[
            (
                "sequence 0 with a fingerprint",
                json!(["0", bytes(1, 8), "5"]),
            ),
            ("fingerprint of 32 bytes", json!(["1", bytes(1, 32), "5"])),
            ("fingerprint of 7 bytes", json!(["1", bytes(1, 7), "5"])),
            ("without a date", json!(["1", bytes(1, 8)])),
            ("date null", json!(["1", bytes(1, 8), null])),
            ("sequence null", json!([null, bytes(1, 8), "5"])),
            ("with 4 parts", json!(["1", bytes(1, 8), "5", "5"])),
            ("null", Json::Null),
        ],
    );

    for (what, body, place, right, value) in [
        ("vault name", &name_of_vault, "/1/1", "single", text("x")),
        ("kits", &kits, "/1/3", "items", Json::Null),
        ("device name", &name, "/2/0/1/1", "single", text("x")),
        ("added", &added, "/2/0/1/2", "single", "1".into()),
        (
            "newest format version",
            &newest,
            "/2/0/1/3",
            "single",
            "1".into(),
        ),
        ("removed", &removed, "/2/0/1/4", "mark", good[1].clone()),
    ] {
        bodies.wrong_kinds(what, body, place, (right, "A:2"), &value);
    }
}

fn entry_fields(bodies: &mut Bodies) {
    let value_at = "/3/0/1/3";
    for (number, name) in [(1, "name"), (2, "account"), (3, "icon")] {
        let body = with_field(number, single("A:5", Json::Null));
        let long = text(&"x".repeat(1025));
        bodies.at(
            name,
            &body,
            &format!("{value_at}/{number}/2"),
            &[Json::Null, "t:".into(), long],
            &[
                ("a number", "1".into()),
                ("bytes", bytes(1, 1)),
                ("true", json!(true)),
            ],
        );
    }
    let hue = with_field(4, single("A:5", Json::Null));
    bodies.at(
        "icon hue",
        &hue,
        "/3/0/1/3/4/2",
        &["0".into(), "359".into(), Json::Null],
        &[("360", "360".into()), ("text", text("1"))],
    );
    for (number, name) in [(5, "notes"), (7, "password"), (8, "token")] {
        let body = with_field(number, history("", [("A:5", text("x"), "")]));
        bodies.at(
            name,
            &body,
            &format!("{value_at}/{number}/2/0/1"),
            &[
                "t:".into(),
                text(&"x".repeat(65_537)),
                bytes(1, 104),
                bytes(1, 168),
            ],
            &[
                ("null", Json::Null),
                ("bytes", bytes(1, 1)),
                ("sealed, without a block", bytes(1, 40)),
                ("sealed, 1 byte short", bytes(1, 103)),
                ("sealed, 1 byte long", bytes(1, 105)),
                ("a number", "1".into()),
            ],
        );
    }
    let locked = with_field(16, single("A:5", "1".into()));
    bodies.at(
        "locked",
        &locked,
        &format!("{value_at}/16/2"),
        &["0".into(), "1".into()],
        &[
            ("2", "2".into()),
            ("null", Json::Null),
            ("true", json!(true)),
        ],
    );
    bodies.wrong_kinds(
        "locked",
        &locked,
        "/3/0/1/3/16",
        ("single", "A:5"),
        &"1".into(),
    );
    let code = |secret: usize, algorithm: &str, digits: &str, period: &str| {
        json!([bytes(1, secret), algorithm, digits, period])
    };
    let codes = with_field(6, history("", [("A:5", Json::Null, "")]));
    let good = [
        code(1, "1", "6", "1"),
        code(128, "2", "7", "300"),
        code(20, "3", "8", "30"),
        bytes(1, 104),
    ];
    bodies.at(
        "one-time code",
        &codes,
        "/3/0/1/3/6/2/0/1",
        &good,
        &[
            ("empty secret", code(0, "1", "6", "30")),
            ("secret of 129 bytes", code(129, "1", "6", "30")),
            ("secret as text", json!(["t:x", "1", "6", "30"])),
            ("algorithm 0", code(20, "0", "6", "30")),
            ("algorithm 4", code(20, "4", "6", "30")),
            ("5 digits", code(20, "1", "5", "30")),
            ("9 digits", code(20, "1", "9", "30")),
            ("period 0", code(20, "1", "6", "0")),
            ("period 301", code(20, "1", "6", "301")),
            ("without a period", json!([bytes(1, 20), "1", "6"])),
            ("with 5 parts", json!([bytes(1, 20), "1", "6", "30", "0"])),
            ("null", Json::Null),
        ],
    );
    let expiry = with_field(9, single("A:5", Json::Null));
    let good = ["0".into(), uint(u64::MAX), Json::Null];
    bodies.at(
        "token expiry",
        &expiry,
        "/3/0/1/3/9/2",
        &good,
        &[("text", text("1")), ("true", json!(true))],
    );
    let websites = with_field(10, items([(text("a.example"), "A:5", "0".into())]));
    let good = ["0".into(), "1".into(), Json::Null];
    bodies.at(
        "website",
        &websites,
        "/3/0/1/3/10/1/0/2",
        &good,
        &[
            ("2", "2".into()),
            ("true", json!(true)),
            ("text", text("0")),
        ],
    );
    bodies.at(
        "address",
        &websites,
        "/3/0/1/3/10/1/0/0",
        &["t:".into()],
        &[("bytes", bytes(1, 1)), ("a number", "1".into())],
    );
    let many: [_; 101] = from_fn(|n| (text(&(100 + n).to_string()), "A:5", "0".into()));
    bodies.valid("101 websites", &with_field(10, items(many)));

    for (what, number, right, value) in [
        ("name", 1, "single", text("x")),
        ("account", 2, "single", text("x")),
        ("icon", 3, "single", text("x")),
        ("icon hue", 4, "single", "1".into()),
        ("notes", 5, "history", text("x")),
        ("one-time code", 6, "history", code(20, "1", "6", "30")),
        ("password", 7, "history", text("x")),
        ("token", 8, "history", text("x")),
        ("token expiry", 9, "single", "1".into()),
        ("websites", 10, "items", "1".into()),
    ] {
        let place = format!("{value_at}/{number}");
        let body = with_field(number, mark(Json::Null));
        bodies.wrong_kinds(what, &body, &place, (right, "A:5"), &value);
    }
    let unknown_type = set(
        &with_field(7, single("A:5", text("x"))),
        "/3/0/1/1",
        "9".into(),
    );
    let name = "step 8, wrong kind: password in an entry of an unknown type";
    bodies.refused(name, &unknown_type, InvalidContents);
}

/// "Unknown secrets": a byte string is a sealed value in histories 19 to 255 of an entry, and
/// nowhere else.
fn later_secrets(bodies: &mut Bodies) {
    let short = || bytes(1, 103);
    let kept = |value: Json| history("", [("A:5", value, "")]);
    for number in [17, 18, 19, 255] {
        let body = with_field(number, kept(text("x")));
        let what = format!("secret {number}");
        let good = [
            bytes(1, 104),
            bytes(1, 168),
            "t:".into(),
            Json::Null,
            json!(true),
            json!([short()]),
            json!({ "1": short() }),
        ];
        let bad = [
            ("no bytes", bytes(1, 0)),
            ("sealed, without a block", bytes(1, 40)),
            ("sealed, 1 byte short", short()),
            ("sealed, 1 byte long", bytes(1, 105)),
        ];
        let place = format!("/3/0/1/3/{number}/2/0/1");
        bodies.at(&what, &body, &place, &good, &bad);
        let name = format!("newer, step 8, {what}: sealed, 1 byte short");
        let body = with_field(number, kept(short()));
        bodies.refused_with(2, &name, &body, InvalidContents);
    }
    let earlier = [("A:5", short(), ""), ("A:6", text("x"), "A:5")];
    let name = "step 8, unknown secret 19: an earlier version, 1 byte short";
    let body = with_field(19, history("", earlier));
    bodies.refused(name, &body, InvalidContents);
    let of_type = set(&with_field(19, kept(short())), "/3/0/1/1", "9".into());
    let name = "step 8, unknown secret 19 in an entry of an unknown type: 1 byte short";
    bodies.refused(name, &of_type, InvalidContents);

    let single = single("A:5", short());
    let items = items([(short(), "A:5", short())]);
    for (what, body) in [
        ("history 11", with_field(11, kept(short()))),
        ("history 15", with_field(15, kept(short()))),
        ("history 256", with_field(256, kept(short()))),
        ("a single value 19", with_field(19, single)),
        ("a mark 19", with_field(19, mark(short()))),
        ("items 19", with_field(19, items)),
        ("history 19 of the settings", setting(19, kept(short()))),
        ("history 19 of a device", device_field(19, kept(short()))),
    ] {
        bodies.valid(&format!("any bytes, as no unknown secret: {what}"), &body);
    }
}

/// Field 257 is checked like fields 1 to 10, and in field 17 only the kind.
fn site_passkeys(bodies: &mut Bodies) {
    let parts = crate::site_passkeys::parts(1);
    let (secret, info) = (secret(&parts), info(&parts));
    let body = with_field(17, history("", [("A:5", secret.clone(), "")]));
    bodies.valid("passkey", &body);
    bodies.wrong_kinds("passkey", &body, "/3/0/1/3/17", ("history", "A:5"), &secret);

    let body = with_field(257, single("A:5", info.clone()));
    let but = |place: usize, value: Json| set(&info, &format!("/{place}"), value);
    let long = |count: usize| text(&"x".repeat(count));
    let good = [
        info.clone(),
        but(0, "65535".into()),
        but(1, bytes(1, 1)),
        but(1, bytes(1, 1023)),
        but(2, text("x")),
        but(2, long(253)),
        but(3, bytes(1, 0)),
        but(3, bytes(1, 64)),
        but(4, long(1025)),
        but(5, text("")),
        but(6, uint(u64::MAX)),
    ];
    let six: Json = info.as_array().unwrap()[..6].to_vec().into();
    let bad = [
        ("algorithm 0", but(0, "0".into())),
        ("algorithm 65,536", but(0, "65536".into())),
        ("empty credential id", but(1, bytes(1, 0))),
        ("credential id of 1,024 bytes", but(1, bytes(1, 1024))),
        ("credential id as text", but(1, text("x"))),
        ("empty RP ID", but(2, text(""))),
        ("RP ID of 254 bytes", but(2, long(254))),
        ("RP ID of 127 letters with 2 bytes", {
            but(2, text(&"é".repeat(127)))
        }),
        ("user handle of 65 bytes", but(3, bytes(1, 65))),
        ("user handle null", but(3, Json::Null)),
        ("user name null", but(4, Json::Null)),
        ("display name as bytes", but(5, bytes(1, 1))),
        ("date null", but(6, Json::Null)),
        ("without a date", six),
        ("with 8 parts", but(7, "1".into())),
        ("null", Json::Null),
        ("sealed", bytes(1, 104)),
    ];
    bodies.at("passkey to find", &body, "/3/0/1/3/257/2", &good, &bad);
    bodies.wrong_kinds(
        "passkey to find",
        &body,
        "/3/0/1/3/257",
        ("single", "A:5"),
        &info,
    );
}

/// In field 18 only the kind is checked, as in every later secret.
fn used_recovery_codes(bodies: &mut Bodies) {
    let body = with_field(258, items([(bytes(1, 16), "A:5", "1".into())]));
    bodies.valid("used recovery code", &body);
    let kind = ("items", "A:5");
    bodies.wrong_kinds(
        "used recovery codes",
        &body,
        "/3/0/1/3/258",
        kind,
        &"1".into(),
    );
    let bad = [
        ("0", "0".into()),
        ("2", "2".into()),
        ("null", Json::Null),
        ("text", text("1")),
    ];
    bodies.at("used recovery code", &body, "/3/0/1/3/258/1/0/2", &[], &bad);
    let bad = [
        ("15 bytes", bytes(1, 15)),
        ("17 bytes", bytes(1, 17)),
        ("text", text("x")),
    ];
    bodies.at(
        "used recovery code, id",
        &body,
        "/3/0/1/3/258/1/0/0",
        &[],
        &bad,
    );
}

fn all_notes(bodies: &mut Bodies) {
    let small = small();
    let none = || json!([]);
    let good = [uploads(1000), json!([upload(u64::MAX, 1, MAX_TICK)])];
    bodies.at(
        "notes 1",
        &small,
        "/5/1",
        &good,
        &[
            ("1,001 uploads", uploads(1001)),
            ("sequence 0", json!([upload(0, 1, 1)])),
            ("tick 2^63", json!([upload(1, 1, MAX_TICK + 1)])),
            ("whole fingerprint", json!([["1", bytes(1, 32), "1"]])),
            ("without a tick", json!([["1", bytes(1, 8)]])),
            ("with 4 parts", json!([["1", bytes(1, 8), "1", "1"]])),
            ("an upload that is null", json!([null])),
            ("not in order", json!([upload(2, 1, 1), upload(1, 2, 2)])),
            ("sequence twice", json!([upload(1, 1, 1), upload(1, 2, 2)])),
            ("null", Json::Null),
        ],
    );
    let good = [
        json!([known("B", 0, 1, uploads(20))]),
        json!([known("B", u64::MAX, 2, none()), known("C", 1, 1, none())]),
        json!([
            known("B", 9, 1, none()),
            known("B", 9, 2, none()),
            known("C", 1, 1, none())
        ]),
    ];
    bodies.at(
        "notes 2",
        &small,
        "/5/2",
        &good,
        &[
            ("21 uploads", json!([known("B", 30, 1, uploads(21))])),
            (
                "upload with sequence 0",
                json!([known("B", 1, 1, json!([upload(0, 1, 1)]))]),
            ),
            (
                "uploads not in order",
                json!([known("B", 1, 1, json!([upload(2, 1, 1), upload(1, 1, 1)]))]),
            ),
            ("uploads null", json!([known("B", 1, 1, Json::Null)])),
            (
                "device id of 7 bytes",
                json!([[bytes(1, 7), "1", bytes(1, 8), "1", []]]),
            ),
            (
                "date null",
                json!([[device("B"), "1", bytes(1, 8), null, []]]),
            ),
            ("null", Json::Null),
            (
                "devices not in order",
                json!([known("C", 1, 1, none()), known("B", 1, 1, none())]),
            ),
            (
                "fingerprints not in order",
                json!([known("B", 1, 2, none()), known("B", 2, 1, none())]),
            ),
            (
                "fingerprint twice",
                json!([known("B", 1, 1, none()), known("B", 2, 1, none())]),
            ),
            (
                "files of a device not together",
                json!([
                    known("B", 1, 1, none()),
                    known("C", 1, 1, none()),
                    known("B", 1, 2, none())
                ]),
            ),
            ("this device", json!([known("A", 1, 1, none())])),
            (
                "without uploads",
                json!([[device("B"), "1", bytes(1, 8), "1"]]),
            ),
        ],
    );
    bodies.at(
        "notes 3",
        &small,
        "/5/3",
        &["0".into(), uint(MAX_TICK)],
        &[("2^63", uint(MAX_TICK + 1)), ("null", Json::Null)],
    );
    bodies.at(
        "notes 4",
        &small,
        "/5/4",
        &["0".into(), uint(u64::MAX)],
        &[("null", Json::Null), ("text", text("1"))],
    );
    // A moved notice only says something, but a wrong one is refused like all else.
    let good = [json!(["1", "0"]), json!(["2", uint(u64::MAX)])];
    bodies.at(
        "notes 6",
        &small,
        "/5/6",
        &good,
        &[
            ("kind 0", json!(["0", "1"])),
            ("kind 3", json!(["3", "1"])),
            ("without a date", json!(["1"])),
            ("date null", json!(["1", null])),
            ("with 3 parts", json!(["1", "1", "1"])),
            ("null", Json::Null),
        ],
    );
    bodies.at(
        "notes 7",
        &small,
        "/5/7",
        &[json!(["1", bytes(0, 32)])],
        &[
            ("sequence 0", json!(["0", bytes(1, 32)])),
            ("digest of 8 bytes", json!(["1", bytes(1, 8)])),
            ("digest of 31 bytes", json!(["1", bytes(1, 31)])),
            ("without a digest", json!(["1"])),
            ("only the digest", bytes(1, 32)),
            ("null", Json::Null),
        ],
    );
    bodies.at("notes 16", &small, "/5/16", &[Json::Null], &[]);
}

/// A minimum reader version above 1: what this version does not know is left out.
fn newer(bodies: &mut Bodies) {
    let small = small();
    let later = json!(["4", "t:anything", null]);
    let one = with_field(7, history("", [("A:5", text("x"), "")]));
    for (name, body, place, new) in [
        ("body key 6", &small, "/6", Json::Null),
        ("body key 15", &small, "/15", text("x")),
        ("notes key 8", &small, "/5/8", Json::Null),
        ("notes key 15", &small, "/5/15", text("x")),
        ("entry key 5", &one, "/3/0/1/5", Json::Null),
        ("entry key 16", &one, "/3/0/1/16", text("x")),
        (
            "unknown field of kind 4",
            &one,
            "/3/0/1/3/12",
            later.clone(),
        ),
        ("known field of kind 4", &one, "/3/0/1/3/1", later.clone()),
        (
            "known field of kind 4 without a second item",
            &one,
            "/3/0/1/3/1",
            json!(["4"]),
        ),
        (
            "known field of kind 4 with a stamp after the included list",
            &one,
            "/3/0/1/3/6",
            json!(["4", stamp("A:99"), "1"]),
        ),
        ("settings field 2 of kind 4", &small, "/1/2", later.clone()),
        (
            "setting of the greatest kind",
            &small,
            "/1/21",
            json!([uint(u64::MAX)]),
        ),
    ] {
        let input = Bodies::input(2, &encoded(&set(body, place, new)));
        bodies.0.gives(
            format!("newer, left out: {name}"),
            input,
            json!({ "value": body }),
        );
    }
    let input = Bodies::input(2, &encoded(&full()));
    let name = "newer: unknown parts that everybody keeps are still there";
    bodies.0.gives(name, input, json!({ "value": full() }));
    for (name, body) in [
        ("step 2: key 0", set(&small, "/0", Json::Null)),
        ("step 4: notes with key 5", set(&small, "/5/5", json!([]))),
        (
            "step 8: vault name null",
            setting(1, single("A:2", Json::Null)),
        ),
        ("step 8: field without a kind", with_field(11, json!([]))),
    ] {
        bodies.refused_with(2, &format!("newer, {name}"), &body, InvalidContents);
    }
}
