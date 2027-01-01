//! The extra lock (lock.md): sealed values, and what an edit of a locked entry does.

use serde_json::{Value as Json, json};
use y3p_core::Error::{
    self, Damaged, InvalidContents, Locked, NeedsNewerVersion, NotAllowedForType, NotFound,
    TooLarge,
};
use y3p_core::cbor::encode;
use y3p_core::crypto::{derive, seal};

use crate::cases::Cases;
use crate::contents::{
    bytes, empty, entry, history, items, record, set, shared, single, text, trashed,
};
use crate::example::{lock_key, stated, stated_hex, up, vault};
use crate::notation::value;
use crate::output::hex;
use crate::slots::PREFIX;
use crate::vaults::{file, notes_at, plain};

const LOCK: &str = include_str!("../../../spec/lock.md");
const AREA: &str = "lock";

fn e() -> Json {
    bytes(0x0e, 16)
}

fn info(entry: &[u8; 16]) -> Vec<u8> {
    [PREFIX, b"lock", &vault(), entry].concat()
}

/// These plain bytes with the lock of an entry.
fn seal_plain(entry: &[u8; 16], field: u8, nonce: &[u8; 24], plain: &[u8]) -> Vec<u8> {
    let key = derive(&[&lock_key()], &[], &[&info(entry)]);
    let sealed = seal(&key, nonce, &[field], plain).unwrap();
    [&nonce[..], &sealed].concat()
}

fn padded(value_: &Json) -> Vec<u8> {
    let encoded = encode(&value(value_)).unwrap();
    let length = u32::try_from(encoded.len()).unwrap().to_be_bytes();
    let mut plain = [&length[..], &encoded].concat();
    plain.resize(plain.len().next_multiple_of(64), 0);
    plain
}

/// A value of the entry of most cases, sealed. The nonce is one byte.
pub fn sealed(field: u8, nonce: u8, value: &Json) -> Json {
    sealed_in(&[0x0e; 16], field, nonce, value)
}

pub fn sealed_in(id: &[u8; 16], field: u8, nonce: u8, value: &Json) -> Json {
    let sealed = seal_plain(id, field, &[nonce; 24], &padded(value));
    format!("h:{}", hex(&sealed)).into()
}

/// The same in another vault, with another lock key.
pub fn sealed_there(id: &[u8; 16], field: u8, nonce: u8, value: &Json) -> Json {
    let info = [PREFIX, b"lock", &OTHER_VAULT, id].concat();
    let key = derive(&[&OTHER_LOCK_KEY], &[], &[&info]);
    let nonce = [nonce; 24];
    let sealed = seal(&key, &nonce, &[field], &padded(value)).unwrap();
    format!("h:{}", hex(&[&nonce[..], &sealed].concat())).into()
}

pub const OTHER_VAULT: [u8; 16] = [9; 16];
pub const OTHER_LOCK_KEY: [u8; 32] = [0x99; 32];

pub fn locked(at: &str) -> Json {
    single(at, "1".into())
}

fn password(included: &str, fields: Json) -> Json {
    shared([(&e(), entry(2, included, fields))], [])
}

/// `A:5` "old" and `A:6` "new", both sealed, in an entry that is locked by `A:7`.
fn locked_password() -> Json {
    let versions = [
        ("A:5", sealed(7, 1, &text("old")), ""),
        ("A:6", sealed(7, 2, &text("new")), "A:5"),
    ];
    let fields = [(7, history("", versions)), (16, locked("A:7"))];
    password("A:7", record(fields))
}

/// On device A, whose last tick is 10. `nonces` are for what the edit seals.
fn does(shared: &Json, has_key: bool, nonces: &[u8], action: Json) -> Json {
    let mut input = json!({
        "vault": file("A", 4, 1, shared, &notes_at(10, 0)),
        "time_ms": "1000",
        "clock_wrong": true,
        "do": action,
    });
    if has_key {
        input["lock_key"] = hex(&lock_key()).into();
    }
    if !nonces.is_empty() {
        let nonces = nonces.iter().map(|nonce| hex(&[*nonce; 24]));
        input["nonces"] = nonces.collect();
    }
    input
}

fn on_entry(action: &str) -> Json {
    json!({ action: plain(&e()) })
}

fn change(changes: Json) -> Json {
    json!({ "change": { "id": plain(&e()), "changes": changes } })
}

fn set_field(field: u64, value: Json) -> Json {
    json!([{ "field": field, "value": value }])
}

fn pick(version: Json) -> Json {
    json!({ "pick": { "id": plain(&e()), "field": 7, "version": version } })
}

fn show() -> Json {
    json!({ "show": { "id": plain(&e()), "field": 7 } })
}

pub fn lock() -> Cases {
    let mut cases = Cases::default();
    example();
    locking(&mut cases);
    unlocking(&mut cases);
    editing(&mut cases);
    showing(&mut cases);
    later_secrets(&mut cases);
    crate::site_passkeys::locking(&mut cases);
    crate::recovery_codes::locking(&mut cases);
    cases
}

/// Section 10. The tests of the core and of the second reader have it too.
fn example() {
    let entry = up(0xf0);
    let key = derive(&[&lock_key()], &[], &[&info(&entry)]);
    stated_hex(LOCK, "info", &info(&entry));
    stated_hex(LOCK, "entry lock", &key[..]);
    let plain = padded(&text("hunter22"));
    stated(
        LOCK,
        "plain",
        &format!("{}, 51 zero bytes", hex(&plain[..13])),
    );
    assert_eq!(plain, [&plain[..13], &[0; 51]].concat());
    let sealed = seal_plain(&entry, 7, &up(0x10), &plain);
    stated_hex(LOCK, "sealed value", &sealed);
}

fn at(field: u64, version: usize) -> String {
    format!("/shared/3/0/1/3/{field}/2/{version}/1")
}

fn locking(cases: &mut Cases) {
    let versions = [("A:5", text("old"), ""), ("A:6", text("new"), "A:5")];
    let fields = record([
        (1, single("A:1", text("Mail"))),
        (5, history("", [("A:4", text("a note"), "")])),
        (7, history("", versions)),
    ]);
    let open = password("A:6", fields);
    let hand = json!({
        "/shared/3/0/1/3/16": locked("A:11"),
        (at(5, 0)): sealed(5, 1, &text("a note")),
        (at(7, 0)): sealed(7, 2, &text("old")),
        (at(7, 1)): sealed(7, 3, &text("new")),
        "/notes/3": "11",
    });
    let name = "lock: every version is sealed in place, and only the field has a new stamp";
    let input = does(&open, true, &[1, 2, 3], on_entry("lock"));
    cases.runs(AREA, name, input, hand);
    let name = "lock without the key";
    cases.stops(
        AREA,
        name,
        does(&open, false, &[], on_entry("lock")),
        Locked,
    );
    let code = json!([bytes(1, 20), "1", "6", "30"]);
    let codes = record([(6, history("", [("A:5", code.clone(), "")]))]);
    let codes = shared([(&e(), entry(1, "A:5", codes))], []);
    let hand = json!({ (at(6, 0)): sealed(6, 1, &code) });
    let input = does(&codes, true, &[1], on_entry("lock"));
    cases.runs(AREA, "lock a one-time code", input, hand);

    let cleared = [("A:5", text("old"), ""), ("A:6", text(""), "A:5")];
    let cleared = password("A:6", record([(7, history("", cleared))]));
    let hand = json!({ (at(7, 0)): sealed(7, 1, &text("old")), (at(7, 1)): "t:" });
    let input = does(&cleared, true, &[1], on_entry("lock"));
    cases.runs(AREA, "lock: empty text is never sealed", input, hand);

    let twice = [("A:5", text("same"), ""), ("B:6", text("same"), "")];
    let twice = password("A:5 B:6", record([(7, history("", twice))]));
    let same = sealed(7, 1, &text("same"));
    let hand = json!({ (at(7, 0)): same, (at(7, 1)): same });
    let name = "lock: equal values that were plain get the same bytes";
    cases.runs(AREA, name, does(&twice, true, &[1], on_entry("lock")), hand);

    let input = does(&locked_password(), true, &[], on_entry("lock"));
    let hand = json!({ "/shared": null, "/notes": null });
    cases.runs(AREA, "lock a locked entry: nothing to do", input, hand);

    // Another device, that had not heard of the lock, or somebody with a guess.
    let guess = [
        ("A:6", sealed(7, 2, &text("new")), ""),
        ("B:9", text("new"), "A:6"),
    ];
    let fields = record([(7, history("", guess)), (16, locked("A:7"))]);
    let hand = json!({
        "/shared/3/0/1/3/16": locked("A:7"),
        (at(7, 1)): sealed(7, 3, &text("new")),
        "/notes/3": null,
    });
    let name = "lock again: a plain value never gets the bytes of one that was sealed before";
    let input = does(&password("A:7 B:9", fields), true, &[3], on_entry("lock"));
    cases.runs(AREA, name, input, hand);

    let trash = shared([(&e(), trashed(entry(2, "A:5", json!({})), 9, "A:5"))], []);
    let unknown = shared([(&e(), entry(4, "A:5", json!({})))], []);
    for action in ["lock", "unlock"] {
        for (what, shared, error) in [
            ("no such entry", empty(), NotFound),
            ("in the trash", trash.clone(), NotFound),
            ("an unknown type", unknown.clone(), NotAllowedForType),
        ] {
            let input = does(&shared, true, &[], on_entry(action));
            cases.stops(AREA, format!("{action}: {what}"), input, error);
        }
    }
}

fn unlocking(cases: &mut Cases) {
    let hand = json!({
        (at(7, 0)): sealed(7, 1, &text("old")),
        (at(7, 1)): sealed(7, 2, &text("new")),
        (at(7, 2)): "t:new",
        "/shared/3/0/1/3/16": single("A:12", "0".into()),
        "/notes/3": "12",
    });
    let name = "unlock: the current value is plain, as a new version, and the others stay";
    let input = does(&locked_password(), true, &[], on_entry("unlock"));
    let open = cases.runs(AREA, name, input, hand);
    let name = "unlock an entry that is not locked";
    let input = does(&open["shared"], true, &[], on_entry("unlock"));
    cases.stops(AREA, name, input, NotAllowedForType);
    let name = "unlock without the key";
    let input = does(&locked_password(), false, &[], on_entry("unlock"));
    cases.stops(AREA, name, input, Locked);

    let forged = set(&locked_password(), "/3/0/1/3/16", single("A:7", "0".into()));
    let name = "unlock: a sealed current value is enough to count as locked";
    let hand = json!({ (at(7, 2)): "t:new" });
    let input = does(&forged, true, &[], on_entry("unlock"));
    cases.runs(AREA, name, input, hand);

    let both = [
        ("A:5", sealed(7, 1, &text("one")), ""),
        ("B:6", sealed(7, 2, &text("two")), ""),
    ];
    let fields = record([(7, history("", both)), (16, locked("A:7"))]);
    let both = password("A:7 B:6", fields);
    let name = "unlock while two devices disagree";
    let input = does(&both, true, &[], on_entry("unlock"));
    cases.stops(AREA, name, input, NotAllowedForType);

    // More than the 10 that a new value usually leaves.
    let versions: Vec<_> = (1..=12)
        .map(|tick| {
            let nonce = u8::try_from(tick).unwrap();
            let value = sealed(7, nonce, &text(&tick.to_string()));
            let stamp = |tick: u64| json!([tick.to_string(), crate::contents::device("A")]);
            let seen = json!([[crate::contents::device("A"), (tick - 1).to_string()]]);
            let seen = if tick == 1 { json!([]) } else { seen };
            json!([stamp(tick), value, seen])
        })
        .collect();
    let long = json!(["1", [], versions]);
    let fields = record([(7, long), (16, locked("A:13"))]);
    let name = "unlock clears no version";
    let hand = json!({ (at(7, 0)): sealed(7, 1, &text("1")), (at(7, 12)): "t:12" });
    let mut input = does(&password("A:13", fields), true, &[], on_entry("unlock"));
    input["vault"]["notes"] = notes_at(13, 0);
    cases.runs(AREA, name, input, hand);
}

fn editing(cases: &mut Cases) {
    let locked_one = locked_password();
    let website = |address: &str, value: Json| json!([{ "address": address, "value": value }]);
    let with_site = |value: &str| {
        let site = items([(text("https://a.example"), "A:3", value.into())]);
        set(&locked_one, "/3/0/1/3/10", site)
    };
    let refuses = |cases: &mut Cases, name: &str, shared: &Json, changes: Json, error: Error| {
        cases.stops(AREA, name, does(shared, false, &[], change(changes)), error);
    };
    let third = || set_field(7, text("third"));
    refuses(
        cases,
        "a new password without the key",
        &locked_one,
        third(),
        Locked,
    );
    let notes = set_field(5, text("a note"));
    refuses(
        cases,
        "new notes without the key",
        &locked_one,
        notes,
        Locked,
    );
    let long = set_field(7, text(&"x".repeat(4097)));
    refuses(cases, "check 6 before the key", &locked_one, long, TooLarge);
    let site = website("https://a.example", "0".into());
    refuses(
        cases,
        "a website without the key",
        &locked_one,
        site.clone(),
        Locked,
    );
    let wider = website("https://a.example", "1".into());
    let name = "the subdomains of a website without the key";
    refuses(cases, name, &with_site("0"), wider, Locked);
    let forged = set(&locked_one, "/3/0/1/3/16", single("A:7", "0".into()));
    let name = "field 16 is 0 and the current value sealed: a new password without the key";
    refuses(cases, name, &forged, third(), Locked);

    for (name, shared, changes) in [
        ("a new name", locked_one.clone(), set_field(1, text("Mail"))),
        ("no password", locked_one.clone(), set_field(7, text(""))),
        ("a website without its subdomains", with_site("1"), site),
        (
            "a website is removed",
            with_site("1"),
            website("https://a.example", Json::Null),
        ),
    ] {
        let name = format!("needs no key: {name}");
        let input = does(&shared, false, &[], change(changes));
        let hand = json!({ (at(7, 1)): sealed(7, 2, &text("new")) });
        cases.runs(AREA, name, input, hand);
    }

    let hand = json!({ (at(7, 2)): sealed(7, 3, &text("third")), "/notes/3": "11" });
    let name = "a new password with the key";
    let input = does(&locked_one, true, &[3], change(third()));
    cases.runs(AREA, name, input, hand.clone());
    let name = "field 16 is 0 and the current value sealed: a new password is sealed too";
    let input = does(&forged, true, &[3], change(third()));
    cases.runs(AREA, name, input, hand);

    let version = |stamp: &str| crate::contents::stamp(stamp);
    let name = "pick a sealed version without the key: it stays sealed";
    let hand = json!({ (at(7, 2)): sealed(7, 1, &text("old")) });
    let input = does(&locked_one, false, &[], pick(version("A:5")));
    cases.runs(AREA, name, input, hand);
    let partly = [
        ("A:6", sealed(7, 2, &text("new")), ""),
        ("B:9", text("theirs"), ""),
    ];
    let fields = record([(7, history("", partly)), (16, locked("A:7"))]);
    let partly = password("A:7 B:9", fields);
    let name = "pick a plain version of a locked entry without the key";
    let input = does(&partly, false, &[], pick(version("B:9")));
    cases.stops(AREA, name, input, Locked);
    let name = "pick a plain version with the key: what the edit writes has bytes of its own";
    let hand = json!({
        (at(7, 1)): sealed(7, 3, &text("theirs")),
        (at(7, 2)): sealed(7, 4, &text("theirs")),
    });
    let input = does(&partly, true, &[3, 4], pick(version("B:9")));
    cases.runs(AREA, name, input, hand);
}

/// The secrets of later versions, fields 19 to 255 (format.md, section 8).
fn later_secrets(cases: &mut Cases) {
    let other = |value: &str| single("A:5", text(value));
    let twice = [
        ("A:6", text("same"), ""),
        ("A:7", text(""), "A:6"),
        ("A:8", text("same"), "A:7"),
    ];
    let one = |at: &'static str, value: Json| history("", [(at, value, "")]);
    let fields = record([
        (7, one("A:3", text("pass"))),
        (8, one("A:4", text("of another type"))),
        (20, history("", twice)),
        (19, other("no history")),
        (255, one("A:9", Json::Null)),
        (256, one("A:2", text("no secret"))),
    ]);
    let input = does(
        &password("A:9", fields),
        true,
        &[1, 2, 3, 4],
        on_entry("lock"),
    );
    let name = "lock: unknown secrets are sealed too, by field and then by stamp";
    let hand = json!({
        (at(7, 0)): sealed(7, 1, &text("pass")),
        (at(8, 0)): sealed(8, 2, &text("of another type")),
        (at(20, 0)): sealed(20, 3, &text("same")),
        (at(20, 1)): "t:",
        (at(20, 2)): sealed(20, 3, &text("same")),
        "/shared/3/0/1/3/19": other("no history"),
        (at(255, 0)): sealed(255, 4, &Json::Null),
        (at(256, 0)): "t:no secret",
        "/shared/3/0/1/3/16": locked("A:11"),
        "/notes/3": "11",
    });
    cases.runs(AREA, name, input, hand);

    // Without field 16.
    let only = |versions| password("A:6", record([(20, versions)]));
    let current = only(one("A:5", sealed(20, 1, &text("x"))));
    let opened = [
        ("A:5", sealed(20, 1, &text("x")), ""),
        ("A:6", text("y"), "A:5"),
    ];
    let opened = only(history("", opened));
    let new = || change(set_field(7, text("new")));
    let name = "locked by an unknown secret alone: a new password without the key";
    cases.stops(AREA, name, does(&current, false, &[], new()), Locked);
    let name = "locked by an unknown secret alone: a new password with the key";
    let hand = json!({ (at(7, 0)): sealed(7, 2, &text("new")), "/shared/3/0/1/3/16": null });
    let input = does(&current, true, &[2], new());
    cases.runs(AREA, name, input, hand);
    let name = "an earlier version of an unknown secret is sealed: the entry is not locked";
    let hand = json!({ (at(7, 0)): "t:new" });
    cases.runs(AREA, name, does(&opened, false, &[], new()), hand);

    // Another device, that had not heard of the lock.
    let added = [
        ("A:5", sealed(20, 1, &text("x")), ""),
        ("B:9", text("x"), "A:5"),
    ];
    let fields = record([(16, locked("A:7")), (20, history("", added))]);
    let partly = password("A:7 B:9", fields);
    let name = "a plain value in an unknown secret of a locked entry: a new name seals nothing";
    let hand = json!({ (at(20, 1)): "t:x" });
    let rename = change(set_field(1, text("Mail")));
    let input = does(&partly, false, &[], rename.clone());
    cases.runs(AREA, name, input, hand);
    let name = "a plain value in an unknown secret of a locked entry: sealed with the key";
    let hand = json!({
        (at(20, 0)): sealed(20, 1, &text("x")),
        (at(20, 1)): sealed(20, 2, &text("x")),
    });
    cases.runs(AREA, name, does(&partly, true, &[2], rename), hand);

    let unlock = |fields: Json| does(&password("A:7 B:6", fields), true, &[], on_entry("unlock"));
    let recovery = json!([bytes(1, 2), null]);
    let fields = record([
        (7, one("A:3", sealed(7, 1, &text("pass")))),
        (16, locked("A:7")),
        (20, one("A:4", sealed(20, 2, &recovery))),
        (200, one("A:5", sealed(200, 3, &json!({})))),
        (201, one("A:6", text("plain"))),
    ]);
    let name = "unlock: unknown secrets become plain too, and field 16 has the last tick";
    let added = |at: &str, value: Json, seen: &str| {
        json!([
            crate::contents::stamp(at),
            value,
            crate::contents::list(seen)
        ])
    };
    let hand = json!({
        "/shared/3/0/1/3/7/2/1": added("A:11", text("pass"), "A:3"),
        (at(20, 0)): sealed(20, 2, &recovery),
        "/shared/3/0/1/3/20/2/1": added("A:12", recovery.clone(), "A:4"),
        "/shared/3/0/1/3/200/2/1": added("A:13", json!({}), "A:5"),
        "/shared/3/0/1/3/201": one("A:6", text("plain")),
        "/shared/3/0/1/3/16": single("A:14", "0".into()),
        "/notes/3": "14",
    });
    cases.runs(AREA, name, unlock(fields), hand);

    let both = |field: u8| {
        let versions = [
            ("A:5", sealed(field, 1, &text("one")), ""),
            ("B:6", sealed(field, 2, &text("two")), ""),
        ];
        (u64::from(field), history("", versions))
    };
    let hidden = record([both(20), (16, locked("A:7"))]);
    let name = "unlock while two devices disagree about an unknown secret";
    cases.stops(AREA, name, unlock(hidden), NeedsNewerVersion);
    let name = "unlock while two devices disagree about a password and an unknown secret";
    let fields = record([both(7), both(20), (16, locked("A:7"))]);
    cases.stops(AREA, name, unlock(fields), NotAllowedForType);

    // Values that `sealed` cannot make, or that no version would write.
    let nested = |depth: usize| (0..depth).fold(json!("1"), |inner, _| json!([inner]));
    let name = "unlock: an unknown secret with 8 levels";
    let fields = record([(20, one("A:5", sealed(20, 1, &nested(8))))]);
    let hand = json!({ (at(20, 1)): nested(8) });
    cases.runs(AREA, name, unlock(fields), hand);
    for (what, value, error) in [
        ("9 levels", sealed(20, 1, &nested(9)), InvalidContents),
        ("empty text", sealed(20, 1, &text("")), InvalidContents),
        ("bytes", sealed(20, 1, &bytes(1, 104)), InvalidContents),
        ("the bytes of field 19", sealed(19, 1, &text("x")), Damaged),
    ] {
        let name = format!("unlock: an unknown secret with {what}");
        let fields = record([(20, one("A:5", value))]);
        cases.stops(AREA, name, unlock(fields), error);
    }
}

fn showing(cases: &mut Cases) {
    let one = |sealed: &[u8]| {
        let value = format!("h:{}", hex(sealed)).into();
        password("A:5", record([(7, history("", [("A:5", value, "")]))]))
    };
    let show_one = |shared: &Json, has_key: bool| {
        let mut input = does(shared, has_key, &[], show());
        for name in ["time_ms", "clock_wrong"] {
            input.as_object_mut().unwrap().remove(name);
        }
        input
    };
    let input = show_one(&locked_password(), true);
    let hand = json!({ "/versions/0/1": "t:new", "/versions/1/1": "t:old" });
    cases.runs(AREA, "show sealed versions", input, hand);
    let input = show_one(&locked_password(), false);
    let hand = json!({ "/versions/0/1": null, "/versions/1/1": null });
    cases.runs(
        AREA,
        "show sealed versions without the key: their stamps alone",
        input,
        hand,
    );
    let mixed = [
        ("A:5", sealed(7, 1, &text("old")), ""),
        ("A:6", text("new"), "A:5"),
    ];
    let fields = record([(7, history("", mixed)), (16, single("A:7", "0".into()))]);
    let input = show_one(&password("A:7", fields), false);
    let name = "show without the key, after the lock was taken off: the value in use is plain";
    let hand = json!({ "/versions/0/1": "t:new", "/versions/1/1": null });
    cases.runs(AREA, name, input, hand);

    let id = [0x0e; 16];
    let right = padded(&text("a"));
    let changed = |at: usize, to: u8| {
        let mut plain = right.clone();
        plain[at] = to;
        seal_plain(&id, 7, &[1; 24], &plain)
    };
    let of = |plain: &[u8]| seal_plain(&id, 7, &[1; 24], plain);
    let mut flipped = of(&right);
    flipped[50] ^= 1;
    for (name, sealed) in [
        ("another entry", seal_plain(&[1; 16], 7, &[1; 24], &right)),
        ("another field", seal_plain(&id, 5, &[1; 24], &right)),
        ("a changed byte", flipped),
        ("a padding that is not zero", changed(63, 1)),
        ("a length that is too long", changed(0, 1)),
        ("a length that is too short", changed(3, 1)),
        ("a block too many", of(&[&right[..], &[0; 64]].concat())),
        ("another kind of value", of(&padded(&"1".into()))),
        ("empty text", of(&padded(&text("")))),
        ("a sealed value", of(&padded(&bytes(1, 104)))),
    ] {
        let name = format!("does not open: {name}");
        let hand = json!({ "/versions/0/1": null, "/versions/0/0/0": "5" });
        cases.runs(AREA, name, show_one(&one(&sealed), true), hand);
    }
}
