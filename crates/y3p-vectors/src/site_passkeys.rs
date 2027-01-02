//! Passkeys of websites, fields 17 and 257 (format.md, section 8), in the cases of the other areas.

use serde_json::{Value as Json, json};
use y3p_core::Error::{
    ClockExhausted, InvalidContents, InvalidValue, Locked, NotAllowedForType, TooLarge,
};

use crate::cases::{Cases, with};
use crate::contents::{
    bytes, empty, entry, history, items, list, record, set, shared, single, stamp, text, trashed,
};
use crate::example::lock_key;
use crate::lock::{OTHER_LOCK_KEY, OTHER_VAULT, locked, sealed, sealed_in, sealed_there};
use crate::output::hex;
use crate::vaults::{file, notes_at, plain};

const MAX_TICK: u64 = (1 << 63) - 1;
const PASSKEY: &str = "/shared/3/0/1/3/17";
const INFO: &str = "/shared/3/0/1/3/257";

/// All parts of both fields: those of field 17, then the names and the date.
pub fn parts(credential: u8) -> Json {
    json!([
        "1",
        bytes(credential, 16),
        "t:example.com",
        bytes(2, 32),
        bytes(3, 32),
        bytes(4, 32),
        "0",
        "t:alex",
        "t:Alex",
        "1798761600000",
    ])
}

fn some(parts: &Json, places: &[usize]) -> Json {
    places.iter().map(|place| parts[*place].clone()).collect()
}

/// Field 17.
pub fn secret(parts: &Json) -> Json {
    some(parts, &[0, 1, 2, 3, 4, 5, 6])
}

/// Field 257.
pub fn info(parts: &Json) -> Json {
    some(parts, &[0, 1, 2, 3, 7, 8, 9])
}

fn e() -> Json {
    bytes(0x0e, 16)
}

fn id() -> Json {
    plain(&e()).into()
}

fn only(entry: Json) -> Json {
    shared([(&e(), entry)], [])
}

fn one(at: &str, value: Json) -> Json {
    history("", [(at, value, "")])
}

/// An entry with a passkey: `value` in field 17 by `A:5`, and what is readable by `A:6`.
fn with_value(kind: u64, value: Json) -> Json {
    let fields = [
        (17, one("A:5", value)),
        (257, single("A:6", info(&parts(1)))),
    ];
    entry(kind, "A:6", record(fields))
}

/// On a device whose clock looks wrong, so each tick is one more than `last`.
fn on(device: &str, shared: &Json, last: u64, action: Json) -> Json {
    let vault = file(device, 4, 1, shared, &notes_at(last, 0));
    json!({ "vault": vault, "time_ms": "1000", "clock_wrong": true, "do": action })
}

fn does(shared: &Json, action: Json) -> Json {
    on("A", shared, 10, action)
}

fn key() -> Json {
    json!({ "lock_key": hex(&lock_key()) })
}

fn with_key(input: Json, nonces: &[u8]) -> Json {
    let nonces = nonces.iter().map(|nonce| hex(&[*nonce; 24]));
    let nonces = json!({ "nonces": nonces.collect::<Json>() });
    with(with(input, key()), nonces)
}

pub fn editing(cases: &mut Cases) {
    const AREA: &str = "edit";
    let add = |kind: u64, changes: Json| json!({ "add": { "id": id(), "type": kind, "changes": changes } });
    let password = json!({ "field": 7, "value": text("x") });
    let site = json!({ "address": "https://example.com", "value": "0" });
    let all = json!([{ "passkey": parts(1) }, site, password]);
    let expect = record([
        (7, one("A:11", text("x"))),
        (
            10,
            items([(text("https://example.com"), "A:12", "0".into())]),
        ),
        (17, one("A:13", secret(&parts(1)))),
        (257, single("A:14", info(&parts(1)))),
    ]);
    let hand = json!({ "/shared/3/0/1": entry(2, "A:14", expect) });
    let name = "new entry, a password with the passkey of a website";
    cases.runs(AREA, name, does(&empty(), add(2, all)), hand);

    let passkey = |parts: Json| json!([{ "passkey": parts }]);
    for kind in [1, 3] {
        let name = format!("check 3: a passkey in a new entry of type {kind}");
        let input = does(&empty(), add(kind, passkey(parts(1))));
        cases.stops(AREA, name, input, NotAllowedForType);
    }
    let change = json!({ "change": { "id": id(), "changes": passkey(parts(1)) } });
    let name = "check 3: a passkey in an entry that exists already";
    let input = does(&only(entry(2, "A:5", json!({}))), change);
    cases.stops(AREA, name, input, NotAllowedForType);

    let but = |place: usize, value: Json| set(&parts(1), &format!("/{place}"), value);
    let long = |count: usize| text(&"x".repeat(count));
    let other = |length: usize| set(&but(4, bytes(3, length)), "/0", "2".into());
    for (name, changed) in [
        ("another algorithm, with a key of 1 byte", other(1)),
        ("another algorithm, with a key of 4,096 bytes", other(4096)),
        ("algorithm 65,535", set(&other(1), "/0", "65535".into())),
        ("a credential id of 1,023 bytes", but(1, bytes(1, 1023))),
        ("an RP ID of 253 bytes", but(2, long(253))),
        ("no user handle", but(3, bytes(1, 0))),
        ("a user handle of 64 bytes", but(3, bytes(1, 64))),
        ("no prf secret", but(5, Json::Null)),
        ("counts by the time", but(6, "1".into())),
        ("a user name of 1 KiB", but(7, long(1024))),
        ("a display name of 1 KiB", but(8, long(1024))),
        ("empty names", set(&but(7, text("")), "/8", text(""))),
    ] {
        let hand = json!({
            (PASSKEY): one("A:11", secret(&changed)),
            (INFO): single("A:12", info(&changed)),
        });
        let input = does(&empty(), add(2, passkey(changed)));
        cases.runs(AREA, format!("new passkey, {name}"), input, hand);
    }
    for (name, changed, error) in [
        ("algorithm 0", but(0, "0".into()), InvalidValue),
        ("ES256 with 31 bytes", but(4, bytes(3, 31)), InvalidValue),
        ("ES256 with 33 bytes", but(4, bytes(3, 33)), InvalidValue),
        ("another algorithm without a key", other(0), InvalidValue),
        ("a key of 4,097 bytes", other(4097), InvalidValue),
        ("no credential id", but(1, bytes(1, 0)), InvalidValue),
        (
            "a credential id of 1,024 bytes",
            but(1, bytes(1, 1024)),
            InvalidValue,
        ),
        ("no RP ID", but(2, text("")), InvalidValue),
        ("an RP ID of 254 bytes", but(2, long(254)), InvalidValue),
        (
            "a user handle of 65 bytes",
            but(3, bytes(1, 65)),
            InvalidValue,
        ),
        (
            "a prf secret of 31 bytes",
            but(5, bytes(4, 31)),
            InvalidValue,
        ),
        ("a user name over 1 KiB", but(7, long(1025)), TooLarge),
        ("a display name over 1 KiB", but(8, long(1025)), TooLarge),
    ] {
        let name = format!("new passkey, refused: {name}");
        let input = does(&empty(), add(2, passkey(changed)));
        cases.stops(AREA, name, input, error);
    }
    let twice = json!([{ "passkey": parts(1) }, { "passkey": parts(2) }]);
    let name = "check 5: two passkeys in one entry";
    cases.stops(AREA, name, does(&empty(), add(2, twice)), InvalidValue);
    let name = "check 7: one tick is left for a passkey";
    let input = on("A", &empty(), MAX_TICK - 1, add(2, passkey(parts(1))));
    cases.stops(AREA, name, input, ClockExhausted);

    picking(cases);
    importing(cases);
}

/// Every version is the same passkey, so nothing gets lost.
fn picking(cases: &mut Cases) {
    const AREA: &str = "edit";
    let value = || secret(&parts(1));
    let versions = [("A:5", value(), ""), ("A:8", value(), "A:5")];
    for (kind, what) in [
        (1, "a code"),
        (2, "a password"),
        (3, "a token"),
        (9, "an unknown type"),
    ] {
        let fields = record([(17, history("", versions.clone()))]);
        let contents = only(entry(kind, "A:8", fields));
        let pick = json!({ "pick": { "id": id(), "field": 17, "version": stamp("A:5") } });
        let clear = json!({ "clear": { "id": id(), "field": 17 } });
        let names = ["pick", "clear"].map(|edit| format!("{edit} the passkey of {what}"));
        let [picking, clearing] = [does(&contents, pick), does(&contents, clear)];
        if kind == 9 {
            for (name, input) in names.into_iter().zip([picking, clearing]) {
                cases.stops(AREA, name, input, NotAllowedForType);
            }
            continue;
        }
        let [name, cleared] = names;
        let hand = json!({ (format!("{PASSKEY}/2/2")): [stamp("A:11"), value(), list("A:8")] });
        cases.runs(AREA, name, picking, hand);
        let hand = json!({ (PASSKEY): history("A:5", [("A:8", value(), "A:5")]) });
        cases.runs(AREA, cleared, clearing, hand);
    }
}

/// "The same" in "Adding imported entries".
fn importing(cases: &mut Cases) {
    const AREA: &str = "edit";
    let of = |password: Option<Json>, passkey: Option<Json>| {
        let mut fields = record([(2, single("A:1", text("alex")))]);
        if let Some(password) = password {
            fields["7"] = one("A:4", password);
        }
        if let Some(passkey) = passkey {
            fields["17"] = one("A:5", passkey);
            fields["257"] = single("A:6", info(&parts(1)));
        }
        only(entry(2, "A:6", fields))
    };
    let new = |password: Option<&str>, credential: Option<u8>| {
        let mut changes = vec![json!({ "field": 2, "value": "t:Alex" })];
        changes.extend(password.map(|value| json!({ "field": 7, "value": text(value) })));
        changes.extend(credential.map(|id| json!({ "passkey": parts(id) })));
        json!({ "type": 2, "changes": changes })
    };
    let x = || Some(text("x"));
    let good = || Some(secret(&parts(1)));
    let same = || json!({ "same": id() });
    let same_name = || json!({ "same_name": id() });
    for (name, here, new, found) in [
        (
            "the same passkey",
            of(None, good()),
            new(None, Some(1)),
            same(),
        ),
        (
            "another passkey for the same account",
            of(None, good()),
            new(None, Some(2)),
            same_name(),
        ),
        (
            "the same password and passkey",
            of(x(), good()),
            new(Some("x"), Some(1)),
            same(),
        ),
        (
            "the same password, and a passkey only in the new one",
            of(x(), None),
            new(Some("x"), Some(1)),
            same_name(),
        ),
        (
            "the same password, and a passkey only here",
            of(x(), good()),
            new(Some("x"), None),
            same_name(),
        ),
        (
            "the same passkey, and a password only in the new one",
            of(None, good()),
            new(Some("x"), Some(1)),
            same_name(),
        ),
        (
            "an empty password is none",
            of(Some(text("")), good()),
            new(None, Some(1)),
            same(),
        ),
        (
            "a passkey here that is sealed",
            of(x(), Some(sealed(17, 1, &secret(&parts(1))))),
            new(Some("x"), Some(1)),
            same_name(),
        ),
        (
            "a passkey here that cannot be used",
            of(None, Some(text("x"))),
            new(None, Some(1)),
            same_name(),
        ),
    ] {
        let input = does(&here, json!({ "find": [new] }));
        let hand = json!({ "/found": [found] });
        cases.runs(AREA, format!("found: {name}"), input, hand);
    }
    let name = "found: a passkey twice in the list";
    let list = json!([new(None, Some(1)), new(None, Some(2)), new(None, Some(1))]);
    let hand = json!({ "/found": ["no", "no", { "repeated": 0 }] });
    cases.runs(AREA, name, does(&empty(), json!({ "find": list })), hand);
}

/// What field 17 can hold in a file, although it is no passkey.
fn strange() -> [(&'static str, Json); 6] {
    [
        ("text", text("x")),
        ("null", Json::Null),
        ("an empty map", json!({})),
        ("a key that is too short", {
            set(&secret(&parts(1)), "/4", bytes(3, 31))
        }),
        (
            "one part too many",
            set(&secret(&parts(1)), "/7", "1".into()),
        ),
        ("another website", {
            set(&secret(&parts(1)), "/2", text("other.example"))
        }),
    ]
}

pub fn locking(cases: &mut Cases) {
    const AREA: &str = "lock";
    let good = secret(&parts(1));
    let lock = || json!({ "lock": id() });
    let value_at = format!("{PASSKEY}/2/0/1");
    let hand = json!({
        (value_at.as_str()): sealed(17, 1, &good),
        (INFO): single("A:6", info(&parts(1))),
        "/shared/3/0/1/3/16": locked("A:11"),
    });
    let name = "lock: a passkey is sealed, and what finds it stays readable";
    let input = with_key(does(&only(with_value(2, good.clone())), lock()), &[1]);
    cases.runs(AREA, name, input, hand);

    let show = || json!({ "show": { "id": id(), "field": 17 } });
    let shows = |contents: &Json| {
        let mut input = does(contents, show());
        let fields = input.as_object_mut().unwrap();
        fields.retain(|name, _| name == "vault" || name == "do");
        input
    };
    let name = "show a passkey: only what is readable of it";
    let hand = json!({ "/versions": [[stamp("A:5"), info(&parts(1))]] });
    let input = shows(&only(with_value(2, good.clone())));
    cases.runs(AREA, name, input, hand.clone());
    let is_sealed = only(with_value(2, sealed(17, 1, &good)));
    let name = "show a sealed passkey";
    cases.runs(AREA, name, with(shows(&is_sealed), key()), hand);
    let nothing = || json!({ "/versions": [[stamp("A:5"), null]] });
    let name = "show a sealed passkey without the key";
    cases.runs(AREA, name, shows(&is_sealed), nothing());
    let alone = only(entry(2, "A:5", record([(17, one("A:5", good.clone()))])));
    let name = "show a passkey without field 257";
    cases.runs(AREA, name, shows(&alone), nothing());

    // Values that this version cannot use: format.md, section 8, "Values of secrets".
    for (what, value) in strange() {
        let name = format!("lock: no passkey in field 17, but {what}");
        let hand = json!({ (value_at.as_str()): sealed(17, 1, &value) });
        let input = with_key(does(&only(with_value(2, value.clone())), lock()), &[1]);
        cases.runs(AREA, name, input, hand);
        let name = format!("show: no passkey in field 17, but {what}");
        let input = shows(&only(with_value(2, value.clone())));
        cases.runs(AREA, name, input, nothing());
        let name = format!("unlock: no passkey in field 17, but {what}");
        let contents = only(with_value(2, sealed(17, 1, &value)));
        let input = with_key(does(&contents, json!({ "unlock": id() })), &[]);
        let hand = json!({ (format!("{PASSKEY}/2/1")): [stamp("A:11"), value, list("A:5")] });
        cases.runs(AREA, name, input, hand);
    }
    let nested = |depth: usize| (0..depth).fold(json!("1"), |inner, _| json!([inner]));
    let unlock = |value: Json| {
        let contents = only(with_value(2, value));
        with_key(does(&contents, json!({ "unlock": id() })), &[])
    };
    for (what, value) in [
        ("9 levels", nested(9)),
        ("empty text", text("")),
        ("bytes", bytes(1, 104)),
    ] {
        let name = format!("unlock: {what} inside of field 17");
        cases.stops(AREA, name, unlock(sealed(17, 1, &value)), InvalidContents);
    }

    // Two devices locked the same passkey, each after it was unlocked for good.
    for kind in [1, 2, 3] {
        let versions = [
            ("A:5", sealed(17, 1, &good), ""),
            ("B:6", sealed(17, 2, &good), ""),
        ];
        let fields = record([(17, history("", versions)), (16, locked("A:7"))]);
        let contents = only(entry(kind, "A:7 B:6", fields));
        let name = format!("unlock while a passkey is in conflict, type {kind}");
        let input = with_key(does(&contents, json!({ "unlock": id() })), &[]);
        cases.stops(AREA, name, input, NotAllowedForType);
        let name = format!("pick a sealed passkey without the key, type {kind}");
        let pick = json!({ "pick": { "id": id(), "field": 17, "version": stamp("A:5") } });
        let added = json!([stamp("A:11"), sealed(17, 1, &good), list("A:5 B:6")]);
        let hand = json!({ (format!("{PASSKEY}/2/2")): added });
        cases.runs(AREA, name, does(&contents, pick), hand);
    }
    let name = "a sealed passkey in an entry of another type counts for the lock";
    let change =
        json!({ "change": { "id": id(), "changes": [{ "field": 5, "value": text("x") }] } });
    let contents = only(with_value(1, sealed(17, 1, &good)));
    cases.stops(AREA, name, does(&contents, change), Locked);
}

pub fn merging() -> Vec<(String, Json, Json, Json)> {
    let good = || with_value(2, secret(&parts(1)));
    let mine = with_value(2, sealed(17, 1, &secret(&parts(1))));
    let (a, b) = (bytes(0xe1, 16), bytes(0xe2, 16));
    let other = |by: &str| {
        let fields = [
            (17, one(&format!("{by}:5"), secret(&parts(2)))),
            (257, single(&format!("{by}:6"), info(&parts(2)))),
        ];
        entry(2, &format!("{by}:6"), record(fields))
    };
    let mut merged = vec![
        (
            "two offline devices add a passkey for one account: both stay".to_owned(),
            shared([(&a, good())], []),
            shared([(&b, other("B"))], []),
            shared([(&a, good()), (&b, other("B"))], []),
        ),
        (
            "a passkey that one device locked stays sealed".to_owned(),
            only(good()),
            only(mine.clone()),
            only(mine),
        ),
    ];
    for (what, value) in strange() {
        let contents = only(with_value(2, value));
        merged.push((
            format!("no passkey in field 17, but {what}"),
            contents.clone(),
            empty(),
            contents,
        ));
    }
    merged
}

fn here(shared: &Json) -> Json {
    json!({ "vault": file("N", 4, 1, shared, &notes_at(90, 0)), "clock_wrong": true })
}

fn compared(mine: &Json, theirs: &Json) -> Json {
    let copy = file("D", 3, 2, theirs, &notes_at(1, 0));
    with(here(mine), json!({ "copy": copy }))
}

pub fn comparing(cases: &mut Cases) {
    const AREA: &str = "compare";
    let good = || with_value(2, secret(&parts(1)));
    let of_other = || {
        let fields = [
            (17, one("A:5", secret(&parts(2)))),
            (257, single("A:6", info(&parts(2)))),
        ];
        entry(2, "A:6", record(fields))
    };
    let whole = || json!({ "picks": [{ "id": id() }] });
    let same = || json!({ "/differences": [] });
    let listed = || {
        json!({
            "/differences/0/can_take": false,
            "/differences/0/fields": [{ "field": 17, "version": stamp("A:5") }],
        })
    };
    let renamed = set(&good(), "/3/257/2", info(&set(&parts(1), "/7", text("x"))));
    let mut replaced = good();
    replaced["3"]["17"] = history(
        "",
        [("A:5", Json::Null, ""), ("A:6", secret(&parts(1)), "A:5")],
    );
    let null = || with_value(2, Json::Null);
    for (name, mine, theirs, hand) in [
        ("the same", good(), good(), same()),
        ("another one", good(), of_other(), listed()),
        ("missing here", entry(2, "A:6", json!({})), good(), listed()),
        ("null in place of one", good(), null(), listed()),
        ("null on both sides", null(), null(), same()),
        ("only field 257 differs", good(), renamed, same()),
        (
            "an earlier version here",
            replaced,
            trashed(null(), 9, "A:6"),
            same(),
        ),
        (
            "another one, in the trash of the copy",
            good(),
            trashed(of_other(), 9, "A:6"),
            listed(),
        ),
    ] {
        let input = compared(&only(mine), &only(theirs));
        cases.runs(AREA, format!("passkey: {name}"), input, hand);
    }
    let name = "check 3: another passkey in an entry that is here";
    let input = with(compared(&only(good()), &only(of_other())), whole());
    cases.stops(AREA, name, input, NotAllowedForType);

    let erased = shared([], [(&e(), "A:6")]);
    let hand = json!({
        (PASSKEY): history("", [("N:91", secret(&parts(1)), "A:5")]),
        (INFO): single("N:92", info(&parts(1))),
    });
    let name = "an erased entry with a passkey comes back whole";
    let input = with(compared(&erased, &only(good())), whole());
    cases.runs(AREA, name, input, hand);

    let mark = |included: &str| json!({ "mark": ["1", list(included), [e()]] });
    let newer = json!({ "/important": [id()], "/others": 0 });
    let name = "lacks: a passkey is important";
    cases.runs(AREA, name, with(here(&only(good())), mark("A:4")), newer);
    let name = "lacks: only field 257 is newer";
    let hand = json!({ "/important": [], "/others": 1 });
    cases.runs(AREA, name, with(here(&only(good())), mark("A:5")), hand);
}

/// From the vault 0909… with a lock key of its own.
pub fn copying(cases: &mut Cases) {
    const AREA: &str = "copy";
    let first = bytes(1, 16);
    let source = |entry: Json| {
        let source = file("A", 3, 2, &shared([(&first, entry)], []), &notes_at(9, 0));
        let source = with(source, json!({ "vault_id": hex(&OTHER_VAULT) }));
        with(
            here(&empty()),
            json!({ "source": source, "new_ids": [hex(&[0xc1; 16])] }),
        )
    };
    let good = secret(&parts(1));
    let values = strange().into_iter();
    let values = [("a passkey", good.clone())].into_iter().chain(values);
    for (what, value) in values {
        let hand = json!({
            (PASSKEY): one("N:91", value.clone()),
            (INFO): single("N:92", info(&parts(1))),
            "/left": [],
        });
        let name = format!("field 17 goes along: {what}");
        cases.runs(AREA, name, source(with_value(2, value.clone())), hand);

        let there = sealed_there(&[1; 16], 17, 1, &value);
        let hand = json!({
            (PASSKEY): one("N:91", sealed_in(&[0xc1; 16], 17, 3, &value)),
            (INFO): single("N:92", info(&parts(1))),
            "/shared/3/0/1/3/16": locked("N:93"),
        });
        let from = json!({ "source_lock_key": hex(&OTHER_LOCK_KEY) });
        let input = with(with_key(source(with_value(2, there)), &[3]), from);
        let name = format!("field 17 goes along sealed: {what}");
        cases.runs(AREA, name, input, hand);
    }
    let mut input = source(with_value(3, good));
    input["new_ids"] = json!([]);
    let hand = json!({ "/copied": [], "/left": ["01".repeat(16)] });
    let name = "left out, a passkey in a token";
    cases.runs(AREA, name, input, hand);
}

/// passkeys.md, sections 2 to 7. The same inputs to prf at registration and sign-in.
pub fn ceremonies() -> Cases {
    let mut cases = Cases::default();
    for (name, verified, by_vault, backed_up, top, prf) in [
        ("present", false, false, false, None, json!([])),
        ("backed up", false, false, true, None, json!([])),
        (
            "verified in a frame",
            true,
            false,
            true,
            Some("https://shop.test:8443"),
            json!(["", "ff00"]),
        ),
        ("one prf input", true, false, false, None, json!(["ff00"])),
        (
            "verified by the open vault",
            false,
            true,
            false,
            None,
            json!(["ff00"]),
        ),
    ] {
        let mut input = json!({
            "vault": file("A", 1, 1, &empty(), &notes_at(0, 0)),
            "time_ms": "1798761600000",
            "random": hex(&(0..128).collect::<Vec<u8>>()),
            "rp_id": "example.com", "origin": "https://login.example.com", "top_origin": top,
            "user_handle": "00ff", "user_name": "alex", "display_name": "Álex",
            "create": "fbff", "sign_in": "00ff01", "verified": verified, "backed_up": backed_up, "prf": prf,
        });
        if by_vault {
            input["open_vault_verifies"] = true.into();
        }
        let credential = hex(&(0..16).collect::<Vec<u8>>());
        let result = cases.runs(
            "site-passkey",
            name,
            input,
            json!({
                "/id": hex(&(80..96).collect::<Vec<u8>>()),
                "/create/credential_id": credential, "/sign_in/credential_id": credential,
                "/sign_in/user_handle": "00ff", "/export/counts_by_time": false,
                "/export/prf_secret": hex(&(48..80).collect::<Vec<u8>>()),
            }),
        );
        assert_eq!(result["create"]["prf"], result["sign_in"]["prf"]);
        if top.is_some() {
            // Independently signed with @noble/curves, extraEntropy = 60..7f, lowS = false.
            assert_eq!(
                result["sign_in"]["signature"],
                concat!(
                    "3046022100a011add0ba63567518745bc85785f89ab8f06f44299c78a866ab7ced30d60685",
                    "022100d7da56cb3c5d34f9ed37d44df5400cc6a5a7d322b411a2b8a51b023011d19bdc",
                )
            );
        }
    }
    from_android(&mut cases);
    cases
}

/// Both of Android's kinds have other parts in place of `origin`, `top_origin` and the challenges.
fn from_android(cases: &mut Cases) {
    let input = json!({
        "vault": file("A", 1, 1, &empty(), &notes_at(0, 0)),
        "time_ms": "1798761600000",
        "random": hex(&(0..128).collect::<Vec<u8>>()),
        "rp_id": "example.com",
        "user_handle": "00ff", "user_name": "alex", "display_name": "Álex",
        "verified": true, "backed_up": true, "prf": ["ff00"],
    });
    let app = json!({
        "certificate": "fb".repeat(32), "create": "fbff", "sign_in": "00ff01",
    });
    let client_data = |kind: &str, challenge: &str| {
        let certificate = "-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_s";
        hex(format!(
            r#"{{"type":"{kind}","challenge":"{challenge}","origin":"android:apk-key-hash:{certificate}","crossOrigin":false}}"#
        )
        .as_bytes())
    };
    let hand = json!({
        "/create/client_data": client_data("webauthn.create", "-_8"),
        "/sign_in/client_data": client_data("webauthn.get", "AP8B"),
    });
    let input_of = |kind: Json| with(input.clone(), kind);
    cases.runs(
        "site-passkey",
        "a native app on Android",
        input_of(app),
        hand,
    );

    let browser = json!({
        "origin": "https://login.example.com",
        "create_hash": "c1".repeat(32), "sign_in_hash": "c2".repeat(32),
    });
    let hand = json!({ "/create/client_data": "", "/sign_in/client_data": "" });
    let name = "a browser on Android, with its own client data";
    cases.runs("site-passkey", name, input_of(browser), hand);
}
