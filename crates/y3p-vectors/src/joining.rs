//! Sections 1, 3, 4, 5, 7 and 10 of merging.md: joining, merging and splitting. The examples
//! there are written down here with their results.

use serde_json::{Value as Json, json};
use y3p_core::{Field, Seen, Shared, Slots, Stamp};

use crate::cases::Cases;
use crate::contents::{
    bytes, device, device_id, empty, entry, history, items, list, mark, read_shared, record, set,
    shared, single, stamp, text, trashed, uint, write_shared,
};
use crate::example::up;
use crate::notation::{unhex, value};
use crate::output::{self, hex};
use crate::slots::{no_recovery, slot};

/// Merges from runs of the simulator (`crates/y3p-core/tests/simulator.rs`), each made as small
/// as it can be without losing what is in its name. A line has the name and the two shared
/// contents in CBOR.
const SIMULATOR: &str = include_str!("simulator-merges.txt");

fn read_field(field: &Json) -> Field {
    Field::from_value(value(field)).unwrap()
}

/// Joins two fields. `expect` is the result in the spec, if it is an example there.
fn join(cases: &mut Cases, name: &str, a: &Json, b: &Json, expect: Option<Json>) -> Json {
    let joined = read_field(a).join(&read_field(b));
    let joined = output::json(&joined.to_value());
    if let Some(expect) = expect {
        assert_eq!(joined, expect, "{name}");
    }
    cases.gives(name, json!({ "a": a, "b": b }), json!({ "joined": joined }));
    joined
}

fn stamp_json(stamp: &Stamp) -> Json {
    json!([uint(stamp.tick), format!("h:{}", hex(&stamp.device.0))])
}

/// What a client sees in a history.
fn look(
    cases: &mut Cases,
    name: &str,
    history: &Json,
    current: &str,
    replaced: &[&str],
    conflict: bool,
) {
    let Field::History(read) = read_field(history) else {
        panic!("not a history");
    };
    let expect = json!({
        "current": if current.is_empty() { Json::Null } else { stamp(current) },
        "replaced": replaced.iter().map(|at| stamp(at)).collect::<Json>(),
        "conflict": conflict,
    });
    let found = read.current().map_or(Json::Null, |(at, _)| stamp_json(at));
    assert_eq!(found, expect["current"], "{name}");
    assert_eq!(read.conflict(), conflict, "{name}");
    cases.gives(name, json!({ "history": history }), expect);
}

fn seen(stamps: &str) -> Seen {
    let mut list = Seen::default();
    for at in stamps.split_whitespace() {
        let (device, tick) = at.split_once(':').unwrap();
        let (device, tick) = (device_id(device), tick.parse().unwrap());
        list.add(&Stamp { tick, device });
    }
    list
}

pub fn fields() -> Cases {
    let mut cases = Cases::default();
    for (name, a, b, covers, joined) in [
        (
            "merging.md 1: list, a stamp before the end",
            "A:5 B:7",
            "A:4",
            true,
            "A:5 B:7",
        ),
        (
            "merging.md 1: list, a shorter list",
            "A:5 B:7",
            "B:7",
            true,
            "A:5 B:7",
        ),
        (
            "merging.md 1: list, a later stamp",
            "A:5 B:7",
            "A:6",
            false,
            "A:6 B:7",
        ),
        (
            "merging.md 1: list, another device",
            "A:5 B:7",
            "C:1",
            false,
            "A:5 B:7 C:1",
        ),
        (
            "merging.md 1: list, join",
            "A:5 B:7",
            "A:6 C:1",
            false,
            "A:6 B:7 C:1",
        ),
        (
            "list, the empty list is covered by every list",
            "A:5",
            "",
            true,
            "A:5",
        ),
        ("list, the empty list covers itself", "", "", true, ""),
        (
            "list, the empty list covers nothing else",
            "",
            "A:1",
            false,
            "A:1",
        ),
        (
            "list, each device by itself",
            "A:9 B:1",
            "A:1 B:2",
            false,
            "A:9 B:2",
        ),
    ] {
        assert_eq!(seen(a).includes(&seen(b)), covers, "{name}");
        assert_eq!(seen(a).join(&seen(b)), seen(joined), "{name}");
        cases.gives(
            name,
            json!({ "list": list(a), "other": list(b) }),
            json!({ "covers": covers, "joined": list(joined) }),
        );
    }

    let all = &mut cases;
    let (mail, e_mail) = (single("A:5", text("Mail")), single("B:7", text("E-mail")));
    join(
        all,
        "merging.md 3: single, greater stamp",
        &mail,
        &e_mail,
        Some(e_mail.clone()),
    );
    let (b, aa) = (single("A:5", text("b")), single("A:5", text("aa")));
    join(
        all,
        "merging.md 3: single, equal stamps",
        &b,
        &aa,
        Some(aa.clone()),
    );
    let (a, b) = (single("A:5", text("z")), single("B:5", text("a")));
    join(
        all,
        "single, equal ticks of two devices",
        &a,
        &b,
        Some(b.clone()),
    );
    let (a, b) = (single("A:5", Json::Null), single("A:5", text("z")));
    join(
        all,
        "single, null is the greatest value",
        &a,
        &b,
        Some(a.clone()),
    );
    let (a, b) = (single("A:5", "300".into()), single("A:5", "h:".into()));
    join(
        all,
        "single, equal stamps with values of two kinds",
        &a,
        &b,
        Some(b.clone()),
    );

    // The history that section 3 follows.
    let old = ("A:5", text("old"), "");
    let red = ("A:8", text("red"), "A:5");
    let blue = ("B:9", text("blue"), "A:5");
    let picked = ("B:12", text("red"), "A:8 B:9");
    let on_a = history("", [old.clone(), red.clone()]);
    let on_b = history("", [old.clone(), blue.clone()]);
    let both = history("", [old.clone(), red.clone(), blue.clone()]);
    let step_3 = "merging.md 3: history, step 3";
    join(all, step_3, &on_a, &on_b, Some(both.clone()));
    look(
        all,
        &format!("{step_3}, reading"),
        &both,
        "B:9",
        &["A:5"],
        true,
    );
    let four = history("", [old, red, blue, picked.clone()]);
    let name = "merging.md 3: history, step 4, reading";
    look(all, name, &four, "B:12", &["A:5", "A:8", "B:9"], false);
    let cleared = history("A:8 B:9", [picked]);
    let name = "merging.md 3: history, step 5";
    join(all, name, &cleared, &on_a, Some(cleared.clone()));
    let same = history(
        "",
        [("A:8", text("red"), "A:5"), ("B:9", text("red"), "A:5")],
    );
    look(
        all,
        "merging.md 3: history, two times red, reading",
        &same,
        "B:9",
        &[],
        false,
    );

    let one = |at: &str, value: &str, seen: &str| history("", [(at, text(value), seen)]);
    let (a, b) = (one("A:5", "b", ""), one("A:5", "aa", ""));
    join(
        all,
        "history, one stamp with two values",
        &a,
        &b,
        Some(b.clone()),
    );
    let (a, b) = (one("A:5", "a", "A:4 B:3"), one("A:5", "a", "A:4"));
    join(
        all,
        "history, one stamp with two seen lists",
        &a,
        &b,
        Some(a.clone()),
    );
    let (a, b) = (one("A:5", "a", "B:9"), one("A:5", "a", "A:4 B:3"));
    let name = "history, one stamp: a longer seen list is greater";
    join(all, name, &a, &b, Some(b.clone()));
    let (a, b) = (one("A:5", "b", ""), one("A:5", "a", "A:4 B:3"));
    let name = "history, one stamp: the value counts before the seen list";
    join(all, name, &a, &b, Some(a.clone()));
    let (a, b) = (one("A:5", "a", ""), one("B:5", "a", ""));
    let both = history("", [("A:5", text("a"), ""), ("B:5", text("a"), "")]);
    join(
        all,
        "history, equal ticks of two devices",
        &a,
        &b,
        Some(both),
    );
    let a = history("A:9 B:2", [("B:4", text("b"), "")]);
    let b = history("A:3 B:8", [("A:10", text("a"), "B:4")]);
    let expect = history("A:9 B:8", [("A:10", text("a"), "B:4")]);
    join(
        all,
        "history, each side has cleared something",
        &a,
        &b,
        Some(expect),
    );
    let (a, b) = (history("A:9", []), one("A:9", "a", ""));
    let name = "history, everything is cleared";
    join(all, name, &a, &b, Some(a.clone()));
    look(all, "history, no version, reading", &a, "", &[], false);

    let later = history("", [("A:5", text("x"), "A:5"), ("B:6", text("y"), "")]);
    let name = "history, a version does not replace itself, reading";
    look(all, name, &later, "B:6", &[], true);
    let earlier = history("", [("A:5", text("x"), "B:6"), ("B:6", text("y"), "")]);
    let name = "history, the current version is replaced by an older one, reading";
    look(all, name, &earlier, "B:6", &["B:6"], false);
    let each_other = history("", [("A:5", text("x"), "B:6"), ("B:6", text("y"), "A:5")]);
    let name = "history, two versions that replace each other are no conflict, reading";
    look(all, name, &each_other, "B:6", &["A:5", "B:6"], false);
    let chain = history(
        "",
        [
            ("A:1", text("x"), ""),
            ("A:2", text("y"), ""),
            ("B:3", text("z"), "A:2"),
        ],
    );
    look(
        all,
        "history, a seen list covers earlier ones, reading",
        &chain,
        "B:3",
        &["A:1", "A:2"],
        false,
    );
    let three = history(
        "",
        [
            ("A:1", text("x"), ""),
            ("B:2", text("y"), ""),
            ("C:3", text("x"), ""),
        ],
    );
    look(
        all,
        "history, first and last are equal, reading",
        &three,
        "C:3",
        &[],
        true,
    );

    let removed =
        |sequence: &str, byte: u8, date: &str| mark(json!([sequence, bytes(byte, 8), date]));
    let (a, b) = (removed("7", 0x22, "900"), removed("9", 0x11, "950"));
    join(all, "merging.md 3: mark", &a, &b, Some(b.clone()));
    let (a, b) = (removed("9", 0x22, "900"), removed("9", 0x11, "950"));
    join(
        all,
        "mark, the fingerprint counts before the date",
        &a,
        &b,
        Some(a.clone()),
    );

    let website = |at: &str, value: Json| items([(text("https://a.example"), at, value)]);
    let (a, b) = (website("A:5", "0".into()), website("B:7", Json::Null));
    join(
        all,
        "merging.md 3: items, stays removed",
        &a,
        &b,
        Some(b.clone()),
    );
    let (a, b) = (website("B:7", Json::Null), website("A:9", "1".into()));
    join(
        all,
        "merging.md 3: items, added again",
        &a,
        &b,
        Some(b.clone()),
    );
    let (a, b) = (website("A:5", "1".into()), website("A:5", Json::Null));
    join(all, "items, equal stamps", &a, &b, Some(b.clone()));
    let (a, b) = (
        items([(text("aa"), "A:1", "0".into())]),
        items([(text("b"), "B:1", "1".into())]),
    );
    let expect = items([
        (text("b"), "B:1", "1".into()),
        (text("aa"), "A:1", "0".into()),
    ]);
    join(
        all,
        "items, in the order of encoded keys",
        &a,
        &b,
        Some(expect),
    );

    let kinds = [
        ("single", single("B:9", Json::Null)),
        ("history", history("", [])),
        ("mark", mark("0".into())),
        ("items", items([])),
    ];
    for (lower, higher) in kinds.iter().zip(&kinds[1..]) {
        let name = format!("different kinds, {} and {}", lower.0, higher.0);
        join(all, &name, &lower.1, &higher.1, Some(higher.1.clone()));
    }
    cases
}

fn merged(a: &Json, b: &Json) -> Json {
    write_shared(&read_shared(a).merge(&read_shared(b)))
}

/// Merges two shared contents, like [`join`].
fn merging(cases: &mut Cases, name: &str, a: &Json, b: &Json, expect: Option<Json>) -> Json {
    let result = merged(a, b);
    if let Some(expect) = expect {
        assert_eq!(result, expect, "{name}");
    }
    cases.gives(name, json!({ "a": a, "b": b }), json!({ "merged": result }));
    result
}

fn id(byte: u8) -> Json {
    bytes(byte, 16)
}

fn name(at: &str, name: &str) -> Json {
    record([(1, single(at, text(name)))])
}

/// Shared contents with nothing but this in one place.
fn only(place: &str, new: Json) -> Json {
    set(&empty(), place, new)
}

/// The secrets of later versions (format.md, section 8): a sealed value beats a plain one in
/// them too, on either side, and nowhere else.
fn later_secrets(all: &mut Cases) {
    let e = &id(0xe1);
    let one = |kind: u64, number: u64, field: Json| {
        shared([(e, entry(kind, "A:5", record([(number, field)])))], [])
    };
    let kept = |value: Json| history("", [("A:5", value, "")]);
    let (sealed, plain) = (|| bytes(1, 104), || text("x"));
    for (what, kind, number) in [
        ("field 18", 2, 18),
        ("field 255", 2, 255),
        ("field 18 of an unknown type", 9, 18),
    ] {
        let (a, b) = (
            one(kind, number, kept(sealed())),
            one(kind, number, kept(plain())),
        );
        let name = format!("lock.md 3: an unknown secret, {what}: the sealed value stays");
        merging(all, &name, &a, &b, Some(a.clone()));
        let name = format!("{name}, the other way");
        merging(all, &name, &b, &a, Some(a.clone()));
    }
    let single = |value: Json| single("A:5", value);
    for (what, number, a, b) in [
        ("history 256", 256, kept(sealed()), kept(plain())),
        ("a single value 18", 18, single(sealed()), single(plain())),
        ("history 18 and a mark", 18, kept(sealed()), mark(plain())),
    ] {
        let (a, b) = (one(2, number, a), one(2, number, b));
        let name = format!("lock.md 3: no unknown secret, {what}: like every other value");
        merging(all, &name, &a, &b, Some(b.clone()));
        let name = format!("{name}, the other way");
        merging(all, &name, &b, &a, Some(b.clone()));
    }
}

// Illustrative future fields, not assignments. Usage is independent of the secret's history.
pub fn recovery_codes() -> (Json, Json, Json, Json) {
    let id = bytes(0x0e, 16);
    let codes = json!([[bytes(1, 16), text("red")], [bytes(2, 16), text("blue")]]);
    let sealed = crate::lock::sealed(18, 1, &codes);
    let first = || (bytes(1, 16), "A:7", uint(1));
    let second = || (bytes(2, 16), "B:8", uint(1));
    let sample = |seen, value, used, locked| {
        let mut fields = record([(18, history("", [("A:5", value, "")])), (258, used)]);
        if locked {
            fields["16"] = crate::lock::locked("A:6");
        }
        shared([(&id, entry(2, seen, fields))], [])
    };
    let a = sample("A:7", sealed.clone(), items([first()]), true);
    let before = sample("A:5", codes.clone(), items([]), false);
    let b = sample("A:5 B:8", codes, items([second()]), false);
    let both = sample("A:7 B:8", sealed, items([first(), second()]), true);
    (before, a, b, both)
}

fn merge_recovery_codes(all: &mut Cases) {
    let (before, a, b, both) = recovery_codes();
    let name = "future recovery codes: retain the seal and both offline uses";
    merging(all, name, &a, &b, Some(both.clone()));
    merging(
        all,
        "future recovery codes: replay the unlocked copy from before either use",
        &both,
        &before,
        Some(both.clone()),
    );
}

pub fn merge() -> Cases {
    let mut cases = Cases::default();
    let all = &mut cases;
    let e = &id(0xe1);

    // Section 5, "Example: trash".
    let on_b = shared(
        [(
            e,
            trashed(entry(2, "A:5", name("A:5", "Mail")), 1000, "A:5"),
        )],
        [],
    );
    let on_a = shared([(e, entry(2, "A:8", name("A:8", "Post")))], []);
    let visible = trashed(entry(2, "A:8", name("A:8", "Post")), 1000, "A:5");
    let expect = shared([(e, visible.clone())], []);
    let step_3 = "merging.md 5: trash, step 3";
    merging(all, step_3, &on_b, &on_a, Some(expect.clone()));
    let again = trashed(entry(2, "A:8", name("A:8", "Post")), 1500, "A:8");
    let again = shared([(e, again)], []);
    let name_4 = "merging.md 5: trash, step 4";
    merging(all, name_4, &expect, &again, Some(again.clone()));

    // Section 3 of lock.md: a sealed value beats a plain one, although text is greater.
    let versions = |field: u64, first: Json, second: Json| {
        let fields = record([(
            field,
            history("", [("A:5", first, ""), ("A:6", second, "A:5")]),
        )]);
        shared([(e, entry(2, "A:6", fields))], [])
    };
    let sealed = |byte: u8| bytes(byte, 104);
    let (a, b) = (
        versions(7, sealed(1), text("new")),
        versions(7, text("old"), sealed(1)),
    );
    let name_ = "lock.md 3: of two versions with one stamp, the sealed one stays";
    merging(all, name_, &a, &b, Some(versions(7, sealed(1), sealed(1))));
    let (a, b) = (
        versions(8, sealed(1), sealed(3)),
        versions(8, sealed(2), sealed(2)),
    );
    let name_ = "lock.md 3: of two sealed ones, the greater bytes stay";
    merging(all, name_, &a, &b, Some(versions(8, sealed(2), sealed(3))));
    let (a, b) = (
        versions(11, sealed(1), sealed(1)),
        versions(11, text("old"), text("new")),
    );
    let name_ = "lock.md 3: in an unknown field, bytes are like every other value";
    merging(all, name_, &a, &b, Some(b.clone()));
    later_secrets(all);
    merge_recovery_codes(all);
    for (name, a, b, expect) in crate::site_passkeys::merging() {
        merging(all, &name, &a, &b, Some(expect));
    }

    // Section 4, row by row.
    let (a, b) = (
        only("/1/1", single("A:3", text("a"))),
        only("/1/1", single("B:2", text("b"))),
    );
    merging(all, "settings: names", &a, &b, Some(a.clone()));
    let kit = |byte: u8, at: &str, id: &str| {
        let value = json!([format!("t:{id}"), "1", "1000"]);
        only("/1/3", items([(bytes(byte, 32), at, value)]))
    };
    merging(
        all,
        "settings: two kits",
        &kit(2, "A:2", "AAAA"),
        &kit(1, "B:2", "BBBB"),
        None,
    );
    let only_a = only("/1/20", single("A:2", "1".into()));
    merging(
        all,
        "settings: unknown field on one side",
        &only_a,
        &empty(),
        Some(only_a.clone()),
    );
    let laptop = |id: &str, field: u64, value: Json| {
        only("/2", json!([[device(id), record([(field, value)])]]))
    };
    let a = laptop("A", 1, single("A:2", text("Laptop")));
    let b = laptop("B", 1, single("B:2", text("Phone")));
    merging(all, "devices: one on each side", &b, &a, None);
    let b = laptop("A", 4, mark(json!(["3", bytes(3, 8), "1000"])));
    merging(all, "devices: name and removal of one", &a, &b, None);
    let a = laptop("A", 4, mark(json!(["3", bytes(3, 8), "2000"])));
    merging(
        all,
        "devices: two removals of one, the later date",
        &a,
        &b,
        Some(a.clone()),
    );
    let nothing = only("/2", json!([[device("A"), {}]]));
    merging(
        all,
        "devices: an empty record stays",
        &nothing,
        &empty(),
        Some(nothing.clone()),
    );

    let one =
        |kind: u64, included: &str, fields: Json| shared([(e, entry(kind, included, fields))], []);
    let (a, b) = (one(1, "A:2", json!({})), one(2, "B:2", json!({})));
    let expect = one(2, "A:2 B:2", json!({}));
    merging(
        all,
        "entry: the higher type, and both included lists",
        &a,
        &b,
        Some(expect),
    );
    let (a, b) = (one(3, "A:9", json!({})), one(900, "A:2", json!({})));
    merging(all, "entry: an unknown type is higher", &a, &b, None);
    let a = one(
        2,
        "A:3",
        record([
            (1, single("A:2", text("a"))),
            (3, single("A:3", Json::Null)),
        ]),
    );
    let b = one(
        2,
        "B:3",
        record([
            (1, single("B:2", text("b"))),
            (2, single("B:3", text("me"))),
        ]),
    );
    merging(all, "entry: field by field", &a, &b, None);
    let password =
        |included: &str, versions: Json| one(2, included, json!({ "7": ["1", [], versions] }));
    let version = |at: &str, value: &str, seen: &str| json!([stamp(at), text(value), list(seen)]);
    let a = password(
        "A:3",
        json!([version("A:2", "old", ""), version("A:3", "a", "A:2")]),
    );
    let b = password(
        "A:2 B:3",
        json!([version("A:2", "old", ""), version("B:3", "b", "A:2")]),
    );
    merging(all, "entry: password changed on two devices", &a, &b, None);
    let (a, b) = (
        one(2, "A:2", record([(11, single("A:2", "1".into()))])),
        one(2, "B:2", record([(11, history("", []))])),
    );
    let expect = one(2, "A:2 B:2", record([(11, history("", []))]));
    merging(
        all,
        "entry: unknown field of two kinds",
        &a,
        &b,
        Some(expect),
    );

    let trash = |included: &str, date: u64, seen: &str| {
        shared(
            [(e, trashed(entry(2, included, json!({})), date, seen))],
            [],
        )
    };
    let (a, b) = (trash("A:2", 1000, "A:2"), trash("A:2 B:3", 900, "A:2 B:3"));
    let expect = trash("A:2 B:3", 1000, "A:2 B:3");
    merging(
        all,
        "trash: the later date and both lists",
        &a,
        &b,
        Some(expect),
    );
    let (a, b) = (trash("A:2", 1000, "A:2"), one(2, "A:2", json!({})));
    merging(all, "trash: only one side has it", &a, &b, Some(a.clone()));
    let (a, b) = (trash("A:9", 1000, "A:2"), trash("A:2 B:3", 900, "A:2 B:3"));
    let name = "trash: restored on one device, trashed again on another";
    merging(all, name, &a, &b, Some(trash("A:9 B:3", 1000, "A:2 B:3")));
    let (a, b) = (trash("A:2 B:3", 1, "A:2"), trash("A:2 B:3", 2, "B:3"));
    let name = "trash: neither list covers the entry, but both together do";
    merging(all, name, &a, &b, Some(trash("A:2 B:3", 2, "A:2 B:3")));

    let erased = |byte: u8, list: &str| shared([], [(&id(byte), list)]);
    let (a, b) = (erased(1, "A:5 B:1"), erased(1, "A:4 B:2"));
    merging(
        all,
        "erased: the join of both lists",
        &a,
        &b,
        Some(erased(1, "A:5 B:2")),
    );
    let (a, b) = (erased(2, "A:5"), erased(1, ""));
    merging(
        all,
        "erased: one on each side, one with an empty list",
        &a,
        &b,
        None,
    );

    let other = |id: Json, field: Json| json!([[id, { "1": field }]]);
    let a = only("/16", other(bytes(2, 1), single("A:2", text("a"))));
    let b = only("/16", other(bytes(1, 2), single("B:2", text("b"))));
    merging(all, "unknown collection: ids of two lengths", &b, &a, None);
    let b = only("/16", other(bytes(2, 1), single("A:2", text("b"))));
    merging(
        all,
        "unknown collection: one id on both sides",
        &a,
        &b,
        Some(b.clone()),
    );
    let b = only("/17", json!([]));
    let expect = set(&a, "/17", json!([]));
    merging(
        all,
        "unknown collection: one on each side, one empty",
        &a,
        &b,
        Some(expect),
    );

    // Section 7: the entry of the example of a split, merged with the file of B.
    let password = |second: &str| {
        let versions = [
            ("A:90", text("x"), "B:70"),
            (second, text("y"), "A:90 B:70"),
        ];
        history("B:70", versions)
    };
    let of_copy = |included: &str, second: &str| {
        let fields = record([(1, single("A:60", text("Mail"))), (7, password(second))]);
        shared([(e, entry(2, included, fields))], [])
    };
    let known = history("B:70", [("A:90", text("x"), "B:70")]);
    let post = |password: Json| record([(1, single("A:200", text("Post"))), (7, password)]);
    let on_b = trashed(entry(2, "A:200 B:210", post(known)), 1000, "A:200 B:210");
    let on_b = shared([(e, on_b)], []);
    for (name, included, second, together) in [
        (
            "after the split",
            "A:100 B:70 N:120",
            "N:120",
            "A:200 B:210 N:120",
        ),
        (
            "without the split it stays in the trash",
            "A:120 B:70",
            "A:120",
            "A:200 B:210",
        ),
    ] {
        let expect = entry(2, together, post(password(second)));
        let expect = shared([(e, trashed(expect, 1000, "A:200 B:210"))], []);
        let copy = of_copy(included, second);
        merging(
            all,
            &format!("merging.md 7: {name}"),
            &copy,
            &on_b,
            Some(expect),
        );
    }

    joining_slots(all);
    for line in SIMULATOR.lines() {
        let [name, a, b] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("not a merge: {line}");
        };
        let read = |digits| output::json(&y3p_core::cbor::decode(&unhex(digits)).unwrap());
        merging(all, name, &read(a), &read(b), None);
    }
    cases
}

fn joining_slots(cases: &mut Cases) {
    // Contents that nobody could open, but joining does not look at them.
    let password = |tick: u64, device: u8, salt: u8| {
        let contents = [&[1][..], &[salt; 184]].concat();
        slot(1, 0, tick, [device; 8], &contents)
    };
    let recovery = |tick: u64, byte: u8| slot(2, 0, tick, up(0xa1), &[byte; 168]);
    let unknown = |id: u8, contents: &[u8]| slot(9, id, 1, [1; 8], contents);
    let (one, none) = (password(5, 1, 1), no_recovery(5));
    for (name, a, b, expect) in [
        (
            "slots: each type by itself",
            [password(7, 1, 1), recovery(3, 1)],
            [password(6, 1, 2), recovery(4, 2)],
            vec![password(7, 1, 1), recovery(4, 2)],
        ),
        (
            "slots: equal ticks of two devices",
            [password(5, 1, 9), none.clone()],
            [password(5, 2, 1), none.clone()],
            vec![password(5, 2, 1), none.clone()],
        ),
        (
            "slots: equal stamps, greater contents",
            [password(5, 1, 1), none.clone()],
            [password(5, 1, 2), none.clone()],
            vec![password(5, 1, 2), none.clone()],
        ),
        (
            "slots: a newer empty recovery slot wins",
            [one.clone(), recovery(3, 0xff)],
            [one.clone(), no_recovery(4)],
            vec![one.clone(), no_recovery(4)],
        ),
        (
            "slots: equal stamps, contents in byte order and not by length",
            [[&one[..], &none].concat(), unknown(1, &[2])],
            [[&one[..], &none].concat(), unknown(1, &[1, 9])],
            vec![one.clone(), none.clone(), unknown(1, &[2])],
        ),
        (
            "slots: unknown ones on each side",
            [[&one[..], &none].concat(), unknown(2, &[])],
            [[&one[..], &none].concat(), unknown(1, &[7])],
            vec![one.clone(), none, unknown(1, &[7]), unknown(2, &[])],
        ),
    ] {
        let (a, b, expect) = (a.concat(), b.concat(), expect.concat());
        let read = |bytes: &[u8]| Slots::from_bytes(bytes).unwrap();
        assert_eq!(read(&a).merge(&read(&b)), read(&expect), "{name}");
        let input = json!({ "a_slots": hex(&a), "b_slots": hex(&b) });
        cases.gives(name, input, json!({ "merged_slots": hex(&expect) }));
    }

    // Together 280,000 bytes and more: only a file with them is too large.
    let known = [one, no_recovery(5)].concat();
    let large = |id: u8| {
        let head = slot(9, id, 1, [1; 8], &[7; 140_000]);
        [
            hex(&head[..37]).into(),
            json!({ "repeat": "07", "times": 140_000 }),
        ]
    };
    let (first, second) = (large(1), large(2));
    let known: Json = hex(&known).into();
    let input = json!({
        "a_slots": [known, first[0], first[1]],
        "b_slots": [known, second[0], second[1]],
    });
    let all = json!([known, first[0], first[1], second[0], second[1]]);
    let name = "merging.md 4: slots over 256 KiB together are no error yet";
    cases.gives(name, input, json!({ "merged_slots": all }));
}

pub fn erase() -> Cases {
    let mut cases = Cases::default();
    let e = &Json::from(format!("h:{}", hex(&up::<16>(0))));
    let all = &mut cases;

    // The example of section 5.
    let renamed = |included: &str| entry(2, included, name("A:8", "Post"));
    let on_a = shared([(e, renamed("A:8"))], []);
    let on_b = shared([], [(e, "A:5")]);
    let step = |number: u8| format!("merging.md 5: erase, step {number}");
    let expect = shared([(e, renamed("A:8"))], [(e, "A:5")]);
    merging(all, &step(2), &on_b, &on_a, Some(expect.clone()));
    let again = shared([], [(e, "A:8")]);
    merging(all, &step(3), &expect, &again, Some(again.clone()));
    let on_c = entry(2, "A:5 C:9", name("C:9", "Mail"));
    let with_c = shared([(e, on_c.clone())], [(e, "A:8")]);
    let c = shared([(e, on_c)], []);
    merging(all, &step(4), &again, &c, Some(with_c.clone()));
    let old = shared([(e, entry(2, "A:7", name("A:7", "Older")))], []);
    merging(all, &step(5), &with_c, &old, Some(with_c.clone()));

    // A copy of C wrote C:12, which was seen and erased. Nobody had seen C:11.
    let secret = |at: &str| record([(7, history("", [(at, text("x"), "")]))]);
    let a = shared([], [(e, "C:12")]);
    let with_new_id = entry(2, "C:10 N:11", secret("N:11"));
    let expect = shared([(e, with_new_id.clone())], [(e, "C:12")]);
    let copy = shared([(e, with_new_id)], []);
    let name_new = "an unseen edit that got a new id stays";
    merging(all, name_new, &a, &copy, Some(expect));
    let old = shared([(e, entry(2, "C:11", secret("C:11")))], []);
    let name_old = "an unseen edit with its old stamp is covered by the edit of a copy";
    merging(all, name_old, &a, &old, Some(a.clone()));

    // Section 11: cleared versions come back.
    let old = ("A:2", text("old"), "");
    let new = ("A:3", text("new"), "A:2");
    let fields = |name_at: &str| {
        let password = history("", [old.clone(), new.clone()]);
        set(&name(name_at, "Mail"), "/7", password)
    };
    let on_d = shared([(e, entry(2, "A:3 C:9", fields("C:9")))], []);
    let on_b = shared([], [(e, "A:5")]);
    let expect = shared([(e, entry(2, "A:3 C:9", fields("C:9")))], [(e, "A:5")]);
    let name_11 = "merging.md 11: an erased entry comes back with cleared versions";
    merging(all, name_11, &on_b, &on_d, Some(expect));

    let there = entry(3, "B:7", name("B:7", "There"));
    let back = shared([(e, there.clone())], [(e, "A:5")]);
    let both = entry(3, "A:8 B:7", name("A:8", "Post"));
    let expect = shared([(e, both)], [(e, "A:5")]);
    let name_both = "two copies that are not erased are joined";
    merging(all, name_both, &back, &on_a, Some(expect));
    let covered = shared([(e, entry(2, "A:5", name("A:5", "Erased")))], []);
    let name_covered = "a copy that is erased leaves nothing in the other one";
    merging(all, name_covered, &back, &covered, Some(back.clone()));
    let gone = shared([], [(e, "A:9")]);
    merging(all, "covered", &gone, &on_a, Some(gone.clone()));
    let empty_list = shared([(e, entry(2, "", json!({})))], []);
    let gone = shared([], [(e, "")]);
    let name_empty = "an entry without edits is covered by an empty list";
    merging(all, name_empty, &gone, &empty_list, Some(gone.clone()));

    // The included list decides, and not the stamps that are left, and trash comes along.
    let hidden = trashed(entry(9, "A:5 B:2", name("A:4", "x")), 1000, "A:5 B:2");
    let gone = shared([], [(e, "A:5")]);
    let expect = shared([(e, hidden.clone())], [(e, "A:5")]);
    let hidden = shared([(e, hidden)], []);
    let name_hidden = "an edit that is only in the included list, in the trash, of an unknown type";
    merging(all, name_hidden, &gone, &hidden, Some(expect));

    // Neither list alone covers the entry.
    let entry_ab = entry(2, "A:5 B:6", json!({}));
    let one = shared([], [(e, "A:5")]);
    let expect = shared([(e, entry_ab.clone())], [(e, "A:5")]);
    let on_d = shared([(e, entry_ab)], []);
    let name_one = "one erasing device had not seen an edit";
    merging(all, name_one, &one, &on_d, Some(expect.clone()));
    let other = shared([], [(e, "B:6")]);
    let gone = shared([], [(e, "A:5 B:6")]);
    let name_both = "two erasing devices together had seen everything";
    merging(all, name_both, &expect, &other, Some(gone));

    // Section 5, "Order of merging": three files, and what comes along.
    let x = shared([], [(e, "A:5 B:4")]);
    let y = shared([(e, entry(2, "A:5 B:4", name("B:4", "erased name")))], []);
    let z = shared([(e, entry(2, "C:3", name("C:3", "old name")))], []);
    for (name, files) in [
        ("order of merging: the erased list first", [&x, &y, &z]),
        ("order of merging: the erased list last", [&y, &z, &x]),
    ] {
        let read = |file: &Json| read_shared(file);
        let shared: Shared = read(files[0]).merge(&read(files[1])).merge(&read(files[2]));
        let expect = json!({ "merged": write_shared(&shared) });
        cases.gives(name, json!({ "files": files }), expect);
    }
    cases
}

pub fn split() -> Cases {
    let mut cases = Cases::default();
    let mut splitting = |name: &str, before: &Json, common: u64, expect: Json| {
        let mut shared = read_shared(before);
        shared.reidentify(device_id("A"), device_id("N"), common);
        assert_eq!(write_shared(&shared), expect, "{name}");
        let input = json!({
            "shared": before,
            "old": hex(&device_id("A").0),
            "new": hex(&device_id("N").0),
            "common": common.to_string(),
        });
        cases.gives(name, input, json!({ "shared": expect }));
    };
    let (e, e2) = (&id(0xe0), &id(0xe2));

    // Section 7, the table. The password by B:70 is cleared.
    let state = |y: &str, included: &str, erased: &str| {
        let password = history(
            "B:70",
            [("A:90", text("x"), "B:70"), (y, text("y"), "A:90 B:70")],
        );
        let fields = record([(1, single("A:60", text("Mail"))), (7, password)]);
        shared([(e, entry(2, included, fields))], [(e2, erased)])
    };
    let before = state("A:120", "A:120 B:70", "A:110");
    let after = state("N:120", "A:100 B:70 N:120", "A:100 N:110");
    splitting("merging.md 7", &before, 100, after);
    let all_old = state("A:120", "A:120 B:70", "A:110");
    splitting("nothing is after common", &before, 120, all_old);

    // The only edit of an entry is after common.
    let secret = |at: &str| record([(7, history("", [(at, text("x"), "")]))]);
    let before = shared([(e, entry(2, "A:11", secret("A:11")))], []);
    let after = shared([(e, entry(2, "A:10 N:11", secret("N:11")))], []);
    splitting(
        "the only edit of an entry is after common",
        &before,
        10,
        after,
    );
    let before = shared([(e, entry(2, "A:11 B:3", secret("A:11")))], [(e2, "A:4")]);
    let after = shared([(e, entry(2, "B:3 N:11", secret("N:11")))], [(e2, "N:4")]);
    splitting(
        "common is 0: the old id is left out of lists",
        &before,
        0,
        after,
    );

    // Every place with a stamp or a list, and those that stay.
    let everywhere = |at: &str, list_: &str| {
        let field = |field: Json| record([(1, field)]);
        let code = json!([bytes(1, 32), stamp(at), ["t:7K3Q", "1", "7"]]);
        let later_item = json!([[bytes(1, 16), device("A"), "7"], stamp(at), true]);
        let settings = json!({
            "1": single(at, text("Home")),
            "3": ["3", [code]],
            "4": ["3", [later_item]],
        });
        let fields = json!({
            "1": single(at, text("Mail")),
            "7": ["1", list(list_), [[stamp("B:8"), text("x"), list(list_)]]],
            "10": ["3", [[text("a.example"), stamp(at), null]]],
            "11": single(at, stamp("A:7")),
        });
        let included = if at == "A:7" {
            "A:7 B:8"
        } else {
            "A:5 B:8 N:7"
        };
        let removed = record([
            (1, single(at, text("A"))),
            (4, mark(json!(["7", bytes(7, 8), "7"]))),
        ]);
        json!({
            "1": settings,
            "2": [[device("A"), removed]],
            "3": [[e, trashed(entry(2, included, fields), 7, list_)]],
            "4": [[e2, list(list_)]],
            "16": [[device("A"), field(single(at, text("later")))]],
        })
    };
    let (before, after) = (everywhere("A:7", "A:7"), everywhere("N:7", "A:5 N:7"));
    splitting("every place, also unknown ones", &before, 5, after);

    // Equal ticks: the order of the versions changes with the id.
    let versions = |first: (&str, &str), second: (&str, &str), included: &str| {
        let versions = [(first.0, text(first.1), ""), (second.0, text(second.1), "")];
        shared(
            [(e, entry(2, included, record([(7, history("", versions))])))],
            [],
        )
    };
    let before = versions(("A:7", "a"), ("B:7", "b"), "A:7 B:7");
    let after = versions(("B:7", "b"), ("N:7", "a"), "A:5 B:7 N:7");
    splitting("versions are put in order again", &before, 5, after);

    cases
}
