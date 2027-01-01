//! Finding the key among several files (section 6 of format.md), and new devices (section 10 of
//! merging.md).

use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use y3p_core::Error::{
    Damaged, InvalidValue, NeedsNewerVersion, NotFound, PasswordTooShort, StorageChanged, TooLarge,
    WrongCredential,
};
use y3p_core::crypto::{RecoveryCode, VaultKey};
use y3p_core::test_tools::example_lock;
use y3p_core::{Env, Error, KeysToWrap, Slots, Stamp, VaultId};

use crate::cases::{Cases, with};
use crate::contents::{
    bytes, device, device_id, empty, entry, record, shared, single, text, trashed,
};
use crate::example::{self, TICK};
use crate::output::hex;
use crate::vaults::{
    empty_kit, file, id, known, known_backup, later_password, made_up, note, notes_at,
    password_slot, set_device, tag, with_marks, with_slots,
};

const SEARCH: &str = "key-search";
const RESTORE: &str = "restore";

/// Gives one byte again and again.
struct Same(u8);

impl Env for Same {
    fn now_ms(&self) -> u64 {
        0
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        out.fill(self.0);
        Ok(())
    }
}

/// A recovery slot that this recovery code opens: 16 times one byte.
fn opens_with(code: u8, stamped_by: &str, tick: u64) -> Vec<u8> {
    let key = VaultKey::from_bytes(&example::vault_key()).unwrap();
    let keys = KeysToWrap {
        vault: &key,
        lock: &example_lock(),
    };
    let start = [password_slot("A", 1, 0), empty_kit("A", 1)].concat();
    let mut slots = Slots::from_bytes(&start).unwrap();
    let code = RecoveryCode::from_bytes(&[code; 16]).unwrap();
    let device = device_id(stamped_by);
    let stamp = Stamp { tick, device };
    let vault = VaultId(example::vault());
    slots
        .set_recovery(&mut Same(7), vault, stamp, Some(&code), keys)
        .unwrap();
    slots.to_bytes()[password_slot("A", 1, 0).len()..].to_vec()
}

fn fingerprint(slots: &[Vec<u8>]) -> String {
    hex(&Sha256::digest(slots.concat()))
}

fn device_number(number: u8) -> String {
    hex(&[number; 8])
}

/// A file of device `number`, with these slots.
fn numbered(number: u8, slots: &[Vec<u8>]) -> Json {
    let mut file = with_slots(file("A", 1, number, &empty(), &notes_at(1, 0)), slots);
    file["device_id"] = device_number(number).into();
    file
}

/// A header that anybody could write, and a body that no key opens.
fn forged(number: u8, slots: &[Vec<u8>]) -> Json {
    let slots = slots.concat();
    let length = u32::try_from(slots.len()).unwrap();
    let header = [
        b"Y3PV\0\x02\x01",
        &example::vault()[..],
        &[number; 8],
        &1_u64.to_be_bytes(),
        &[0, 1],
        &[0; 56],
        &length.to_be_bytes(),
        &slots,
    ]
    .concat();
    let body = json!({ "repeat": "00", "times": 32_784 });
    json!({ "device_id": device_number(number), "file": [hex(&header), body] })
}

pub fn key_search() -> Cases {
    let mut cases = Cases::default();
    let pass = || password_slot("A", 1, 0);
    let slots = |code: u8, tick: u64| [pass(), opens_with(code, "A", tick)];
    let code = |byte: u8| json!({ "recovery_code": hex(&[byte; 16]) });
    let input = |files: Json, more: Json| with(json!({ "files": files }), more);
    let key = hex(&example::vault_key());
    let found = || json!({ "/vault_key": key });
    let expects = |more: Json, slots: &[Vec<u8>]| {
        with(
            more,
            json!({ "code": { "slots_fingerprint": fingerprint(slots) } }),
        )
    };

    let good = slots(1, 5);
    let one = numbered(1, &good);
    let name = "one file";
    cases.runs(SEARCH, name, input(json!([one]), code(1)), found());
    let name = "step 1: a recovery code of 15 bytes, before the files";
    let short = json!({ "recovery_code": "01".repeat(15) });
    cases.stops(SEARCH, name, input(json!([]), short), InvalidValue);
    let name = "step 1: a password that is too short";
    let short = json!({ "password": "abc", "secret_key": "01".repeat(16) });
    cases.stops(SEARCH, name, input(json!([one]), short), PasswordTooShort);
    let name = "two files of one device";
    cases.stops(
        SEARCH,
        name,
        input(json!([one, one]), code(1)),
        InvalidValue,
    );
    let name = "step 2: no file";
    cases.stops(SEARCH, name, input(json!([]), code(1)), NotFound);
    let name = "step 2: no file is left";
    let start = |hex: &str, zeros: u64| {
        let zeros = json!({ "repeat": "00", "times": zeros });
        json!({ "device_id": device_number(2), "file": [hex, zeros] })
    };
    let bad = json!([start("593350560003", 200), numbered_as(&one, 3)]);
    cases.stops(SEARCH, name, input(bad, code(1)), NotFound);
    let name = "step 2: a file over 4 MiB is dropped";
    let big = json!([start("59335056000201", 4_194_304)]);
    cases.stops(SEARCH, name, input(big, code(1)), NotFound);
    let name = "step 2: bad files do not stop the search";
    let files = json!([start("593350560003", 200), one]);
    cases.runs(SEARCH, name, input(files, code(1)), found());

    let name = "step 3: a wrong code";
    cases.stops(SEARCH, name, input(json!([one]), code(2)), WrongCredential);
    let name = "step 7: a wrong code, and the pairing code fits a file";
    let with_code = expects(code(2), &good);
    cases.stops(
        SEARCH,
        name,
        input(json!([one]), with_code),
        WrongCredential,
    );
    let name = "step 7: a wrong code, and the pairing code fits no file";
    let no_file = expects(code(2), &slots(1, 6));
    cases.stops(
        SEARCH,
        name,
        input(json!([one]), no_file.clone()),
        StorageChanged,
    );
    let name = "step 7: the pairing code fits no file, and the credential opens one";
    let no_file = expects(code(1), &slots(1, 6));
    cases.runs(SEARCH, name, input(json!([one]), no_file), found());
    let name = "step 6: the slot opens, and no file does";
    cases.stops(
        SEARCH,
        name,
        input(json!([forged(1, &good)]), code(1)),
        Damaged,
    );
    let name = "step 7: damaged comes before a pairing code that fits no file";
    let no_file = expects(code(1), &slots(1, 6));
    let input_ = input(json!([forged(1, &good)]), no_file);
    cases.stops(SEARCH, name, input_, Damaged);
    let name = "step 6: a forged file has the slot of a genuine one";
    let files = json!([forged(1, &good), numbered(2, &good)]);
    cases.runs(SEARCH, name, input(files, code(1)), found());
    let mut changed = good.clone();
    let last = changed[1].len() - 33;
    changed[1][last] ^= 1;
    let name = "step 7: the check fits, and the wrapped key was changed";
    cases.stops(
        SEARCH,
        name,
        input(json!([forged(1, &changed)]), code(1)),
        Damaged,
    );

    let newer = with(numbered(1, &good), json!({ "min_reader": 2 }));
    let name = "step 7: genuine, for a newer version";
    cases.stops(
        SEARCH,
        name,
        input(json!([newer]), code(1)),
        NeedsNewerVersion,
    );
    let name = "step 6: a file for a newer version does not end the search";
    let files = json!([newer, numbered(2, &good)]);
    cases.runs(SEARCH, name, input(files, code(1)), found());

    // The files are tried by group: those of the forged ones come first.
    let first_ones = |count: u8, tick: u64| {
        let slots = slots(9, tick);
        (1..=count)
            .map(move |number| forged(number, &slots))
            .collect::<Vec<_>>()
    };
    let mut files = first_ones(63, 9);
    files.push(numbered(200, &good));
    let name = "step 5: 64 files, and the last one is genuine";
    cases.runs(SEARCH, name, input(json!(files), code(1)), found());
    files.insert(0, forged(100, &slots(9, 9)));
    let name = "step 5: number 65 is left out";
    cases.stops(SEARCH, name, input(json!(files), code(1)), TooLarge);
    let name = "step 4: number 65 comes first, because the pairing code fits it";
    let with_code = expects(code(1), &good);
    cases.runs(SEARCH, name, input(json!(files), with_code), found());
    let mut files = first_ones(64, 4);
    files.push(numbered(200, &good));
    let name = "step 4: number 65 comes first, because its slot is newer";
    cases.runs(SEARCH, name, input(json!(files), code(1)), found());

    // One password, and password slots that differ only in their stamps.
    let secret = example::secret_key(&example::vault());
    let password = json!({ "password": example::PASSWORD, "secret_key": hex(&secret) });
    let groups = |count: u8| {
        let forged = (1..=count).map(|number| {
            let slots = [
                password_slot("A", TICK + 100 + u64::from(number), 0),
                empty_kit("A", 1),
            ];
            forged(number, &slots)
        });
        forged.collect::<Vec<_>>()
    };
    let mut files = groups(15);
    files.push(example_file());
    let name = "step 5: the 16th password slot is still tried";
    cases.runs(SEARCH, name, input(json!(files), password.clone()), found());
    let mut files = groups(16);
    files.push(example_file());
    let name = "step 5: the 17th password slot is not tried";
    let input_ = input(json!(files), password.clone());
    cases.stops(SEARCH, name, input_, TooLarge);

    let later = [
        later_password("A", TICK + 100, &[3; 200]),
        empty_kit("A", 1),
    ];
    let name = "step 6: a password slot of a later version does not end the search";
    let files = json!([forged(1, &later), example_file()]);
    cases.runs(SEARCH, name, input(files, password.clone()), found());
    let name = "step 7: a password slot of a later version";
    let input_ = input(json!([numbered(1, &later)]), password.clone());
    cases.stops(SEARCH, name, input_, NeedsNewerVersion);
    let name = "step 7: a password slot of a later version, and one that does not open";
    let files = json!([
        numbered(1, &later),
        numbered(2, &[pass(), empty_kit("A", 1)])
    ]);
    let input_ = input(files, password.clone());
    cases.stops(SEARCH, name, input_, NeedsNewerVersion);
    let name = "step 7: a password slot of a later version comes before too many slots";
    let mut files = groups(16);
    files.push(numbered(200, &later));
    let empty = [later_password("A", TICK + 200, &[]), empty_kit("A", 1)];
    files.push(numbered(201, &empty));
    let input_ = input(json!(files), password);
    cases.stops(SEARCH, name, input_, NeedsNewerVersion);

    let held = |key: &[u8]| json!({ "vault_key": hex(key) });
    let name = "with a held vault key, no slot has to open";
    let small = numbered(1, &[pass(), empty_kit("A", 1)]);
    cases.runs(
        SEARCH,
        name,
        input(json!([small]), held(&example::vault_key())),
        found(),
    );
    let name = "a held vault key that opens no file";
    cases.stops(SEARCH, name, input(json!([small]), held(&[9; 32])), Damaged);
    let name = "a held vault key that opens no file, and a pairing code that fits none";
    let with_code = expects(held(&[9; 32]), &good);
    cases.stops(SEARCH, name, input(json!([small]), with_code), Damaged);
    let name = "a held vault key of 31 bytes";
    cases.stops(
        SEARCH,
        name,
        input(json!([small]), held(&[9; 31])),
        InvalidValue,
    );
    cases
}

/// The same file, stored under the id of another device.
fn numbered_as(file: &Json, number: u8) -> Json {
    with(file.clone(), json!({ "stored_as": device_number(number) }))
}

/// A file with the password slot of the example, which the master password opens.
fn example_file() -> Json {
    let mut slots = crate::slots::example_password();
    slots.extend(empty_kit("A", 1));
    let mut file = file("A", 1, 0xf0, &empty(), &notes_at(1, 0));
    file["slots"] = hex(&slots).into();
    file["device_id"] = device_number(0xf0).into();
    file
}

pub fn restore() -> Cases {
    let mut cases = Cases::default();
    joining(&mut cases);
    backups(&mut cases);
    cases
}

/// A new device N at 1970-01-01 00:00:01.
fn new_device(more: Json) -> Json {
    let new = json!({ "device_id": id("N"), "device_name": "Phone", "time_ms": "1000" });
    with(new, more)
}

fn held() -> Json {
    json!({ "vault_key": hex(&example::vault_key()) })
}

fn joining(cases: &mut Cases) {
    let tick = 1000 * 65_536_u64;
    let b = file("B", 7, 2, &tag(20, "B:5"), &notes_at(9, 500));
    let c = file(
        "C",
        2,
        3,
        &tag(21, "C:5"),
        &note(notes_at(6, 0), "2", json!([known(&b)])),
    );
    let join =
        |files: Json, more: Json| new_device(with(with(json!({ "files": files }), held()), more));
    let ids = |devices: &str| devices.split_whitespace().map(id).collect::<Json>();
    let phone = record([
        (1, single(&format!("N:{tick}"), text("Phone"))),
        (2, single(&format!("N:{}", tick + 1), "1000".into())),
        (3, single(&format!("N:{}", tick + 2), "2".into())),
    ]);
    let hand = json!({
        "/reports": [],
        "/shared/1/20": single("B:5", true.into()),
        "/shared/1/21": single("C:5", true.into()),
        "/shared/2": [[device("N"), phone]],
        "/notes/1": [],
        "/notes/2": [known(&b), known(&c)],
        "/notes/3": (tick + 2).to_string(),
        "/notes/4": "1000",
        "/notes/7": null,
    });
    let name = "join with all files";
    let all = json!([c, b]);
    let result = cases.runs(
        RESTORE,
        name,
        join(all.clone(), json!({ "listed": ids("B C") })),
        hand,
    );
    assert!(result.get("not_removed").is_none());
    let name = "join, a listed file could not be read";
    let hand = json!({ "/reports": [["Missing", id("B")]] });
    cases.runs(
        RESTORE,
        name,
        join(json!([c]), json!({ "listed": ids("C D") })),
        hand,
    );
    let name = "join while the clock looks wrong";
    let hand = json!({ "/notes/3": "12", "/notes/4": "0" });
    cases.runs(
        RESTORE,
        name,
        join(all.clone(), json!({ "clock_wrong": true })),
        hand,
    );
    let ahead = file("B", 7, 2, &empty(), &notes_at(9, 86_400_000 + 1001));
    let name = "join, the clock is far behind a file: it is checked after merging";
    cases.runs(
        RESTORE,
        name,
        join(json!([ahead]), json!({})),
        json!({ "/notes/3": "12", "/notes/4": "0" }),
    );

    // The given id must be free.
    let taken = |device: &str, more: Json| {
        let given = json!({ "device_id": id(device) });
        join(all.clone(), with(given, more))
    };
    let name = "join with the id of a file";
    cases.stops(RESTORE, name, taken("B", json!({})), InvalidValue);
    let name = "join with an id that is only in the list";
    let listed = json!({ "listed": ids("B C D") });
    cases.stops(RESTORE, name, taken("D", listed), InvalidValue);
    let mut has_record = empty();
    set_device(&mut has_record, "D", "1", single("D:3", text("Old")));
    let with_record = file("B", 7, 2, &has_record, &notes_at(9, 0));
    let name = "join with an id that has a record in the vault";
    let input = with(
        join(json!([with_record]), json!({})),
        json!({ "device_id": id("D") }),
    );
    cases.stops(RESTORE, name, input, InvalidValue);
    let long = json!({ "device_name": "x".repeat(1025) });
    let name = "join with a device name of 1,025 bytes";
    cases.stops(RESTORE, name, join(all.clone(), long.clone()), TooLarge);
    let name = "join, step 1: the name is checked before the files";
    cases.stops(RESTORE, name, join(json!([]), long), TooLarge);

    // What the pairing code says about the files.
    let small = crate::vaults::small_slots();
    let code = |slots: &[u8], known: Json| json!({ "code": { "slots_fingerprint": hex(&Sha256::digest(slots)), "known": known } });
    let of = |device: &str, sequence: u64, byte: u8| {
        json!([id(device), sequence.to_string(), hex(&[byte; 8])])
    };
    let name = "join, a file is older than in the pairing code, and another is missing";
    let listed = json!({ "listed": ids("B C") });
    let more = with(code(&small, json!([of("B", 8, 1), of("D", 1, 2)])), listed);
    let hand = json!({ "/reports": [["Missing", id("D")], ["OlderThanKnown", id("B")]] });
    cases.runs(RESTORE, name, join(all.clone(), more), hand);
    let name = "join, no file has the slots of the pairing code";
    let more = code(&[1], json!([of("B", 7, 1)]));
    let hand = json!({ "/reports": [["DifferentThanKnown", id("B")], ["SlotsNotExpected"]] });
    cases.runs(RESTORE, name, join(all, more), hand);

    // The key is found, but the slot that opened was never in a genuine file.
    let forged_slots = [password_slot("A", 1, 0), opens_with(1, "A", 9)];
    let files = json!([forged(1, &forged_slots), b]);
    let name = "join with a kit that opens only a forged file";
    let by_code = new_device(json!({ "files": files, "recovery_code": "01".repeat(16) }));
    cases.stops(RESTORE, name, by_code, WrongCredential);

    // Only what the credential opened says something about the other slot.
    let alone = file("C", 2, 3, &tag(21, "C:5"), &notes_at(6, 0));
    let kit = |byte: u8, tick: u64| opens_with(byte, "B", tick);
    let slots = |file: &Json, slots: [Vec<u8>; 2]| with_slots(file.clone(), &slots);
    let by_kit =
        |files: Json| new_device(json!({ "files": files, "recovery_code": "01".repeat(16) }));
    let ms = 65_536;
    let old = slots(&b, [password_slot("B", 1, 1), kit(1, 2)]);
    let new_password = slots(&alone, [password_slot("C", 3 * ms, 2), kit(1, 2)]);
    let name = "join with the kit, and somebody has changed the password since";
    let hand = json!({ "/reports": [["PasswordChanged", id("C"), "3"]] });
    cases.runs(RESTORE, name, by_kit(json!([old, new_password])), hand);
    let name = "join with the kit, and every file with it has the new password";
    cases.runs(
        RESTORE,
        name,
        by_kit(json!([new_password])),
        json!({ "/reports": [] }),
    );
    let new_kit = slots(&alone, [password_slot("B", 1, 1), kit(3, 3 * ms)]);
    let name = "join with a kit that opens only an older file";
    cases.stops(
        RESTORE,
        name,
        by_kit(json!([old, new_kit])),
        WrongCredential,
    );
    let other_one = slots(&alone, [password_slot("C", 3 * ms, 2), kit(3, 1)]);
    let name = "join with the kit, and only a file with another kit has the new password";
    let hand = json!({ "/reports": [["PasswordChanged", id("C"), "3"]] });
    cases.runs(RESTORE, name, by_kit(json!([old, other_one])), hand);
    // The search begins with the slot that the pairing code expects. The merged one is newer, and
    // the same code opens it.
    let expected = [password_slot("B", 1, 1), kit(1, 2)];
    let both_new = [password_slot("C", 3 * ms, 2), opens_with(1, "C", 4 * ms)];
    let files = json!([old, slots(&alone, both_new)]);
    let more = json!({ "code": { "slots_fingerprint": fingerprint(&expected), "known": [] } });
    let name = "join with the kit and a pairing code, and both slots are new since";
    let hand = json!({
        "/reports": [["KitChanged", id("C"), "4"], ["PasswordChanged", id("C"), "3"]],
    });
    cases.runs(RESTORE, name, with(by_kit(files.clone()), more), hand);
    let name = "join with the kit alone: the search opens the newer slot, and nothing is reported";
    cases.runs(RESTORE, name, by_kit(files), json!({ "/reports": [] }));
    let name = "join with the vault key: no slot was opened, so none is reported";
    cases.runs(
        RESTORE,
        name,
        join(json!([old, new_kit]), json!({})),
        json!({ "/reports": [] }),
    );

    // The password slot of C is one of a later version.
    let later = [later_password("C", TICK + 100, &[3; 200]), kit(1, 2)];
    let later = slots(&alone, later);
    let name = "join with the kit, and the new password needs a newer version";
    let date = (TICK + 100) / ms;
    let hand = json!({ "/reports": [["PasswordChanged", id("C"), date.to_string()]] });
    cases.runs(RESTORE, name, by_kit(json!([old, later])), hand);
    let secret = example::secret_key(&example::vault());
    let password = json!({ "password": example::PASSWORD, "secret_key": hex(&secret) });
    let name = "join with the password of an older file, and the new one needs a newer version";
    let input = new_device(with(json!({ "files": [example_file(), later] }), password));
    cases.stops(RESTORE, name, input, NeedsNewerVersion);

    // A file of a removed device that has the slot which the kit opened.
    let mark = with_marks(&empty(), &[("B", 3, 50)]);
    let removes = slots(
        &file("C", 2, 3, &mark, &notes_at(6, 0)),
        [password_slot("C", 3 * ms, 2), kit(1, 2)],
    );
    let name = "join with the kit, and the file with the old password is that of a removed device";
    let hand = json!({
        "/reports": [["PasswordChanged", id("C"), "3"], ["RemovedDeviceChanged", id("B")]],
        "/shared/1": {},
    });
    cases.runs(RESTORE, name, by_kit(json!([old, removes])), hand);
}

fn backups(cases: &mut Cases) {
    let e = bytes(1, 16);
    let gone = trashed(entry(2, "A:5", json!({})), 9, "A:5");
    let mut contents = shared([(&e, gone)], [(&bytes(2, 16), "A:4")]);
    set_device(&mut contents, "A", "1", single("A:3", text("Laptop")));
    let contents = with_marks(&contents, &[("B", 3, 50), ("C", 0, 60)]);
    let other = file("D", 2, 3, &empty(), &notes_at(4, 0));
    let mut notes = note(notes_at(9, 500), "1", json!([made_up(3, 3, 4)]));
    notes["2"] = json!([known(&other)]);
    notes["7"] = json!(["3", bytes(7, 32)]);
    let backup = file("A", 4, 1, &contents, &notes);
    let restore = |backup: &Json, more: Json| {
        new_device(with(with(json!({ "backup": backup }), held()), more))
    };
    let mut after = contents.clone();
    after["2"][1][1] = json!({});
    after["2"][2][1] = json!({});
    let hand = json!({
        "/reports": [],
        "/not_removed": [id("B"), id("C")],
        "/shared/3": after["3"],
        "/shared/4": after["4"],
        "/shared/2/0": after["2"][0],
        "/shared/2/1": [device("B"), {}],
        "/shared/2/2": [device("C"), {}],
        "/shared/2/3/0": device("N"),
        "/notes/1": [],
        "/notes/2": [known_backup(&backup), known(&other)],
        "/notes/7": null,
    });
    let name = "restore a backup: sequence 0, and no removal";
    cases.runs(RESTORE, name, restore(&backup, json!({})), hand);
    let newer = with(backup.clone(), json!({ "min_reader": 2 }));
    let name = "restore a backup that needs a newer version: it is only shown";
    let hand = json!({ "/read_only": true });
    cases.runs(RESTORE, name, restore(&newer, json!({})), hand);
    let name = "restore with a wrong vault key";
    let wrong = json!({ "vault_key": "09".repeat(32) });
    cases.stops(RESTORE, name, restore(&backup, wrong.clone()), Damaged);
    let long = json!({ "device_name": "x".repeat(1025) });
    let name = "restore with a wrong vault key and a long name: the file is opened first";
    let both = with(wrong, long.clone());
    cases.stops(RESTORE, name, restore(&backup, both), Damaged);
    let name = "restore with a device name of 1,025 bytes";
    cases.stops(RESTORE, name, restore(&backup, long.clone()), TooLarge);
    let name = "a backup that needs a newer version is shown, whatever the name is";
    let hand = json!({ "/read_only": true });
    cases.runs(RESTORE, name, restore(&newer, long), hand);
    let kit = [password_slot("A", 1, 0), opens_with(1, "A", TICK)];
    let with_kit = with_slots(backup.clone(), &kit);
    let by =
        |byte: u8| new_device(json!({ "backup": with_kit, "recovery_code": hex(&[byte; 16]) }));
    let name = "restore with the kit";
    cases.runs(
        RESTORE,
        name,
        by(1),
        json!({ "/reports": [], "/slots": hex(&kit.concat()) }),
    );
    let (_, _, _, merged) = crate::joining::recovery_codes();
    let mut future = by(1);
    future["backup"]["shared"]["3"] = merged["3"].clone();
    cases.runs(
        RESTORE,
        "restore future recovery codes with the kit",
        future,
        json!({ "/shared/3": merged["3"] }),
    );
    cases.stops(RESTORE, "restore with a wrong kit", by(2), WrongCredential);
    let later = [later_password("A", 1, &[3; 200]), kit[1].clone()];
    let with_later = json!({ "backup": with_slots(backup.clone(), &later) });
    let name = "restore with the kit, and the password needs a newer version";
    let by_kit = with(by(1), with_later.clone());
    let hand = json!({ "/reports": [], "/slots": hex(&later.concat()) });
    cases.runs(RESTORE, name, by_kit, hand);
    let secret = example::secret_key(&example::vault());
    let password = json!({ "password": example::PASSWORD, "secret_key": hex(&secret) });
    let name = "restore with a password that needs a newer version";
    let input = new_device(with(with_later, password));
    cases.stops(RESTORE, name, input, NeedsNewerVersion);
    let notice = with(
        backup,
        json!({ "notes": note(notes, "6", json!(["2", "700"])) }),
    );
    let name = "restore a file with a notice";
    let hand = json!({ "/reports": [["Moved", id("A"), "2", "700"]], "/notes/6": null });
    cases.runs(RESTORE, name, restore(&notice, json!({})), hand);
}
