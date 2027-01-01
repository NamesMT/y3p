//! Section 6 of merging.md: what each edit writes, and what else a client reads out of a vault.

use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use y3p_core::Error::{
    self, ClockExhausted, InvalidValue, NeedsNewerVersion, NotAllowedForType, NotFound,
    PasswordTooShort, ReadOnly, TooLarge,
};

use crate::cases::{Cases, with};
use crate::contents::{
    bytes, device, empty, entry, history, items, list, mark, record, set, shared, single, stamp,
    text, trashed,
};
use crate::example;
use crate::output::hex;
use crate::vaults::{
    empty_kit, file, id, kit_slot, known, known_backup, later_password, note, notes_at,
    password_slot, plain, with_marks, with_slots,
};

const AREA: &str = "edit";
const DAY: u64 = 86_400_000;
const MAX_TICK: u64 = (1 << 63) - 1;

/// The entry of most cases.
fn e() -> Json {
    bytes(0x0e, 16)
}

/// The same, outside of CBOR values.
fn e_id() -> String {
    plain(&e()).to_owned()
}

/// An edit on device A while its clock looks wrong. So each new tick is one more than `last`, as
/// in the examples of the spec, and the date is 1000.
struct On {
    shared: Json,
    last: u64,
    more: Json,
}

fn on(shared: Json, last: u64) -> On {
    let more = json!({ "time_ms": "1000", "clock_wrong": true });
    On { shared, last, more }
}

impl On {
    /// On another device than A.
    fn by(self, device: &str, action: Json) -> Json {
        let vault = file(device, 4, 1, &self.shared, &notes_at(self.last, 0));
        with(self.more, json!({ "vault": vault, "do": action }))
    }

    fn does(self, action: Json) -> Json {
        self.by("A", action)
    }

    fn with_vault(self, more: Json, action: Json) -> Json {
        let mut input = self.does(action);
        input["vault"] = with(input["vault"].take(), more);
        input
    }
}

fn only(entry: Json) -> Json {
    shared([(&e(), entry)], [])
}

fn change(changes: Json) -> Json {
    json!({ "change": { "id": e_id(), "changes": changes } })
}

fn set_field(field: u64, value: Json) -> Json {
    json!({ "field": field, "value": value })
}

fn website(address: &str, value: Json) -> Json {
    json!({ "address": address, "value": value })
}

fn field_of(number: u64) -> String {
    format!("/shared/3/0/1/3/{number}")
}

pub fn edit() -> Cases {
    let mut cases = Cases::default();
    new_entries(&mut cases);
    writing(&mut cases);
    order_of_checks(&mut cases);
    limits(&mut cases);
    versions(&mut cases);
    trash(&mut cases);
    importing(&mut cases);
    names_and_devices(&mut cases);
    passwords_and_kits(&mut cases);
    new_vaults(&mut cases);
    crate::site_passkeys::editing(&mut cases);
    crate::recovery_codes::editing(&mut cases);
    cases
}

fn add(kind: u64, changes: Json) -> Json {
    json!({ "add": { "id": e_id(), "type": kind, "changes": changes } })
}

fn new_entries(cases: &mut Cases) {
    let code = json!([bytes(1, 20), "1", "6", "30"]);
    let all = json!([
        set_field(6, code.clone()),
        website("https://bb.example", "0".into()),
        set_field(1, text("Mail")),
        website("https://a.example", "1".into()),
        set_field(4, "359".into()),
        set_field(2, text("me")),
        set_field(5, text("a\nb")),
        set_field(3, text("mail")),
    ]);
    // Ticks in the order of the fields, and the shorter address first.
    let expect = record([
        (1, single("A:11", text("Mail"))),
        (2, single("A:12", text("me"))),
        (3, single("A:13", text("mail"))),
        (4, single("A:14", "359".into())),
        (5, history("", [("A:15", text("a\nb"), "")])),
        (6, history("", [("A:16", code, "")])),
        (
            10,
            items([
                (text("https://a.example"), "A:17", "1".into()),
                (text("https://bb.example"), "A:18", "0".into()),
            ]),
        ),
    ]);
    let hand = json!({ "/shared/3/0/1": entry(1, "A:18", expect), "/notes/3": "18" });
    let name = "new entry, a code with every field";
    cases.runs(AREA, name, on(empty(), 10).does(add(1, all)), hand);

    let password = json!([set_field(7, text("x")), set_field(2, Json::Null)]);
    let expect = record([
        (2, single("A:11", Json::Null)),
        (7, history("", [("A:12", text("x"), "")])),
    ]);
    let hand = json!({ "/shared/3/0/1": entry(2, "A:12", expect) });
    let name = "new entry, a password, and an account that is null";
    cases.runs(AREA, name, on(empty(), 10).does(add(2, password)), hand);

    let token = json!([set_field(9, "20000".into()), set_field(8, text("t"))]);
    let expect = record([
        (8, history("", [("A:11", text("t"), "")])),
        (9, single("A:12", "20000".into())),
    ]);
    let hand = json!({ "/shared/3/0/1": entry(3, "A:12", expect) });
    let name = "new entry, a token with a day";
    cases.runs(AREA, name, on(empty(), 10).does(add(3, token)), hand);

    let hand = json!({ "/shared/3/0/1": entry(2, "", json!({})), "/notes": null });
    let name = "new entry, without a value";
    cases.runs(AREA, name, on(empty(), 10).does(add(2, json!([]))), hand);

    let mut input = on(empty(), 10).does(add(2, json!([set_field(1, text("x"))])));
    input.as_object_mut().unwrap().remove("clock_wrong");
    let hand = json!({ "/notes/3": "65536000", "/notes/4": "1000" });
    cases.runs(AREA, "new entry, while the clock looks right", input, hand);
}

/// An entry with a name, an account and one website, by A.
fn mail() -> Json {
    let fields = record([
        (1, single("A:1", text("Mail"))),
        (2, single("A:2", text("me"))),
        (
            10,
            items([
                (text("https://a.example"), "A:3", "0".into()),
                (text("https://b.example"), "A:4", Json::Null),
            ]),
        ),
    ]);
    only(entry(2, "A:4", fields))
}

fn writing(cases: &mut Cases) {
    let mut writes = |name: &str, changes: Json, hand: Json| {
        cases.runs(AREA, name, on(mail(), 10).does(change(changes)), hand);
    };
    writes(
        "set a single value",
        json!([set_field(1, text("Post"))]),
        json!({ (field_of(1)): single("A:11", text("Post")), "/shared/3/0/1/2": list("A:11") }),
    );
    writes(
        "set a value to null",
        json!([set_field(2, Json::Null)]),
        json!({ (field_of(2)): single("A:11", Json::Null) }),
    );
    writes(
        "write the value that is there",
        json!([set_field(1, text("Mail"))]),
        json!({ (field_of(1)): single("A:11", text("Mail")), "/notes/3": "11" }),
    );
    let site = |place: usize| format!("{}/1/{place}", field_of(10));
    writes(
        "change a website",
        json!([website("https://a.example", "1".into())]),
        json!({ (site(0)): [text("https://a.example"), stamp("A:11"), "1"] }),
    );
    writes(
        "add a website that was removed",
        json!([website("https://b.example", "0".into())]),
        json!({ (site(1)): [text("https://b.example"), stamp("A:11"), "0"] }),
    );
    writes(
        "remove a website",
        json!([website("https://a.example", Json::Null)]),
        json!({ (site(0)): [text("https://a.example"), stamp("A:11"), null] }),
    );
    writes(
        "several values: by field number, then by the encoded address",
        json!([
            website("https://aa.example", "0".into()),
            set_field(7, text("x")),
            website("https://c.example", "0".into()),
            set_field(1, text("Post")),
        ]),
        json!({
            (field_of(1)): single("A:11", text("Post")),
            (field_of(7)): history("", [("A:12", text("x"), "")]),
            (site(2)): [text("https://c.example"), stamp("A:13"), "0"],
            (site(3)): [text("https://aa.example"), stamp("A:14"), "0"],
            "/shared/3/0/1/2": list("A:14"),
        }),
    );
    let by_b = on(mail(), 10).by("B", change(json!([set_field(1, text("Post"))])));
    let hand = json!({ "/shared/3/0/1/2": list("A:4 B:11") });
    cases.runs(AREA, "another device: its own stamp", by_b, hand);
}

fn order_of_checks(cases: &mut Cases) {
    let good = || json!([set_field(1, text("x"))]);
    let mut stops = |name: &str, input: Json, error: Error| {
        cases.stops(AREA, name, input, error);
    };
    let unknown = |changes: Json| {
        let id = plain(&bytes(9, 16)).to_owned();
        json!({ "change": { "id": id, "changes": changes } })
    };
    let removed = json!({ "removed": true });
    stops(
        "check 1 before 2: a removed device",
        on(mail(), 10).with_vault(removed.clone(), unknown(good())),
        ReadOnly,
    );
    let marked = with_marks(&mail(), &[("A", 1, 5)]);
    let input = on(marked, 10).does(change(good()));
    stops("check 1: the vault itself has the removal", input, ReadOnly);
    let newer = json!({ "min_reader": 2 });
    let input = on(mail(), 10).with_vault(newer, change(good()));
    stops("check 1: a file for a newer version", input, ReadOnly);
    let token = json!([set_field(8, text("x"))]);
    let input = on(mail(), 10).does(unknown(token.clone()));
    stops("check 2 before 3: no such entry", input, NotFound);
    let gone = only(trashed(entry(2, "A:4", json!({})), 9, "A:4"));
    let input = on(gone, 10).does(change(token));
    stops("check 2 before 3: in the trash", input, NotFound);

    let removes = website("https://none.example", Json::Null);
    let too_much = json!([set_field(8, text("x")), removes]);
    let input = on(mail(), 10).does(change(too_much));
    stops(
        "check 3 before 4: a token in a password",
        input,
        NotAllowedForType,
    );
    let later = |fields| only(entry(9, "A:4", fields));
    let input = on(later(json!({})), 10).does(change(good()));
    stops("check 3: an unknown type", input, NotAllowedForType);
    let long = json!({ "repeat": "x", "times": 1025 });
    let both = json!([removes, set_field(1, long.clone())]);
    let input = on(mail(), 10).does(change(both));
    stops("check 4 before 6: no such website", input, NotFound);
    let twice = json!([website("https://b.example", Json::Null)]);
    let input = on(mail(), 10).does(change(twice));
    stops("check 4: the website is removed already", input, NotFound);
    let input = on(mail(), 10).does(change(json!([])));
    stops("check 5: no value", input, InvalidValue);
    let twice = json!([set_field(1, text("x")), set_field(1, long.clone())]);
    let input = on(mail(), 10).does(change(twice));
    stops(
        "check 5 before 6: the same field twice",
        input,
        InvalidValue,
    );
    let site = |value: &str| website("https://c.example", value.into());
    let input = on(mail(), 10).does(change(json!([site("0"), site("1")])));
    stops("check 5: the same website twice", input, InvalidValue);
    let bad = json!([set_field(1, long.clone()), set_field(4, "360".into())]);
    let input = on(mail(), 10).does(change(bad));
    stops("check 5 before 6: hue 360", input, InvalidValue);
    let input = on(mail(), MAX_TICK).does(change(json!([set_field(1, long)])));
    stops("check 6 before 7: a long name", input, TooLarge);
    let input = on(mail(), MAX_TICK).does(change(good()));
    stops("check 7: no tick is left", input, ClockExhausted);
    let two = json!([set_field(1, text("x")), set_field(2, text("y"))]);
    let input = on(mail(), MAX_TICK - 1).does(change(two));
    stops(
        "check 7: one tick is left for two values",
        input,
        ClockExhausted,
    );
    let code = |secret: usize| json!([bytes(1, secret), "1", "6", "30"]);
    for (name, value) in [
        ("empty secret", code(0)),
        ("secret of 129 bytes", code(129)),
        ("5 digits", json!([bytes(1, 20), "1", "5", "30"])),
        (
            "period of 301 seconds",
            json!([bytes(1, 20), "1", "6", "301"]),
        ),
    ] {
        let input = on(empty(), 10).does(add(1, json!([set_field(6, value)])));
        stops(&format!("check 5: {name}"), input, InvalidValue);
    }
}

fn limits(cases: &mut Cases) {
    let long = |times: u64| json!({ "repeat": "x", "times": times });
    let all = [(1, 1, 1024), (1, 2, 1024), (1, 3, 64), (2, 7, 4096)];
    for (kind, field, most) in all {
        let change = |times| add(kind, json!([set_field(field, long(times))]));
        let name = format!("field {field}: as long as allowed");
        let hand = json!({ "/notes/3": "11" });
        cases.runs(AREA, name, on(empty(), 10).does(change(most)), hand);
        let name = format!("field {field}: one byte too long");
        let input = on(empty(), 10).does(change(most + 1));
        cases.stops(AREA, name, input, TooLarge);
    }
    for (kind, field) in [(1, 5), (3, 8)] {
        let action = add(kind, json!([set_field(field, long(65_537))]));
        let name = format!("field {field}: one byte too long");
        cases.stops(AREA, name, on(empty(), 10).does(action), TooLarge);
    }
    let bytes_count = json!({ "repeat": "\u{e9}", "times": 513 });
    let action = add(1, json!([set_field(1, bytes_count)]));
    let name = "text is measured in bytes of UTF-8";
    cases.stops(AREA, name, on(empty(), 10).does(action), TooLarge);
    let long_address = |times: u64| json!([{ "address": long(times), "value": "0" }]);
    let input = on(empty(), 10).does(add(2, long_address(2048)));
    cases.runs(AREA, "website: as long as allowed", input, json!({}));
    let input = on(empty(), 10).does(add(2, long_address(2049)));
    cases.stops(AREA, "website: one byte too long", input, TooLarge);

    // 100 websites, and one that was removed.
    let address = |number: usize| text(&format!("https://{number:03}.example"));
    let mut sites: Vec<_> = (0..100)
        .map(|number| json!([address(number), stamp("A:4"), "0"]))
        .collect();
    sites.push(json!([address(100), stamp("A:4"), null]));
    let full = only(entry(2, "A:4", record([(10, json!(["3", sites]))])));
    let input = |changes: Json| on(full.clone(), 10).does(change(changes));
    let site = |number: usize, value: Json| {
        let address = format!("https://{number:03}.example");
        website(&address, value)
    };
    let name = "websites: number 101";
    cases.stops(AREA, name, input(json!([site(200, "0".into())])), TooLarge);
    let name = "websites: number 101 was removed before";
    cases.stops(AREA, name, input(json!([site(100, "0".into())])), TooLarge);
    let name = "websites: one goes and another one comes";
    let swap = json!([site(200, "0".into()), site(7, Json::Null)]);
    cases.runs(AREA, name, input(swap), json!({ "/notes/3": "12" }));
    let name = "websites: changing one of 100";
    let changed = json!([site(7, "1".into())]);
    cases.runs(AREA, name, input(changed), json!({ "/notes/3": "11" }));
}

fn password(field: Json, included: &str) -> Json {
    only(entry(2, included, record([(7, field)])))
}

fn versions(cases: &mut Cases) {
    let write = |value: &str| change(json!([set_field(7, text(value))]));
    let history_at = field_of(7);

    // The examples of section 6.
    let row = |device: &str, tick: u64, seen: String| {
        json!([
            stamp(&format!("{device}:{tick}")),
            text(&tick.to_string()),
            list(&seen)
        ])
    };
    let of_a = |tick: u64| {
        let seen = if tick == 1 {
            String::new()
        } else {
            format!("A:{}", tick - 1)
        };
        row("A", tick, seen)
    };
    let eleven: Vec<_> = (1..=11).map(of_a).collect();
    let before = password(json!(["1", [], eleven]), "A:11");
    let twelve: Vec<_> = (2..=12).map(of_a).collect();
    let hand = json!({ (history_at.clone()): ["1", list("A:1"), twelve] });
    let name = "merging.md 6: trimming, the 12th password";
    cases.runs(AREA, name, on(before, 11).does(write("12")), hand);

    let mut rows = vec![row("B", 2, String::new())];
    rows.extend((3..=13).map(|tick| {
        row(
            "A",
            tick,
            if tick == 3 {
                String::new()
            } else {
                format!("A:{}", tick - 1)
            },
        )
    }));
    let before = password(json!(["1", [], rows.clone()]), "A:13 B:2");
    rows.remove(1);
    rows.push(row("A", 14, "A:13 B:2".to_owned()));
    let after = json!(["1", list("A:3"), rows.clone()]);
    let hand = json!({ (history_at.clone()): after });
    let name = "merging.md 6: an open version stays";
    cases.runs(AREA, name, on(before, 13).does(write("14")), hand);
    let before = password(after, "A:14 B:2");
    let hand = json!({ (format!("{history_at}/1")): list("A:4 B:2") });
    let name = "merging.md 6: the next write clears it";
    cases.runs(AREA, name, on(before, 14).does(write("15")), hand);

    // The history that section 3 follows.
    let old = ("A:5", text("old"), "");
    let red = ("A:8", text("red"), "A:5");
    let blue = ("B:9", text("blue"), "A:5");
    let conflict = history("", [old.clone(), red.clone(), blue.clone()]);
    let conflict = password(conflict, "A:8 B:9");
    let picked = ("B:12", text("red"), "A:8 B:9");
    let four = history("", [old, red, blue, picked.clone()]);
    let pick =
        |version: &str| json!({ "pick": { "id": e_id(), "field": 7, "version": stamp(version) } });
    let hand = json!({ (history_at.clone()): four });
    let name = "merging.md 3: history, step 4, picking";
    let input = on(conflict.clone(), 11).by("B", pick("A:8"));
    cases.runs(AREA, name, input, hand);
    let clear = |field: u64| json!({ "clear": { "id": e_id(), "field": field } });
    let cleared = history("A:8 B:9", [picked]);
    let hand = json!({
        (history_at.clone()): cleared,
        "/shared/3/0/1/2": list("A:8 B:13"),
        "/notes/3": "13",
    });
    let name = "merging.md 3: history, step 5, clearing";
    let input = on(password(four, "A:8 B:12"), 12).by("B", clear(7));
    cases.runs(AREA, name, input, hand);
    let hand = json!({ (format!("{history_at}/2/1/2")): list("A:8 B:12") });
    let name = "merging.md 6: the seen list after clearing";
    let input = on(password(cleared, "A:8 B:13"), 13).does(write("new"));
    cases.runs(AREA, name, input, hand);

    let name = "pick the current version: ends the conflict";
    let hand = json!({ (format!("{history_at}/2/3")): [stamp("A:12"), "t:blue", list("A:8 B:9")] });
    cases.runs(AREA, name, on(conflict.clone(), 11).does(pick("B:9")), hand);
    let name = "pick a version that is not there";
    let input = on(conflict.clone(), 11).does(pick("B:8"));
    cases.stops(AREA, name, input, NotFound);
    let wrong_type = json!({ "pick": { "id": e_id(), "field": 8, "version": stamp("B:8") } });
    let name = "pick in a field of another type";
    let input = on(conflict.clone(), 11).does(wrong_type);
    cases.stops(AREA, name, input, NotAllowedForType);
    let long = "x".repeat(5000);
    let too_long = password(history("", [("A:5", text(&long), "")]), "A:5");
    let code = |digits: &str| json!([bytes(1, 20), "1", digits, "30"]);
    let codes = history("", [("A:5", code("6"), ""), ("A:8", code("8"), "A:5")]);
    let beside = only(entry(2, "A:8", record([(6, codes)])));
    let on_code = |edit: Json| on(beside.clone(), 11).does(edit);
    let pick_code = json!({ "pick": { "id": e_id(), "field": 6, "version": stamp("A:5") } });
    let hand = json!({ "/shared/3/0/1/3/6/2/2": [stamp("A:12"), code("6"), list("A:8")] });
    let name = "pick a one-time code beside a password";
    cases.runs(AREA, name, on_code(pick_code), hand);
    let hand = json!({ "/shared/3/0/1/3/6": history("A:5", [("A:8", code("8"), "A:5")]) });
    let name = "clear the one-time codes beside a password";
    cases.runs(AREA, name, on_code(clear(6)), hand);
    let name = "write a one-time code beside a password";
    let input = on_code(change(json!([set_field(6, code("6"))])));
    cases.stops(AREA, name, input, NotAllowedForType);
    let name = "pick a value that is over the limit";
    cases.runs(
        AREA,
        name,
        on(too_long, 11).does(pick("A:5")),
        json!({ "/notes/3": "12" }),
    );

    let nothing = |cases: &mut Cases, name: &str, shared: Json, field: u64| {
        let input = on(shared, 11).does(clear(field));
        let result = cases.runs(AREA, name, input, json!({}));
        assert_eq!(result, json!({}), "{name}");
    };
    let one = password(history("", [("A:5", text("x"), "")]), "A:5");
    nothing(cases, "clear, nothing is replaced: no tick", one.clone(), 7);
    nothing(cases, "clear, no such field: no tick", one.clone(), 5);
    let two = history("", [("A:5", text("x"), ""), ("B:6", text("y"), "")]);
    nothing(
        cases,
        "clear, only open versions: no tick",
        password(two, "A:5 B:6"),
        7,
    );
    let name = "clear a field of another type";
    cases.stops(AREA, name, on(one, 11).does(clear(8)), NotAllowedForType);
    let name = "clear, open versions stay";
    let hand = json!({ (history_at.clone()): history("A:5", [
        ("A:8", text("red"), "A:5"),
        ("B:9", text("blue"), "A:5"),
    ]) });
    cases.runs(AREA, name, on(conflict, 11).does(clear(7)), hand);
    let last = history("", [("A:5", text("x"), ""), ("A:6", text("y"), "A:5")]);
    let name = "clear, no tick is left";
    let input = on(password(last, "A:6"), MAX_TICK).does(clear(7));
    cases.stops(AREA, name, input, ClockExhausted);
}

fn trash(cases: &mut Cases) {
    let action = |name: &str| json!({ name: e_id() });
    let fields = || record([(1, single("A:5", text("x")))]);
    let live = only(entry(2, "A:5", fields()));
    let in_trash = |date: u64, trash: &str| only(trashed(entry(2, "A:5", fields()), date, trash));
    let trash_at = "/shared/3/0/1/4";

    let name = "merging.md 5: trash, step 1";
    let hand = json!({ (trash_at): ["1000", list("A:5")], "/notes": null });
    cases.runs(
        AREA,
        name,
        on(live.clone(), 6).by("B", action("trash")),
        hand,
    );
    let renamed = trashed(entry(2, "A:8", fields()), 1000, "A:5");
    let mut again = on(only(renamed), 8).by("B", action("trash"));
    again["time_ms"] = "1500".into();
    let hand = json!({ (trash_at): ["1500", list("A:8")] });
    cases.runs(AREA, "merging.md 5: trash, step 4", again, hand);
    let earlier = trashed(entry(2, "A:8", fields()), 2000, "A:5 C:9");
    let name = "trash again: the later date, and both lists";
    let hand = json!({ (trash_at): ["2000", list("A:8 C:9")] });
    cases.runs(AREA, name, on(only(earlier), 9).does(action("trash")), hand);

    let trashes_in = |notes: Json, more: Json| {
        let vault = file("A", 4, 1, &live, &notes);
        let input = json!({ "vault": vault, "time_ms": "1000", "do": action("trash") });
        with(input, more)
    };
    let wrong = || json!({ "clock_wrong": true });
    let mut date = |name: &str, input: Json, date: u64| {
        let hand = json!({ (format!("{trash_at}/0")): date.to_string() });
        cases.runs(AREA, format!("trash date, {name}"), input, hand);
    };
    date("the clock", trashes_in(notes_at(6, 900), json!({})), 1000);
    date("notes 4", trashes_in(notes_at(6, 1100), wrong()), 1100);
    let other = file("B", 1, 2, &empty(), &notes_at(3, 1200));
    let knows = |record: Json| note(notes_at(6, 1100), "2", json!([record]));
    date(
        "another device",
        trashes_in(knows(known(&other)), wrong()),
        1200,
    );
    let backup = trashes_in(knows(known_backup(&other)), wrong());
    date("a backup", backup, 1200);
    let storage = |time: u64| json!({ "storage_ms": time.to_string(), "clock_wrong": true });
    date(
        "storage time",
        trashes_in(notes_at(6, 1100), storage(1300)),
        1300,
    );
    let far = 1000 + 2 * DAY;
    let input = trashes_in(notes_at(6, 1100), json!({ "storage_ms": far.to_string() }));
    date(
        "storage time while it makes the clock look wrong",
        input,
        far,
    );

    let name = "trash an entry that is there already";
    let input = on(in_trash(9, "A:5"), 6).does(action("trash"));
    cases.stops(AREA, name, input, NotFound);
    let name = "trash an entry of an unknown type";
    let input = on(only(entry(9, "A:5", json!({}))), 6).does(action("trash"));
    cases.runs(
        AREA,
        name,
        input,
        json!({ (trash_at): ["1000", list("A:5")] }),
    );

    let hand = json!({
        "/shared/3/0/1/2": list("A:5 B:9"),
        (trash_at): ["1000", list("A:5")],
        "/notes/3": "9",
    });
    let name = "merging.md 6: restoring";
    let input = on(in_trash(1000, "A:5"), 8).by("B", action("restore"));
    cases.runs(AREA, name, input, hand);
    let hand = json!({ "/shared/3": [], "/shared/4": [[e(), list("A:5")]], "/notes": null });
    let name = "merging.md 5: erase, step 1";
    let input = on(in_trash(1000, "A:5"), 8).by("B", action("erase"));
    cases.runs(AREA, name, input, hand);
    let name = "erase while no tick is left";
    let input = on(in_trash(1000, "A:5"), MAX_TICK).does(action("erase"));
    cases.runs(
        AREA,
        name,
        input,
        json!({ "/shared/4": [[e(), list("A:5")]] }),
    );
    for what in ["restore", "erase"] {
        let name = format!("{what} an entry that is not in the trash");
        let input = on(live.clone(), 6).does(action(what));
        cases.stops(AREA, name, input, NotAllowedForType);
        let name = format!("{what} an entry that is not there");
        cases.stops(AREA, name, on(empty(), 6).does(action(what)), NotFound);
    }
}

fn importing(cases: &mut Cases) {
    let new = |id: u8, kind: u64, changes: Json| json!({ "id": hex(&[id; 16]), "type": kind, "changes": changes });
    let first = new(
        9,
        2,
        json!([set_field(7, text("x")), set_field(1, text("One"))]),
    );
    let second = new(3, 3, json!([set_field(8, text("t"))]));
    let hand = json!({
        "/shared/3/0/1": entry(3, "A:13", record([(8, history("", [("A:13", text("t"), "")]))])),
        "/shared/3/1/1/2": list("A:12"),
        "/notes/3": "13",
    });
    let list_ = json!([first, second.clone()]);
    let name = "import, ticks in the order of the list";
    cases.runs(
        AREA,
        name,
        on(empty(), 10).does(json!({ "import": list_ })),
        hand,
    );
    let name = "import, an empty list";
    let result = cases.runs(
        AREA,
        name,
        on(empty(), 10).does(json!({ "import": [] })),
        json!({}),
    );
    assert_eq!(result, json!({}));
    let long = set_field(1, json!({ "repeat": "x", "times": 1025 }));
    let too_long = new(4, 2, json!([long.clone()]));
    let wrong = new(5, 2, json!([set_field(8, text("t"))]));
    let list_ = json!([second.clone(), too_long, wrong]);
    let name = "import, the first failure in the list decides";
    cases.stops(
        AREA,
        name,
        on(empty(), 10).does(json!({ "import": list_ })),
        TooLarge,
    );
    let name = "import, not enough ticks";
    let list_ = json!([second, new(4, 3, json!([set_field(8, text("u"))]))]);
    let input = on(empty(), MAX_TICK - 1).does(json!({ "import": list_ }));
    cases.stops(AREA, name, input, ClockExhausted);

    // What is there already.
    let code = |secret: u8, digits: &str| json!([bytes(secret, 20), "1", digits, "30"]);
    let site = |address: &str, value: Json| items([(text(address), "A:4", value)]);
    let with_password = |name: &str, account: &str, value: &str, more: Option<Json>| {
        let mut fields = record([
            (1, single("A:1", text(name))),
            (2, single("A:2", text(account))),
            (
                7,
                history("", [("A:2", text("old"), ""), ("A:3", text(value), "A:2")]),
            ),
        ]);
        if let Some(sites) = more {
            fields["10"] = sites;
        }
        entry(2, "A:4", fields)
    };
    let ids: Vec<_> = (1..=7).map(|byte| bytes(byte, 16)).collect();
    let here = |byte: u8| hex(&[byte; 16]);
    let token = |value: &str| {
        entry(
            3,
            "A:4",
            record([(8, history("", [("A:4", text(value), "")]))]),
        )
    };
    let vault = shared(
        [
            (
                &ids[0],
                entry(
                    1,
                    "A:4",
                    record([(6, history("", [("A:4", code(1, "6"), "")]))]),
                ),
            ),
            (
                &ids[1],
                with_password(
                    "Mail",
                    "Me@x",
                    "p",
                    Some(site("https://a.example", "0".into())),
                ),
            ),
            (
                &ids[2],
                with_password("Shop", "", "q", Some(site("https://b.example", Json::Null))),
            ),
            (&ids[3], trashed(token("t"), 9, "A:4")),
            (&ids[4], token("t")),
            (&ids[5], trashed(token("u"), 9, "A:4")),
            (&ids[6], with_password("Two", "", "r", None)),
        ],
        [],
    );
    let find = |kind: u64, changes: Json| json!({ "type": kind, "changes": changes });
    let secret = |field: u64, value: &str| set_field(field, text(value));
    let name_of = |name: &str| set_field(1, text(name));
    let me = |account: &str| set_field(2, text(account));
    let a_site = |value: &str| website("https://a.example", value.into());
    let same = |byte: u8| json!({ "same": here(byte) });
    let same_name = |byte: u8| json!({ "same_name": here(byte) });
    let all = [
        (
            "one-time code",
            find(1, json!([set_field(6, code(1, "6"))])),
            same(1),
        ),
        (
            "other digits: only the name fits",
            find(1, json!([set_field(6, code(1, "8"))])),
            same_name(1),
        ),
        (
            "password, account in another case and another value of the website",
            find(
                2,
                json!([secret(7, "p"), me(" me@X\t"), name_of("Else"), a_site("1")]),
            ),
            same(2),
        ),
        (
            "password without its website",
            find(2, json!([secret(7, "p"), me("me@x")])),
            json!("no"),
        ),
        (
            "removed websites do not count",
            find(2, json!([secret(7, "q"), name_of("shop")])),
            same(3),
        ),
        (
            "without a website the name counts",
            find(2, json!([secret(7, "q"), name_of("x")])),
            json!("no"),
        ),
        (
            "an earlier version does not count",
            find(2, json!([secret(7, "old"), name_of("two")])),
            same_name(7),
        ),
        (
            "the live one comes before the trash",
            find(3, json!([secret(8, "t")])),
            same(5),
        ),
        ("in the trash", find(3, json!([secret(8, "u")])), same(6)),
        (
            "no secret",
            find(2, json!([name_of("\u{ff34}\u{ff37}\u{ff2f}")])),
            same_name(7),
        ),
        (
            "a new one",
            find(3, json!([secret(8, "v"), name_of("a")])),
            json!("no"),
        ),
        (
            "repeated",
            find(3, json!([secret(8, "v"), name_of("b")])),
            json!({ "repeated": 10 }),
        ),
        (
            "cannot be added",
            find(2, json!([long])),
            json!({ "error": "TooLarge" }),
        ),
        (
            "another type",
            find(2, json!([secret(8, "v")])),
            json!({ "error": "NotAllowedForType" }),
        ),
        (
            "white space of Unicode",
            find(2, json!([name_of("\u{85}Mail\u{3000}"), me("me@x")])),
            same_name(2),
        ),
        (
            "U+FEFF is no white space",
            find(2, json!([name_of("\u{feff}Mail"), me("me@x")])),
            json!("no"),
        ),
    ];
    for (name, new, answer) in &all[..10] {
        let input = on(vault.clone(), 10).does(json!({ "find": [new] }));
        cases.runs(
            AREA,
            format!("find, {name}"),
            input,
            json!({ "/found/0": answer }),
        );
    }
    let list_: Json = all.iter().map(|(_, new, _)| new.clone()).collect();
    let answers: Json = all.iter().map(|(.., answer)| answer.clone()).collect();
    let input = on(vault.clone(), 10).does(json!({ "find": list_ }));
    let name = "find, a whole list";
    cases.runs(AREA, name, input, json!({ "/found": answers }));
    let input = on(vault, 10).with_vault(json!({ "removed": true }), json!({ "find": [] }));
    cases.stops(AREA, "find, on a removed device", input, ReadOnly);
}

fn names_and_devices(cases: &mut Cases) {
    let long = json!({ "repeat": "x", "times": 1025 });
    let hand = json!({ "/shared/1/1": single("A:11", text("Home")) });
    let input = on(empty(), 10).does(json!({ "rename_vault": "Home" }));
    cases.runs(AREA, "vault name", input, hand);
    let input = on(empty(), 10).does(json!({ "rename_vault": long }));
    cases.stops(AREA, "vault name of 1,025 bytes", input, TooLarge);
    let hand = json!({ "/shared/2": [[device("A"), { "1": single("A:11", text("Laptop")) }]] });
    let input = on(empty(), 10).does(json!({ "rename_device": "Laptop" }));
    cases.runs(AREA, "device name, without a record", input, hand);
    let input = on(empty(), 10).does(json!({ "rename_device": long }));
    cases.stops(AREA, "device name of 1,025 bytes", input, TooLarge);

    let remove = |device: &str| json!({ "remove_device": id(device) });
    let removal = |sequence: &str, short: Json, date: &str| mark(json!([sequence, short, date]));
    let name = "remove this device";
    cases.stops(
        AREA,
        name,
        on(empty(), 10).does(remove("A")),
        NotAllowedForType,
    );
    let hand = json!({
        "/shared/2": [[device("B"), { "4": removal("0", bytes(0, 8), "1000") }]],
        "/notes": null,
    });
    let name = "remove a device of which nothing is known";
    cases.runs(AREA, name, on(empty(), 10).does(remove("B")), hand);

    let record = |sequence: &str, byte: u8| json!([device("B"), sequence, bytes(byte, 8), "5", []]);
    let knows = |records: Json| note(notes_at(10, 0), "2", records);
    let removes = |shared: &Json, notes: Json| {
        json!({
            "vault": file("A", 4, 1, shared, &notes),
            "time_ms": "1000",
            "do": remove("B"),
        })
    };
    let mark_at = "/shared/2/0/1/4";
    let several = json!([
        record("7", 1),
        record("6", 2),
        record("7", 3),
        record("0", 9)
    ]);
    let hand = json!({ (mark_at): removal("7", bytes(3, 8), "1000") });
    let name = "remove, the greatest sequence, then the greatest fingerprint, never a backup";
    cases.runs(AREA, name, removes(&empty(), knows(several)), hand);
    let hand = json!({ (mark_at): removal("0", bytes(0, 8), "1000") });
    let name = "remove, only a backup is known";
    cases.runs(
        AREA,
        name,
        removes(&empty(), knows(json!([record("0", 9)]))),
        hand,
    );
    let mut marked = empty();
    let old = removal("7", bytes(1, 8), "900");
    marked["2"] = json!([[device("B"), { "4": old }]]);
    let hand = json!({ (mark_at): removal("9", bytes(2, 8), "900") });
    let name = "remove again, a newer file: the earlier date";
    cases.runs(
        AREA,
        name,
        removes(&marked, knows(json!([record("9", 2)]))),
        hand,
    );
    marked["2"][0][1]["4"] = removal("7", bytes(1, 8), "2000");
    let hand = json!({ (mark_at): removal("7", bytes(1, 8), "1000") });
    let name = "remove again, the old mark is greater and later";
    cases.runs(
        AREA,
        name,
        removes(&marked, knows(json!([record("6", 2)]))),
        hand,
    );
    let name = "remove, no tick is needed";
    let hand = json!({ (mark_at): removal("0", bytes(0, 8), "1000") });
    cases.runs(AREA, name, on(empty(), MAX_TICK).does(remove("B")), hand);
}

/// The random values of a new password slot.
fn password_random() -> Json {
    json!({
        "setting": 2,
        "hash_salt": hex(&example::up::<16>(0x60)),
        "slot_salt": hex(&example::up::<32>(0x70)),
        "nonce": hex(&example::up::<24>(0x90)),
    })
}

fn normal_kit() -> Json {
    json!({
        "type": 1,
        "recovery_code": hex(&example::recovery_code()),
        "slot_salt": hex(&example::up::<32>(0xb0)),
        "nonce": hex(&example::up::<24>(0xd0)),
        "random": "07130317",
    })
}

fn passwords_and_kits(cases: &mut Cases) {
    let new = |password: &str| {
        let new = with(password_random(), json!({ "password": password }));
        json!({ "change_password": new })
    };
    let name = "change the password";
    let result = cases.runs(
        AREA,
        name,
        on(empty(), 10).does(new(example::PASSWORD)),
        json!({ "/shared": null, "/notes/3": "11" }),
    );
    // The new stamp, and setting 2.
    let slots = result["slots"].as_str().unwrap();
    let start = format!("01{}{:016x}{}000000b902", "00".repeat(16), 11, id("A"));
    assert!(slots.starts_with(&start), "{slots}");
    let name = "change the password to one that is too short";
    cases.stops(
        AREA,
        name,
        on(empty(), 10).does(new("abc")),
        PasswordTooShort,
    );
    let name = "change the password on a removed device";
    let input = on(empty(), 10).with_vault(json!({ "removed": true }), new("abcd"));
    cases.stops(AREA, name, input, ReadOnly);

    let kit = |kit: Json| json!({ "new_kit": kit });
    let slots = [later_password("B", 9, &[3; 200]), empty_kit("A", 1)];
    let later = json!({ "slots": hex(&slots.concat()) });
    let on_later = |action: Json| on(empty(), 10).with_vault(later.clone(), action);
    let name = "change the password, in place of one of a later version";
    let hand = json!({ "/shared": null, "/notes/3": "11" });
    let result = cases.runs(AREA, name, on_later(new("abcd")), hand);
    assert!(result["slots"].as_str().unwrap().starts_with(&start));
    let name = "new strict kit, and the password slot is one of a later version";
    let strict = kit(json!({ "type": 2, "random": "07130317" }));
    cases.stops(AREA, name, on_later(strict), NeedsNewerVersion);
    let name = "new normal kit, and the password slot is one of a later version";
    let hand = json!({ "/shared/1/3/1/0/1": stamp("A:12") });
    cases.runs(AREA, name, on_later(kit(normal_kit())), hand);

    let name = "new normal kit";
    let result = cases.runs(
        AREA,
        name,
        on(empty(), 10).does(kit(normal_kit())),
        json!({
            "/shared/1/3/1/0/1": stamp("A:12"),
            "/shared/1/3/1/0/2": ["t:7K3Q", "1", "1000"],
        }),
    );
    // The key of the item is the hash of what is in the new slot, whose stamp comes first.
    let slots = crate::notation::unhex(result["slots"].as_str().unwrap());
    let contents = &slots[slots.len() - 168..];
    let hash = format!("h:{}", hex(&Sha256::digest(contents)));
    assert_eq!(result.pointer("/shared/1/3/1/0/0").unwrap(), &hash);
    assert_eq!(
        slots[slots.len() - 188..slots.len() - 180],
        11_u64.to_be_bytes()
    );

    let nothing = format!("h:{}", hex(&Sha256::digest([])));
    let earlier = items([
        (bytes(1, 32), "A:3", json!(["t:AAAA", "1", "5"])),
        (nothing.clone().into(), "A:4", json!(["t:BBBB", "2", "6"])),
    ]);
    let before = set(&empty(), "/1/3", earlier);
    let hand = json!({
        "/shared/1/3/1/0/2/0": "t:AAAA",
        "/shared/1/3/1/1": [nothing, stamp("A:12"), ["t:7K3Q", "2", "1000"]],
        "/shared/1/3/1/2": null,
    });
    let strict = kit(json!({ "type": 2, "random": "07130317" }));
    let name = "new strict kit, in place of an earlier one";
    cases.runs(AREA, name, on(before.clone(), 10).does(strict), hand);

    let look = |shared: &Json, slot: Vec<u8>| {
        let vault = file("A", 4, 1, shared, &notes_at(10, 0));
        let vault = with_slots(vault, &[password_slot("A", 1, 0), slot]);
        json!({ "vault": vault, "do": { "look_up_kit": true } })
    };
    let name = "current kit, a strict one";
    let empty_slot = crate::vaults::empty_kit("A", 1);
    let hand = json!({ "/kit": ["t:BBBB", "2", "6"] });
    cases.runs(AREA, name, look(&before, empty_slot.clone()), hand);
    let name = "current kit, no item for the slot";
    let hand = json!({ "/kit": null });
    cases.runs(AREA, name, look(&before, kit_slot("A", 1, 5)), hand);
    let key = format!("h:{}", hex(&Sha256::digest([5; 168])));
    let with_item = |value: Json| {
        set(
            &empty(),
            "/1/3",
            items([(key.clone().into(), "A:3", value)]),
        )
    };
    let name = "current kit, a normal one";
    let kit = json!(["t:AAAA", "1", "5"]);
    let hand = json!({ "/kit": kit });
    cases.runs(AREA, name, look(&with_item(kit), kit_slot("A", 1, 5)), hand);
    let name = "current kit, its item was removed";
    let input = look(&with_item(Json::Null), kit_slot("A", 1, 5));
    cases.runs(AREA, name, input, json!({ "/kit": null }));
}

fn new_vaults(cases: &mut Cases) {
    let new = |kit: Option<Json>| {
        let mut new = with(
            password_random(),
            json!({
                "vault_id": hex(&example::vault()),
                "device_id": hex(&example::device()),
                "vault_key": hex(&example::vault_key()),
                "lock_key": hex(&example::lock_key()),
                "password": example::PASSWORD,
                "name": "Home",
                "device_name": "Laptop",
            }),
        );
        if let Some(kit) = kit {
            new["kit"] = kit;
        }
        json!({ "do": { "new_vault": new }, "time_ms": "1798761600000" })
    };
    let tick = |more: u64| (example::TICK + more).to_string();
    let record = "/shared/2/0/1";
    let ticks = |kit: u64, first: u64| {
        let mut hand = json!({
            "/shared/1/1/1/0": tick(0),
            (format!("{record}/1/1/0")): tick(first),
            (format!("{record}/2/1/0")): tick(first + 1),
            (format!("{record}/2/2")): "1798761600000",
            (format!("{record}/3/1/0")): tick(first + 2),
            (format!("{record}/3/2")): "2",
            "/notes/3": tick(first + 2),
            "/notes/4": "1798761600000",
        });
        if kit > 0 {
            hand["/shared/1/3/1/0/1/0"] = tick(kit).into();
        } else {
            hand["/shared/1/3"] = Json::Null;
        }
        hand
    };
    let name = "new vault with a normal kit, as in format.md 12 but with setting 2";
    cases.runs(AREA, name, new(Some(normal_kit())), ticks(3, 4));
    let strict = json!({ "type": 2, "random": "07130317" });
    cases.runs(
        AREA,
        "new vault with a strict kit",
        new(Some(strict)),
        ticks(3, 4),
    );
    let name = "new vault without a kit: its empty slot has a tick, and no item";
    let result = cases.runs(AREA, name, new(None), ticks(0, 3));
    let slots = result["slots"].as_str().unwrap();
    assert!(slots.contains(&format!("{:016x}", example::TICK + 2)));
}
