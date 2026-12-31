//! Sections 7 and 8 of merging.md: whole rounds, and remembering the files of others.

use std::slice;

use serde_json::{Value as Json, json};
use y3p_core::Error::{InvalidValue, ReadOnly, WrongPlace};

use crate::cases::{Cases, with};
use crate::contents::{
    bytes, device, empty, encoded, entry, history, list, mark, record, set, shared, single, text,
    trashed,
};
use crate::output::hex;
use crate::vaults::{
    empty_kit, file, id, kit_slot, known, known_backup, later_password, made_up, note, notes_at,
    password_slot, plain, set_device, short, tag, upload, uploaded, with_marks, with_slots,
};

const ROUND: &str = "round";
const REMEMBER: &str = "remember";

/// A round of a vault with files from storage, and more input.
fn input(vault: &Json, files: &[&Json], more: Json) -> Json {
    with(json!({ "vault": vault, "files": files }), more)
}

/// A complete round, of which these are the reports.
fn complete(reports: Json) -> Json {
    json!({ "/outcome": "complete", "/reports": reports })
}

fn stated(hand: Json, more: Json) -> Json {
    with(hand, more)
}

fn ids(devices: &str) -> Json {
    devices.split_whitespace().map(id).collect()
}

fn listed(devices: &str) -> Json {
    json!({ "listed": ids(devices) })
}

/// A field that shows whether a file of this device was merged: number 20 for B, and so on.
fn tag_at(device: &str) -> u64 {
    match device {
        "A" => 19,
        "B" => 20,
        "C" => 21,
        "D" => 22,
        _ => panic!("no tag for {device}"),
    }
}

fn tagged(device: &str, tick: u64) -> Json {
    tag(tag_at(device), &format!("{device}:{tick}"))
}

fn merged(device: &str) -> String {
    format!("/shared/1/{}", tag_at(device))
}

/// The vault of device A, with nothing in it.
fn a_vault() -> Json {
    file("A", 4, 1, &empty(), &notes_at(10, 0))
}

/// A file of another device with only its tag.
fn other(device: &str, sequence: u64, salt: u8) -> Json {
    file(device, sequence, salt, &tagged(device, 5), &notes_at(5, 0))
}

pub fn round() -> Cases {
    let mut cases = Cases::default();
    simple(&mut cases);
    reading(&mut cases);
    removals(&mut cases);
    copies(&mut cases);
    older_and_missing(&mut cases);
    own_file(&mut cases);
    changed_slots(&mut cases);
    limits(&mut cases);
    large(&mut cases);
    keeping(&mut cases);
    old_slots(&mut cases);
    cases
}

fn simple(cases: &mut Cases) {
    let vault = a_vault();
    let hand = stated(
        complete(json!([])),
        json!({ "/save": "nothing", "/notes": null }),
    );
    let name = "no file, and no list";
    cases.runs(ROUND, name, input(&vault, &[], json!({})), hand);

    let b = file(
        "B",
        7,
        2,
        &tagged("B", 40),
        &note(notes_at(41, 900), "1", json!([made_up(6, 8, 3)])),
    );
    let hand = stated(
        complete(json!([])),
        json!({
            "/save": "file",
            (merged("B")): single("B:40", true.into()),
            "/notes/2": [known(&b)],
            "/notes/3": "41",
            "/notes/4": "0",
        }),
    );
    let name = "one file: its contents, its record and its last tick";
    cases.runs(ROUND, name, input(&vault, &[&b], listed("A B")), hand);

    // The example of raising the clock.
    let shared = set(&empty(), "/4/0", json!([bytes(1, 16), list("A:38")]));
    let slots = [password_slot("A", 31, 1), empty_kit("A", 1)];
    let raises = with_slots(file("C", 1, 2, &shared, &notes_at(40, 0)), &slots);
    let on_b = file("B", 4, 1, &empty(), &notes_at(10, 0));
    let name = "merging.md 2: raising the clock";
    let hand = json!({ "/notes/3": "40" });
    cases.runs(ROUND, name, input(&on_b, &[&raises], json!({})), hand);

    let c = other("C", 2, 3);
    let hand = stated(
        complete(json!([])),
        json!({
            (merged("B")): single("B:40", true.into()),
            (merged("C")): single("C:5", true.into()),
            "/notes/2": [known(&b), known(&c)],
        }),
    );
    let name = "two files: their order does not matter";
    let two = input(&vault, &[&c, &b], listed("A B C"));
    cases.runs(ROUND, name, two, hand);

    let same = file("B", 1, 2, &empty(), &notes_at(5, 0));
    let knows = file(
        "A",
        4,
        1,
        &empty(),
        &note(notes_at(10, 0), "2", json!([known(&same)])),
    );
    let name = "nothing new: nothing to save";
    let hand = stated(complete(json!([])), json!({ "/save": "nothing" }));
    let later = with(listed("A B"), json!({ "time_ms": "1" }));
    cases.runs(ROUND, name, input(&knows, &[&same], later), hand);

    let twice = input(&vault, &[&b, &b], json!({}));
    cases.stops(ROUND, "two files of one device", twice, InvalidValue);
    let newer = with(vault.clone(), json!({ "min_reader": 2 }));
    let name = "a vault that opened read-only";
    cases.stops(ROUND, name, input(&newer, &[&b], json!({})), ReadOnly);
    for (kind, name) in [("1", "moved"), ("2", "fresh keys")] {
        let notice = note(notes_at(5, 0), "6", json!([kind, "900"]));
        let left = file("B", 7, 2, &tagged("B", 5), &notice);
        let hand = stated(
            complete(json!([["Moved", id("B"), kind, "900"]])),
            json!({ (merged("B")): single("B:5", true.into()) }),
        );
        let name = format!("merging.md 14: a file with a notice, {name}");
        cases.runs(ROUND, name, input(&vault, &[&left], json!({})), hand);
    }
}

fn reading(cases: &mut Cases) {
    let vault = a_vault();
    let raw = |hex: Json| json!({ "device_id": id("B"), "file": hex });
    let zeros = |count: u64| json!({ "repeat": "00", "times": count });
    let b = other("B", 7, 2);
    let mut reports = |name: &str, file: &Json, report: &str| {
        let hand = stated(
            complete(json!([[report, id("B")]])),
            json!({ "/save": "nothing", "/shared": null, "/notes": null }),
        );
        let name = format!("step 2, {name}");
        cases.runs(ROUND, name, input(&vault, &[file], listed("A B")), hand);
    };
    reports("an empty file", &raw("".into()), "Unreadable");
    reports("another file", &raw("00112233445566".into()), "Unreadable");
    reports(
        "cut short after the version",
        &raw("593350560002".into()),
        "Unreadable",
    );
    reports(
        "another format version",
        &raw("593350560003".into()),
        "NotRecognised",
    );
    reports(
        "another object type",
        &raw("59335056000202".into()),
        "NotRecognised",
    );
    let most = 4_194_304;
    let long = |start: &str| raw(json!([start, zeros(most - 6)]));
    reports("over 4 MiB", &long("59335056000201"), "NotRecognised");
    reports(
        "over 4 MiB, another file",
        &long("00000000000000"),
        "Unreadable",
    );
    reports(
        "over 4 MiB, another version",
        &long("59335056000301"),
        "NotRecognised",
    );
    let newer = with(b.clone(), json!({ "min_reader": 2 }));
    reports("minimum reader version 2", &newer, "NeedsNewerVersion");
    let foreign = with(b.clone(), json!({ "vault_id": hex(&[9; 16]) }));
    reports("a file of another vault", &foreign, "Unreadable");
    let moved = with(other("C", 7, 2), json!({ "stored_as": id("B") }));
    reports("a file of another device", &moved, "Unreadable");
}

fn removals(cases: &mut Cases) {
    let vault = a_vault();
    let more = || json!({});
    let gone = || json!(["RemovedHere"]);
    let is_removed = json!({
        "/outcome": "removed",
        "/reports": [gone()],
        "/shared": null,
        "/notes": null,
    });
    let b = other("B", 7, 2);
    let name = "step 1: this device is saved as removed";
    let removed = with(vault.clone(), json!({ "removed": true }));
    cases.runs(
        ROUND,
        name,
        input(&removed, &[&b], more()),
        is_removed.clone(),
    );
    let marked = file(
        "A",
        4,
        1,
        &with_marks(&empty(), &[("A", 1, 5)]),
        &notes_at(10, 0),
    );
    let name = "step 1: the vault itself has the mark";
    cases.runs(
        ROUND,
        name,
        input(&marked, &[&b], more()),
        is_removed.clone(),
    );

    // The first example of step 3.
    let marks = |shared: Json, marks: &[(&str, u64, u64)]| with_marks(&shared, marks);
    let b_4 = file(
        "B",
        4,
        2,
        &marks(tagged("B", 5), &[("D", 7, 50)]),
        &notes_at(5, 0),
    );
    let d_9 = other("D", 9, 3);
    let d_7 = other("D", 7, 3);
    let changed = |device: &str| json!(["RemovedDeviceChanged", id(device)]);
    let was_dropped = |device: &str| {
        stated(
            complete(json!([changed(device)])),
            json!({ (merged(device)): null }),
        )
    };
    let name = "merging.md 7: step 3, a mark in the same round";
    let hand = stated(
        was_dropped("D"),
        json!({ (merged("B")): single("B:5", true.into()), "/shared/2/0/0": device("D") }),
    );
    cases.runs(ROUND, name, input(&vault, &[&b_4, &d_9], more()), hand);
    let has_mark = file(
        "A",
        4,
        1,
        &marks(empty(), &[("D", 7, 50)]),
        &notes_at(10, 0),
    );
    let name = "merging.md 7: step 3, the mark is here already";
    cases.runs(
        ROUND,
        name,
        input(&has_mark, &[&d_9], more()),
        was_dropped("D"),
    );
    let name = "merging.md 7: step 3, a file that the mark does not match";
    let hand = stated(
        complete(json!([])),
        json!({ (merged("D")): single("D:5", true.into()) }),
    );
    cases.runs(ROUND, name, input(&has_mark, &[&d_7], more()), hand.clone());
    let b_later = file(
        "B",
        5,
        2,
        &marks(tagged("B", 5), &[("D", 9, 60)]),
        &notes_at(5, 0),
    );
    let name = "merging.md 7: step 3, a greater mark in the same round";
    let mark_of_d = json!(["9", "h:7777777777777777", "60"]);
    let was_joined = json!({ "/shared/2/0/1/4": mark(mark_of_d.clone()) });
    let dropped = stated(was_dropped("D"), was_joined);
    cases.runs(
        ROUND,
        name,
        input(&has_mark, &[&b_later, &d_9], more()),
        dropped,
    );
    let greater = file(
        "A",
        4,
        1,
        &marks(empty(), &[("D", 9, 60)]),
        &notes_at(10, 0),
    );
    let name = "merging.md 7: step 3, and in the next round";
    cases.runs(ROUND, name, input(&greater, &[&d_9], more()), hand);

    // Devices that removed each other.
    let a_5 = file(
        "A",
        5,
        2,
        &marks(tagged("A", 5), &[("B", 7, 100)]),
        &notes_at(5, 0),
    );
    let b_8 = file(
        "B",
        8,
        3,
        &marks(tagged("B", 5), &[("A", 4, 150)]),
        &notes_at(5, 0),
    );
    let c_vault = file("C", 2, 1, &empty(), &notes_at(10, 0));
    let hand = stated(
        was_dropped("B"),
        json!({
            (merged("A")): single("A:5", true.into()),
            "/shared/2": [[device("B"), { "4": mark(json!(["7", bytes(0x77, 8), "100"])) }]],
        }),
    );
    let name = "merging.md 7: two devices removed each other, on a third one";
    cases.runs(ROUND, name, input(&c_vault, &[&a_5, &b_8], more()), hand);
    let name = "merging.md 7: two devices removed each other, on the one that stays";
    cases.runs(ROUND, name, input(&a_5, &[&b_8], more()), was_dropped("B"));
    let name = "merging.md 7: two devices removed each other, on the one that goes";
    cases.runs(
        ROUND,
        name,
        input(&b_8, &[&a_5], more()),
        is_removed.clone(),
    );

    let trust = json!({ "wanted": ids("B") });
    let hand = stated(
        complete(json!([])),
        json!({
            (merged("B")): single("B:5", true.into()),
            "/shared/2": [
                // The mark that is skipped leaves the record of the device.
                [device("A"), {}],
                [device("B"), { "4": mark(json!(["7", bytes(0x77, 8), "100"])) }],
            ],
        }),
    );
    let name = "the user wants the files of a removed device: its marks are still skipped";
    cases.runs(
        ROUND,
        name,
        input(&c_vault, &[&a_5, &b_8], trust.clone()),
        hand,
    );
    let name = "the user wants the files of a removed device, on the one that stays";
    let hand = stated(
        complete(json!([])),
        json!({ (merged("B")): single("B:5", true.into()) }),
    );
    cases.runs(ROUND, name, input(&a_5, &[&b_8], trust), hand);

    // Equal dates: the smaller id was removed first.
    let one = |device: &str, removes: &str, sequence: u64, salt: u8| {
        let shared = marks(tagged(device, 5), &[(removes, sequence, 100)]);
        file(device, 8, salt, &shared, &notes_at(5, 0))
    };
    let (b, d) = (one("B", "D", 4, 2), one("D", "B", 4, 3));
    let name = "marks of one date: the smaller id comes first";
    cases.runs(
        ROUND,
        name,
        input(&vault, &[&b, &d], more()),
        was_dropped("B"),
    );
    let itself = one("B", "B", 4, 2);
    let hand = stated(
        complete(json!([])),
        json!({ (merged("B")): single("B:5", true.into()), "/shared/2": [[device("B"), {}]] }),
    );
    let name = "a mark for the device of its own file is ignored";
    cases.runs(ROUND, name, input(&vault, &[&itself], more()), hand);

    // A mark of this vault counts, although an earlier one of a file matches this device's file.
    let own = file(
        "A",
        9,
        1,
        &marks(empty(), &[("B", 7, 300)]),
        &notes_at(10, 0),
    );
    let late = file(
        "B",
        8,
        3,
        &marks(tagged("B", 5), &[("C", 1, 400)]),
        &notes_at(5, 0),
    );
    let hand = stated(
        was_dropped("B"),
        json!({ (merged("C")): single("C:5", true.into()) }),
    );
    let name = "a mark in a dropped file, later than the one that drops it, is skipped";
    cases.runs(
        ROUND,
        name,
        input(&own, &[&late, &other("C", 2, 4)], more()),
        hand,
    );
    let early = file(
        "B",
        8,
        3,
        &marks(tagged("B", 5), &[("C", 1, 200)]),
        &notes_at(5, 0),
    );
    let hand = json!({
        "/reports": [changed("B"), changed("C")],
        "/shared/2/1": [device("C"), { "4": mark(json!(["1", bytes(0x77, 8), "200"])) }],
    });
    let name = "a mark in a dropped file, earlier than the one that drops it, counts";
    cases.runs(
        ROUND,
        name,
        input(&own, &[&early, &other("C", 2, 4)], more()),
        hand,
    );

    let knows_it = note(notes_at(5, 0), "2", json!([known(&d_9)]));
    let from_c = file("C", 2, 4, &tagged("C", 5), &knows_it);
    let name = "a dropped file that somebody has merged is not reported";
    let hand = stated(
        complete(json!([])),
        json!({ (merged("D")): null, "/notes/2/1": known(&d_9) }),
    );
    cases.runs(
        ROUND,
        name,
        input(&has_mark, &[&d_9, &from_c], more()),
        hand,
    );

    let removes_a = file(
        "B",
        8,
        3,
        &marks(tagged("B", 5), &[("A", 1, 150)]),
        &notes_at(5, 0),
    );
    let copy = file("A", 6, 9, &tagged("A", 5), &notes_at(5, 0));
    let name = "step 4: removed in this round, and no new id for a copy";
    let both = input(&vault, &[&removes_a, &copy], more());
    cases.runs(ROUND, name, both, is_removed);
}

/// The uploads of device D with these sequences. Only the first has a last tick that is known.
fn uploads(sequences: std::ops::RangeInclusive<u64>) -> Json {
    let each = sequences.map(|sequence| {
        let byte = u8::try_from(sequence).unwrap();
        made_up(sequence, byte, 49 + sequence)
    });
    each.collect()
}

fn copies(cases: &mut Cases) {
    let new = json!({ "new_id": id("N") });
    let became = |device: &str| json!(["BecameNewDevice", id(device), id("N")]);

    // The example of the claims.
    let knows = note(notes_at(60, 0), "1", uploads(1..=1));
    let mut contents = tag(19, "D:50");
    set_device(&mut contents, "D", "1", single("D:3", text("Phone")));
    contents["1"]["30"] = single("D:55", true.into());
    let copy = file("D", 3, 1, &contents, &knows);
    let d_25 = file(
        "D",
        25,
        2,
        &empty(),
        &note(notes_at(80, 0), "1", uploads(1..=24)),
    );
    // B's record of file 26 lists the last 20 uploads: 6 to 25.
    let mut listed_by_b = uploads(6..=25);
    listed_by_b[19] = upload(&d_25);
    let of_26 = json!([device("D"), "26", bytes(0xd6, 8), "0", listed_by_b]);
    let b = file(
        "B",
        2,
        3,
        &empty(),
        &note(notes_at(80, 0), "2", json!([of_26])),
    );
    let hand = json!({
        "/outcome": "complete",
        "/save": "file",
        "/device_id": id("N"),
        "/reports": [became("D")],
        // 50 is in common, and 55 is not.
        "/shared/1/19": single("D:50", true.into()),
        "/shared/1/30": single("N:55", true.into()),
        "/notes/1": [],
    });
    let name = "merging.md 7: copied devices, claims about one line of files";
    cases.runs(ROUND, name, input(&copy, &[&d_25, &b], new.clone()), hand);
    let name = "without this device's own file, nothing is in common";
    let hand = json!({ "/shared/1/19": single("N:50", true.into()) });
    cases.runs(ROUND, name, input(&copy, &[&b], new.clone()), hand);

    // The example of the split.
    let e = bytes(1, 16);
    let e_2 = bytes(2, 16);
    let versions = history(
        "",
        [("A:90", text("x"), ""), ("A:120", text("y"), "A:90 B:70")],
    );
    let fields = record([(1, single("A:60", text("Mail"))), (7, versions)]);
    let mine = shared([(&e, entry(2, "A:120 B:70", fields))], [(&e_2, "A:110")]);
    let both_know = [made_up(1, 1, 60), made_up(2, 2, 100)];
    let copy = file(
        "A",
        3,
        1,
        &mine,
        &note(notes_at(120, 0), "1", json!(both_know)),
    );
    let renamed = record([
        (1, single("A:200", text("Post"))),
        (7, history("", [("A:90", text("x"), "")])),
    ]);
    let in_trash = trashed(entry(2, "A:200 B:210", renamed), 1000, "A:200 B:210");
    let of_a = json!([device("A"), "3", bytes(0xa3, 8), "0", both_know]);
    let notes = note(notes_at(210, 0), "2", json!([of_a]));
    let b = file("B", 5, 2, &shared([(&e, in_trash.clone())], []), &notes);
    let after = record([
        (1, single("A:200", text("Post"))),
        (
            7,
            history(
                "",
                [("A:90", text("x"), ""), ("N:120", text("y"), "A:90 B:70")],
            ),
        ),
    ]);
    let hand = json!({
        "/reports": [became("A")],
        "/shared/3": [[e, trashed(entry(2, "A:200 B:210 N:120", after), 1000, "A:200 B:210")]],
        "/shared/4": [[e_2, list("A:100 N:110")]],
        "/shared/2/0/1/1": null,
        "/shared/2/0/1/2": single("N:121", "0".into()),
        "/shared/2/0/1/3": single("N:122", "2".into()),
        "/notes/2": [of_a, known(&b)],
        "/notes/3": "210",
    });
    let name = "merging.md 7: copied devices, a split and the merge after it";
    cases.runs(ROUND, name, input(&copy, &[&b], wrong_clock(&new)), hand);

    // The saved file left this device without its doing.
    let saved = file("A", 4, 1, &tagged("A", 5), &notes_at(10, 0));
    let stays = |more: Json| {
        stated(
            complete(json!([])),
            stated(
                json!({ "/device_id": null, "/notes/1": [upload(&saved)] }),
                more,
            ),
        )
    };
    let name = "the own file is the saved one, which has no mark";
    let hand = stays(json!({ "/notes/7": uploaded(&saved) }));
    cases.runs(ROUND, name, input(&saved, &[&saved], json!({})), hand);
    let about = |record: Json| {
        file(
            "B",
            2,
            3,
            &empty(),
            &note(notes_at(5, 0), "2", json!([record])),
        )
    };
    let name = "somebody has a record of the saved file, which has no mark";
    let b = about(known(&saved));
    cases.runs(
        ROUND,
        name,
        input(&saved, &[&b], json!({})),
        stays(json!({})),
    );
    let name = "somebody restored the saved file, which has no mark";
    let b = about(known_backup(&saved));
    cases.runs(
        ROUND,
        name,
        input(&saved, &[&b], json!({})),
        stays(json!({})),
    );
    let started = with(saved.clone(), json!({ "mark": "started" }));
    let name = "a normal upload of this device";
    let hand = stays(json!({}));
    let b = about(known(&saved));
    cases.runs(ROUND, name, input(&started, &[&b], json!({})), hand);
    let mut other_sequence = known(&saved);
    other_sequence[1] = "3".into();
    let name = "a record with the fingerprint of the saved file and another sequence";
    let hand = json!({ "/reports": [became("A")], "/shared/1/19": single("N:5", true.into()) });
    let b = about(other_sequence);
    cases.runs(ROUND, name, input(&saved, &[&b], new.clone()), hand);

    // Records of files that follow from each other, or not.
    let knows = |uploads: Json| {
        let mut contents = tagged("A", 100);
        // Between the two uploads: the ticks 60 and 90 as `common` give another result.
        contents["1"]["30"] = single("A:80", true.into());
        file("A", 9, 1, &contents, &note(notes_at(100, 0), "1", uploads))
    };
    let mine = knows(json!([made_up(1, 1, 60), made_up(2, 2, 90)]));
    let claim = |sequence: u64, byte: u8, uploads: &[Json]| {
        json!([
            device("A"),
            sequence.to_string(),
            bytes(byte, 8),
            "0",
            uploads
        ])
    };
    let one_and_two = [made_up(1, 1, 60), made_up(2, 2, 90)];
    let of = |records: Json| file("B", 2, 3, &empty(), &note(notes_at(5, 0), "2", records));
    let common = |number: u64| {
        let stays = |tick: u64| {
            let device = if tick > number { "N" } else { "A" };
            single(&format!("{device}:{tick}"), true.into())
        };
        json!({
            "/reports": [became("A")],
            "/shared/1/19": stays(100),
            "/shared/1/30": stays(80),
        })
    };
    let two_lines = json!([
        claim(3, 0x31, &one_and_two),
        claim(3, 0x32, &one_and_two[..1])
    ]);
    let name = "two lines of files: the smaller common tick counts";
    cases.runs(
        ROUND,
        name,
        input(&mine, &[&of(two_lines)], new.clone()),
        common(60),
    );
    let first = claim(3, 0x31, &one_and_two);
    let follows = claim(4, 0x32, &[made_up(3, 0x31, 95)]);
    let name = "one line of files: the last one has nothing in common, the one before it has";
    let line = json!([first, follows]);
    cases.runs(
        ROUND,
        name,
        input(&mine, &[&of(line)], new.clone()),
        common(90),
    );
    let from_backup = json!([
        claim(0, 0x31, &one_and_two[..1]),
        claim(3, 0x32, &[made_up(2, 2, 90), made_up(3, 0x31, 95)]),
    ]);
    let name = "a file follows from a backup";
    cases.runs(
        ROUND,
        name,
        input(&mine, &[&of(from_backup)], new.clone()),
        common(90),
    );
    let to_backup = json!([
        claim(0, 0x31, &[made_up(1, 1, 60), made_up(3, 0x32, 95)]),
        claim(3, 0x32, &one_and_two),
    ]);
    let name = "a backup follows from no file";
    cases.runs(
        ROUND,
        name,
        input(&mine, &[&of(to_backup)], new.clone()),
        common(60),
    );
    let b = of(json!([claim(3, 0x31, &one_and_two)]));
    let mut c_notes = note(
        notes_at(5, 0),
        "2",
        json!([claim(3, 0x31, &one_and_two[..1])]),
    );
    c_notes["3"] = "6".into();
    let c = file("C", 2, 4, &empty(), &c_notes);
    let name = "two claims about one file are joined";
    cases.runs(
        ROUND,
        name,
        input(&mine, &[&b, &c], new.clone()),
        common(90),
    );

    // 1,000 uploads, from 11 to 1010.
    let many: Json = (11..=1010_u64)
        .map(|n| json!([n.to_string(), format!("h:{n:016x}"), n.to_string()]))
        .collect();
    let full = file(
        "A",
        1011,
        1,
        &tagged("A", 5),
        &note(notes_at(1010, 0), "1", many),
    );
    let hand = stated(
        complete(json!([])),
        json!({ "/device_id": null, "/shared": null }),
    );
    let old = of(json!([
        claim(10, 0x31, &[]),
        claim(0, 0x32, &[made_up(10, 1, 9)])
    ]));
    let name = "1,000 uploads: claims of others from before them are too old to know";
    cases.runs(ROUND, name, input(&full, &[&old], json!({})), hand);
    let name = "1,000 uploads: a claim with the sequence of the first one counts";
    let hand = json!({ "/reports": [became("A")] });
    let b = of(json!([claim(11, 0x31, &[])]));
    cases.runs(ROUND, name, input(&full, &[&b], new.clone()), hand.clone());
    let name = "1,000 uploads: a backup after the first one counts";
    let b = of(json!([claim(0, 0x31, &[made_up(11, 1, 9)])]));
    cases.runs(ROUND, name, input(&full, &[&b], new.clone()), hand.clone());
    let name = "1,000 uploads: an older own file with nothing new";
    let own = file("A", 3, 5, &tagged("A", 5), &notes_at(5, 0));
    let nothing = stated(complete(json!([])), json!({ "/device_id": null }));
    cases.runs(ROUND, name, input(&full, &[&own], json!({})), nothing);
    let name = "1,000 uploads: an older own file with something new";
    let own = file("A", 3, 5, &tag(40, "A:5"), &notes_at(5, 0));
    cases.runs(ROUND, name, input(&full, &[&own], new.clone()), hand);

    // The other copy goes on with the old id.
    let mut named = tagged("A", 100);
    set_device(&mut named, "A", "1", single("A:3", text("Laptop")));
    let vault = file(
        "A",
        9,
        1,
        &named,
        &note(notes_at(100, 0), "7", json!(["8", bytes(7, 32)])),
    );
    let theirs = file(
        "A",
        9,
        5,
        &tag(40, "A:100"),
        &note(notes_at(110, 0), "1", json!([made_up(8, 8, 90)])),
    );
    let hand = json!({
        "/reports": [became("A")],
        "/shared/1/40": single("A:100", true.into()),
        "/shared/1/19": single("N:100", true.into()),
        "/shared/2/0/1/1": single("N:3", text("Laptop")),
        "/shared/2/1/1": record([
            (1, single("N:101", text("Laptop"))),
            (2, single("N:102", "1000".into())),
            (3, single("N:103", "2".into())),
        ]),
        "/notes/2": [known(&theirs)],
        "/notes/7": null,
    });
    let name = "the own file is that of the other copy: it is remembered under the old id";
    cases.runs(
        ROUND,
        name,
        input(
            &vault,
            &[&theirs],
            with(wrong_clock(&new), json!({ "time_ms": "1000" })),
        ),
        hand,
    );
}

fn wrong_clock(more: &Json) -> Json {
    with(more.clone(), json!({ "clock_wrong": true }))
}

fn older_and_missing(cases: &mut Cases) {
    let vault = a_vault();
    let at = |mut records: Json| {
        let records_ = records.as_array_mut().unwrap();
        records_.sort_by_key(|record| (record[0].to_string(), record[2].to_string()));
        note(notes_at(5, 0), "2", records)
    };
    let b_5 = other("B", 5, 2);
    let b_7 = other("B", 7, 9);
    let knows_5 = file(
        "A",
        4,
        1,
        &empty(),
        &note(notes_at(10, 0), "2", json!([known(&b_5)])),
    );
    let c = file("C", 2, 4, &empty(), &at(json!([known(&b_7)])));
    let older = |device: &str| json!(["OlderThanKnown", id(device)]);
    let hand = stated(
        complete(json!([older("B")])),
        json!({ (merged("B")): single("B:5", true.into()) }),
    );
    let name = "merging.md 7: older and missing files, the example";
    cases.runs(
        ROUND,
        name,
        input(&knows_5, &[&b_5, &c], listed("A B C")),
        hand,
    );
    let other_5 = other("B", 5, 7);
    let different = json!(["DifferentThanKnown", id("B")]);
    let name = "another file with the same sequence";
    let hand = complete(json!([different]));
    cases.runs(
        ROUND,
        name,
        input(&knows_5, &[&other_5], listed("A B")),
        hand,
    );
    let hand = complete(json!([older("B")]));
    let c_knows_both = file(
        "C",
        2,
        4,
        &empty(),
        &at(json!([known(&b_7), known(&other_5)])),
    );
    let name = "older and also different: only the first is reported";
    cases.runs(
        ROUND,
        name,
        input(&vault, &[&b_5, &c_knows_both], json!({})),
        hand,
    );
    let c_backup = file("C", 2, 4, &empty(), &at(json!([known_backup(&b_7)])));
    let name = "a backup is no known file";
    let none = complete(json!([]));
    cases.runs(
        ROUND,
        name,
        input(&vault, &[&b_5, &c_backup], listed("A B C")),
        none.clone(),
    );
    let marked = |notes: Json| file("A", 4, 1, &with_marks(&empty(), &[("B", 7, 5)]), &notes);
    let knows = note(notes_at(10, 0), "2", json!([known(&b_7)]));
    let name = "an older file of a removed device is not reported";
    cases.runs(
        ROUND,
        name,
        input(&marked(knows), &[&b_5], listed("A B")),
        none.clone(),
    );
    let knows = note(notes_at(10, 0), "2", json!([known(&b_5)]));
    let name = "another file with the same sequence of a removed device is reported";
    let hand = complete(json!([different]));
    cases.runs(
        ROUND,
        name,
        input(&marked(knows.clone()), &[&other_5], listed("A B")),
        hand,
    );

    let missing = |device: &str| json!(["Missing", id(device)]);
    let name = "the file of a known device is not in the list";
    cases.runs(
        ROUND,
        name,
        input(&knows_5, &[], listed("A")),
        complete(json!([missing("B")])),
    );
    let name = "it is in the list, but was not read";
    cases.runs(
        ROUND,
        name,
        input(&knows_5, &[], listed("A B")),
        none.clone(),
    );
    let name = "without a list, nothing is missing";
    cases.runs(ROUND, name, input(&knows_5, &[], json!({})), none.clone());
    let name = "the file of a removed device is not missing";
    cases.runs(ROUND, name, input(&marked(knows), &[], listed("A")), none);
    let name = "somebody else knows a file that is missing";
    let hand = complete(json!([missing("B")]));
    cases.runs(ROUND, name, input(&vault, &[&c], listed("A C")), hand);
}

fn own_file(cases: &mut Cases) {
    let plain = |tick: u64| notes_at(tick, 0);
    // File 7 finished, 8 arrived although nobody said so, and 9 failed.
    let seventh = file("A", 7, 7, &tagged("A", 5), &plain(5));
    let mut knows = note(plain(6), "1", json!([upload(&seventh)]));
    knows["7"] = uploaded(&seventh);
    let eighth = file("A", 8, 8, &tagged("A", 6), &knows);
    knows["1"] = json!([upload(&seventh), upload(&eighth)]);
    let ninth = with(
        file("A", 9, 9, &tagged("A", 7), &knows),
        json!({ "mark": "started" }),
    );
    let one = |file: &Json, more: Json| input(&ninth, &[file], more);
    let name = "merging.md 7: step 7, the example";
    let hand = stated(
        complete(json!([])),
        json!({ "/notes/7": null, "/save": "file" }),
    );
    let result = cases.runs(ROUND, name, one(&eighth, listed("A")), hand);
    assert!(result["notes"]["7"].is_null());

    let name = "step 7: the last upload arrived";
    let hand = stated(complete(json!([])), json!({ "/notes/7": uploaded(&ninth) }));
    cases.runs(ROUND, name, one(&ninth_file(&ninth), listed("A")), hand);
    let name = "step 7: the upload in notes 7 is still there";
    let hand = stated(
        complete(json!([])),
        json!({ "/notes": null, "/save": "nothing" }),
    );
    cases.runs(ROUND, name, one(&seventh, listed("A")), hand);
    let last = json!({ "content_digest": "07".repeat(32), "time_ms": "5", "repeats": 3 });
    let repeated = with(ninth.clone(), json!({ "last_finished": last }));
    let name = "step 7: an upload arrived: the repeats begin again";
    let hand = json!({ "/save": "state", "/repeats": 0, "/notes": null });
    cases.runs(
        ROUND,
        name,
        input(&repeated, &[&seventh], listed("A")),
        hand,
    );

    let gone = |reports: Json| {
        stated(
            json!({ "/reports": reports, "/save": "file" }),
            json!({ "/notes/7": null, "/notes/1/0": upload(&seventh) }),
        )
    };
    let name = "step 7: the own file is not in the list";
    cases.runs(
        ROUND,
        name,
        input(&ninth, &[], listed("B")),
        gone(json!([["Missing", id("A")]])),
    );
    let name = "step 7: the own file is damaged";
    let raw = |hex: &str| json!({ "device_id": id("A"), "file": hex });
    let hand = gone(json!([["Unreadable", id("A")]]));
    cases.runs(ROUND, name, one(&raw("00"), listed("A")), hand);
    let name = "step 7: the own file is not recognised: notes 7 stays";
    let hand = json!({ "/reports": [["NotRecognised", id("A")]], "/notes": null });
    cases.runs(ROUND, name, one(&raw("593350560003"), listed("A")), hand);
    let name = "step 7: the own file is over 4 MiB: notes 7 stays";
    let large = json!(["59335056000201", { "repeat": "00", "times": 4_194_304 }]);
    let large = json!({ "device_id": id("A"), "file": large });
    let hand = json!({ "/reports": [["NotRecognised", id("A")]], "/notes": null });
    cases.runs(ROUND, name, one(&large, listed("A")), hand);
    let name = "step 7: the own file needs a newer version: notes 7 stays";
    let newer = with(eighth.clone(), json!({ "min_reader": 2 }));
    let hand = json!({ "/reports": [["NeedsNewerVersion", id("A")]], "/notes": null });
    cases.runs(ROUND, name, one(&newer, listed("A")), hand);
    let name = "step 7: the own file is in the list, but was not read: notes 7 stays";
    let hand = stated(complete(json!([])), json!({ "/notes": null }));
    cases.runs(ROUND, name, input(&ninth, &[], listed("A")), hand);

    let third = file("A", 3, 3, &tagged("A", 5), &plain(5));
    let mut knows_third = knows.clone();
    knows_third["1"] = json!([upload(&third), upload(&seventh)]);
    let vault = file("A", 9, 9, &tagged("A", 7), &knows_third);
    let name = "step 7: storage went back";
    let hand = json!({ "/reports": [["StorageWentBack"]], "/notes/7": null, "/save": "file" });
    cases.runs(ROUND, name, input(&vault, &[&third], listed("A")), hand);
    let noticed = file(
        "A",
        3,
        3,
        &tagged("A", 5),
        &note(plain(5), "6", json!(["1", "900"])),
    );
    knows_third["1"] = json!([upload(&noticed), upload(&seventh)]);
    let vault = file("A", 9, 9, &tagged("A", 7), &knows_third);
    let name = "step 7: the own file has a notice";
    let hand =
        json!({ "/reports": [["Moved", id("A"), "1", "900"]], "/notes/7": null, "/save": "file" });
    cases.runs(ROUND, name, input(&vault, &[&noticed], listed("A")), hand);
}

/// The file alone, without its mark.
fn ninth_file(saved: &Json) -> Json {
    let mut file = saved.clone();
    file.as_object_mut().unwrap().remove("mark");
    file
}

fn changed_slots(cases: &mut Cases) {
    let vault = |slots: &[Vec<u8>]| with_slots(a_vault(), slots);
    let from_b = |slots: &[Vec<u8>]| with_slots(other("B", 7, 2), slots);
    // 2 ms and a bit.
    let later_tick = 2 * 65_536 + 9;
    let old = [password_slot("A", 1, 1), kit_slot("A", 2, 1)];
    let mut brings = |name: &str, before: &[Vec<u8>], after: &[Vec<u8>], reports: Json| {
        let hand = complete(reports);
        cases.runs(
            ROUND,
            name,
            input(&vault(before), &[&from_b(after)], json!({})),
            hand,
        );
    };
    let password = json!(["PasswordChanged", id("B"), "2"]);
    let kit = json!(["KitChanged", id("B"), "2"]);
    let new_password = [password_slot("B", later_tick, 2), old[1].clone()];
    brings("a new password", &old, &new_password, json!([password]));
    let new_kit = [old[0].clone(), kit_slot("B", later_tick, 2)];
    brings("a new kit", &old, &new_kit, json!([kit]));
    let same = [password_slot("B", later_tick, 1), old[1].clone()];
    brings(
        "the same contents with a new stamp",
        &old,
        &same,
        json!([password]),
    );
    let strict = [old[0].clone(), empty_kit("B", later_tick)];
    brings(
        "a strict kit in place of a normal one",
        &old,
        &strict,
        json!([kit]),
    );
    let no_kit = [old[0].clone(), empty_kit("A", 2)];
    brings(
        "a normal kit in place of none",
        &no_kit,
        &new_kit,
        json!([kit]),
    );
    brings(
        "from one strict kit to another",
        &no_kit,
        &strict,
        json!([]),
    );
    brings("older slots change nothing", &new_password, &old, json!([]));
    let later = |device: &str, tick: u64, contents: &[u8]| {
        [later_password(device, tick, contents), old[1].clone()]
    };
    brings(
        "a new password of a later version",
        &old,
        &later("B", later_tick, &[3; 200]),
        json!([password]),
    );
    brings(
        "an empty password slot in place of another",
        &old,
        &later("B", later_tick, &[]),
        json!([password]),
    );
    brings(
        "from one empty password slot to another",
        &later("A", 1, &[]),
        &later("B", later_tick, &[]),
        json!([]),
    );

    let e = bytes(0x0e, 16);
    let edited = |stamps: &str, at: &str| entry(2, stamps, record([(1, single(at, text("x")))]));
    let has_erased = file("A", 4, 1, &shared([], [(&e, "A:5")]), &notes_at(10, 0));
    let b = file(
        "B",
        7,
        2,
        &shared([(&e, edited("A:5 B:8", "B:8"))], []),
        &notes_at(8, 0),
    );
    let hand = json!({
        "/reports": [["EntryCameBack", plain(&e)]],
        "/shared/3/0/0": e,
    });
    let name = "an erased entry comes back";
    cases.runs(ROUND, name, input(&has_erased, &[&b], json!({})), hand);
    let in_trash = trashed(edited("A:5", "A:5"), 9, "A:5");
    let vault = file("A", 4, 1, &shared([(&e, in_trash)], []), &notes_at(10, 0));
    let name = "an entry that only leaves the trash is not reported";
    cases.runs(
        ROUND,
        name,
        input(&vault, &[&b], json!({})),
        complete(json!([])),
    );
}

fn limits(cases: &mut Cases) {
    // Two slots of an unknown type, each of 140 KiB.
    let head = |id: u8| {
        let length = 140 * 1024_u32;
        let stamp = [&1_u64.to_be_bytes()[..], &[0xa1; 8], &length.to_be_bytes()].concat();
        hex(&[&[9][..], &[id; 16], &stamp].concat())
    };
    let slots = |id: u8| {
        let known = hex(&crate::vaults::small_slots());
        json!([known, head(id), { "repeat": "05", "times": 140 * 1024 }])
    };
    let vault = with(a_vault(), json!({ "slots": slots(1) }));
    let b = with(other("B", 7, 2), json!({ "slots": slots(2) }));
    let hand =
        json!({ "/outcome": "refused", "/error": "TooLarge", "/shared": null, "/notes": null });
    let name = "step 9: slots over 256 KiB";
    cases.runs(ROUND, name, input(&vault, &[&b], json!({})), hand);
    let saved = with(a_vault(), json!({ "slots": slots(1) }));
    let hand = json!({ "/outcome": "refused", "/notes/1": [json!(["4", short(&saved), "10"])] });
    let knows = note(notes_at(5, 0), "2", json!([known(&saved)]));
    let b = with(
        file("B", 7, 2, &empty(), &knows),
        json!({ "slots": slots(2) }),
    );
    let name = "step 9: refused, and the saved file is still remembered as an upload";
    cases.runs(ROUND, name, input(&saved, &[&b], json!({})), hand);

    // Notes 7 counts as 45 bytes, also where it is missing or shorter.
    let b = file("B", 7, 2, &empty(), &notes_at(5, 0));
    let merged = note(notes_at(10, 0), "2", json!([known(&b)]));
    let length = encoded(&set(&empty(), "/5", merged)).len();
    // The 20 bytes are those of setting 99 without its text.
    let most = LARGEST - 45 - length - 20;
    let complete = json!({ "/outcome": "complete", "/save": "file" });
    let refused = json!({ "/outcome": "refused", "/error": "TooLarge", "/notes": null });
    let short = note(notes_at(10, 0), "7", json!(["3", bytes(0xee, 32)]));
    for (name, notes, padding, hand) in [
        (
            "the largest file, without notes 7",
            notes_at(10, 0),
            most,
            &complete,
        ),
        (
            "the largest file, with notes 7",
            short.clone(),
            most,
            &complete,
        ),
        (
            "1 byte too much, without notes 7",
            notes_at(10, 0),
            most + 1,
            &refused,
        ),
        ("1 byte too much, with notes 7", short, most + 1, &refused),
    ] {
        let vault = file("A", 4, 1, &empty(), &notes);
        let vault = with(vault, json!({ "padding": padding }));
        let input = input(&vault, &[&b], json!({}));
        cases.runs(ROUND, format!("step 9: {name}"), input, hand.clone());
    }
}

/// The most contents of a file of 16 MiB with the small slots (sections 3 and 5 of format.md).
const LARGEST: usize = 511 * 32_768 - 4;

/// Entry number `n`, with one edit by A.
fn numbered(n: u8) -> (Json, Json) {
    (bytes(n, 16), entry(2, "A:5", json!({})))
}

/// Shared contents with this many entries. The first of them are in the trash or erased.
fn many(count: u8, trash: u8, erase: u8) -> Json {
    let mut contents = empty();
    let mut entries = vec![];
    let mut erased = vec![];
    for n in 1..=count {
        let (id, entry) = numbered(n);
        if n <= trash {
            entries.push(json!([id, trashed(entry, 900, "A:5")]));
        } else if n <= trash + erase {
            erased.push(json!([id, list("A:5")]));
        } else {
            entries.push(json!([id, entry]));
        }
    }
    contents["3"] = entries.into();
    contents["4"] = erased.into();
    contents
}

fn large(cases: &mut Cases) {
    let vault = |count: u8| file("A", 4, 1, &many(count, 0, 0), &notes_at(10, 0));
    let b = |count: u8, trash: u8, erase: u8| {
        file("B", 7, 2, &many(count, trash, erase), &notes_at(12, 0))
    };
    let asked = |ids: std::ops::RangeInclusive<u8>, what: &str| {
        let ids = ids.map(|n| json!([hex(&[n; 16]), what]));
        ids.collect::<Vec<_>>()
    };
    let mut asks = |name: &str,
                    count: u8,
                    trash: u8,
                    erase: u8,
                    more: Json,
                    questions: Vec<Json>| {
        let hand = if questions.is_empty() {
            complete(json!([]))
        } else {
            json!({ "/outcome": "waits", "/asked": questions, "/save": "nothing", "/shared": null, "/notes": null })
        };
        cases.runs(
            ROUND,
            name,
            input(&vault(count), &[&b(count, trash, erase)], more),
            hand,
        )
    };
    let none = || json!({});
    asks(
        "merging.md 8: 10 of 39",
        39,
        10,
        0,
        none(),
        asked(1..=10, "trashed"),
    );
    asks("merging.md 8: 10 of 40", 40, 10, 0, none(), vec![]);
    asks("merging.md 8: 9 of 12", 12, 9, 0, none(), vec![]);
    let mut both = asked(1..=4, "trashed");
    both.extend(asked(5..=10, "erased"));
    asks("trashed and erased count together", 12, 4, 6, none(), both);

    let answer = |ids: std::ops::RangeInclusive<u8>, shown: &str, keep: bool| {
        ids.map(|n| json!({ "id": hex(&[n; 16]), "shown": shown, "keep": keep }))
            .collect::<Vec<_>>()
    };
    let answers = |lists: &[Vec<Json>]| json!({ "answers": lists.concat() });
    let accepted = answers(&[answer(1..=10, "trashed", false)]);
    let result = asks("all are accepted", 12, 10, 0, accepted, vec![]);
    assert_eq!(result.pointer("/shared/3/9/1/4/0").unwrap(), "900");
    let some = answers(&[answer(1..=8, "trashed", false)]);
    asks(
        "two are not answered yet",
        12,
        10,
        0,
        some,
        asked(9..=10, "trashed"),
    );
    let worse = answers(&[answer(1..=10, "trashed", false)]);
    let mut now = asked(5..=10, "erased");
    asks(
        "shown as trashed, and erased now",
        12,
        4,
        6,
        worse,
        now.clone(),
    );
    now.truncate(1);
    let one = answers(&[answer(1..=1, "trashed", true)]);
    asks(
        "the same for one entry, which is no large removal",
        12,
        0,
        1,
        one,
        asked(1..=1, "erased"),
    );
    let better = answers(&[answer(1..=10, "erased", false)]);
    asks(
        "shown as erased, and only trashed now",
        12,
        10,
        0,
        better,
        vec![],
    );
    let changed = answers(&[
        answer(1..=10, "trashed", false),
        answer(1..=10, "trashed", true),
    ]);
    let result = asks(
        "a later answer replaces the earlier one",
        12,
        10,
        0,
        changed,
        vec![],
    );
    assert_eq!(result.pointer("/shared/3/0/1/2").unwrap(), &list("A:13"));

    // Entries that are in the trash already count neither as removed nor as visible.
    let before = file("A", 4, 1, &many(39, 20, 0), &notes_at(10, 0));
    let name = "erasing what was in the trash is no removal";
    let hand = complete(json!([]));
    cases.runs(
        ROUND,
        name,
        input(&before, &[&b(39, 0, 20)], json!({})),
        hand,
    );
    let hand = json!({ "/outcome": "waits", "/asked": asked(21..=30, "trashed") });
    let name = "10 of 19 visible ones, with 20 in the trash";
    cases.runs(
        ROUND,
        name,
        input(&before, &[&b(39, 30, 0)], json!({})),
        hand,
    );

    // All of them have an edit that B did not see.
    let mut edited = many(12, 0, 0);
    for entry in edited["3"].as_array_mut().unwrap() {
        entry[1]["2"] = list("A:6");
    }
    let vault = file("A", 4, 1, &edited, &notes_at(10, 0));
    let result = cases.runs(
        ROUND,
        "entries that stay are not removed",
        input(&vault, &[&b(12, 0, 11)], json!({})),
        json!({ "/outcome": "complete" }),
    );
    assert_eq!(result["shared"]["3"].as_array().unwrap().len(), 12);

    // What is reported by a round that waits.
    let slots = [password_slot("B", 9, 2), empty_kit("A", 1)];
    let b = with_slots(b(12, 10, 0), &slots);
    let unreadable = json!({ "device_id": id("C"), "file": "00" });
    let name = "a round that waits does not report a new password";
    let hand = json!({ "/outcome": "waits", "/reports": [["Unreadable", id("C")]] });
    let vault = file("A", 4, 1, &many(12, 0, 0), &notes_at(10, 0));
    cases.runs(
        ROUND,
        name,
        input(&vault, &[&b, &unreadable], json!({})),
        hand,
    );
    let both = json!([made_up(2, 2, 8)]);
    let theirs = note(notes_at(9, 0), "1", both.clone());
    let copy = file("A", 6, 9, &many(12, 10, 0), &theirs);
    let mut had = vault;
    had["notes"]["1"] = both;
    had["notes"]["7"] = json!(["3", bytes(7, 32)]);
    let hand = json!({ "/outcome": "waits", "/device_id": null, "/reports": [], "/notes/7": null, "/save": "file" });
    let name = "a round that waits after a split: only notes 7 goes";
    cases.runs(
        ROUND,
        name,
        input(&had, &[&copy], json!({ "new_id": id("N") })),
        hand,
    );
}

fn keeping(cases: &mut Cases) {
    let e = bytes(0x0e, 16);
    let live = entry(2, "A:5", record([(1, single("A:5", text("x")))]));
    let vault = file(
        "A",
        4,
        1,
        &shared([(&e, live.clone())], []),
        &notes_at(19, 0),
    );
    let keep = |shown: &str| {
        json!({
            "answers": [{ "id": plain(&e), "shown": shown, "keep": true }],
            "clock_wrong": true,
        })
    };
    let kept = |included: &str| {
        let mut entry = live.clone();
        entry["2"] = list(included);
        entry
    };
    let b = file("B", 7, 2, &shared([], [(&e, "A:5")]), &notes_at(8, 0));
    let hand = json!({
        "/shared/3": [[e, kept("A:20")]],
        "/shared/4": [[e, list("A:5")]],
        "/reports": [],
    });
    let name = "merging.md 8: keep, the example";
    cases.runs(ROUND, name, input(&vault, &[&b], keep("erased")), hand);
    let in_trash = shared([(&e, trashed(live.clone(), 9, "A:5"))], []);
    let b = file("B", 7, 2, &in_trash, &notes_at(30, 0));
    let hand = json!({ "/shared/3": [[e, trashed(kept("A:31"), 9, "A:5")]] });
    let name = "keep, an entry that would be trashed";
    cases.runs(ROUND, name, input(&vault, &[&b], keep("trashed")), hand);
}

fn old_slots(cases: &mut Cases) {
    let slots = [password_slot("A", 1, 1), kit_slot("A", 2, 1)];
    let vault = with_slots(a_vault(), &slots);
    let mut look = |name: &str, slots: &[Vec<u8>], password: bool, kit: bool| {
        let input = json!({ "vault": vault, "old_slots": with_slots(other("B", 7, 2), slots) });
        let hand = json!({ "/old_password": password, "/old_kit": kit });
        cases.runs(ROUND, format!("old slots, {name}"), input, hand);
    };
    look("the same", &slots, false, false);
    look(
        "another password",
        &[password_slot("A", 1, 2), slots[1].clone()],
        true,
        false,
    );
    look(
        "another stamp alone",
        &[password_slot("B", 1, 1), slots[1].clone()],
        true,
        false,
    );
    look(
        "another kit",
        &[slots[0].clone(), kit_slot("A", 1, 2)],
        false,
        true,
    );
    look(
        "no recovery code opens an empty slot",
        &[slots[0].clone(), empty_kit("A", 1)],
        false,
        false,
    );
    look(
        "no password opens an empty slot",
        &[later_password("B", 1, &[]), slots[1].clone()],
        false,
        false,
    );
    look(
        "a password of a later version",
        &[later_password("B", 1, &[3]), slots[1].clone()],
        true,
        false,
    );
    let foreign = with(other("B", 7, 2), json!({ "vault_id": hex(&[9; 16]) }));
    let input = json!({ "vault": vault, "old_slots": foreign });
    cases.stops(ROUND, "old slots, another vault", input, WrongPlace);
}

pub fn remember() -> Cases {
    let mut cases = Cases::default();
    let vault = |records: &[Json]| {
        file(
            "A",
            4,
            1,
            &empty(),
            &note(notes_at(10, 0), "2", json!(records)),
        )
    };
    let mut merges = |name: &str, before: &[Json], files: &[&Json], after: &[Json]| {
        let input = input(&vault(before), files, json!({}));
        cases.runs(REMEMBER, name, input, json!({ "/known": after }));
    };
    // B's files 10, 11 and 12, and a copy of B that uploads another file 11.
    let lists = |files: &[&Json]| {
        let uploads: Json = files.iter().map(|file| upload(file)).collect();
        note(notes_at(5, 0), "1", uploads)
    };
    let tenth = file("B", 10, 0x10, &empty(), &notes_at(5, 100));
    let eleventh = file("B", 11, 0x11, &empty(), &lists(&[&tenth]));
    let twelfth = file("B", 12, 0x12, &empty(), &lists(&[&tenth, &eleventh]));
    let copy = file("B", 11, 0x13, &empty(), &lists(&[&tenth]));
    let from = |device: &str, records: &[Json]| {
        file(
            device,
            3,
            0x20,
            &empty(),
            &note(notes_at(5, 0), "2", json!(records)),
        )
    };
    let sorted = |mut records: Vec<Json>| {
        records.sort_by_key(|record| (record[0].to_string(), record[2].to_string()));
        records
    };
    let example = "merging.md 7: remembering files";
    let [k_10, k_11, k_12, k_copy] = [&tenth, &eleventh, &twelfth, &copy].map(known);
    let name = format!("{example}, a newer file lists the older one");
    merges(
        &name,
        slice::from_ref(&k_11),
        &[&twelfth],
        slice::from_ref(&k_12),
    );
    let c = from("C", slice::from_ref(&k_11));
    let name = format!("{example}, a record of a file that is listed");
    merges(
        &name,
        slice::from_ref(&k_12),
        &[&c],
        &[k_12.clone(), known(&c)],
    );
    let d = from("D", slice::from_ref(&k_copy));
    let mut both = sorted(vec![k_12.clone(), k_copy.clone()]);
    both.push(known(&d));
    let name = format!("{example}, a copy of B");
    merges(&name, slice::from_ref(&k_12), &[&d], &both);

    // A backup after file 11.
    let backup = file("B", 12, 0x14, &empty(), &lists(&[&tenth, &eleventh]));
    let b = known_backup(&backup);
    let n = from("N", slice::from_ref(&b));
    let mut both = sorted(vec![k_11.clone(), b.clone()]);
    both.push(known(&n));
    let name = format!("{example}, a backup does not take the place of a file");
    merges(&name, slice::from_ref(&k_11), &[&n], &both);
    let name = format!("{example}, the same in the other order");
    merges(&name, &[b.clone(), known(&n)], &[&eleventh], &both);
    let after = file(
        "B",
        13,
        0x15,
        &empty(),
        &lists(&[&tenth, &eleventh, &backup]),
    );
    let name = format!("{example}, a later file lists the backup too");
    merges(&name, &both, &[&after], &[known(&after), known(&n)]);
    let name = "a file replaces the record of a backup with its fingerprint";
    let as_file = known(&backup);
    let c = from("C", slice::from_ref(&as_file));
    merges(
        name,
        slice::from_ref(&b),
        &[&c],
        &[as_file.clone(), known(&c)],
    );
    let name = "a backup does not replace the record of a file with its fingerprint";
    merges(
        name,
        &[as_file.clone(), known(&n)],
        &[&n],
        &[as_file, known(&n)],
    );
    let older = file("B", 11, 0x16, &empty(), &lists(&[&tenth]));
    let old_backup = known_backup(&older);
    let newer = file("B", 13, 0x17, &empty(), &lists(&[&older]));
    let c = from("C", &[known_backup(&newer)]);
    let name = "a backup takes the place of a backup that it lists";
    merges(
        name,
        &[old_backup],
        &[&c],
        &[known_backup(&newer), known(&c)],
    );

    let name = "a lower sequence alone removes nothing";
    let other_b = file("B", 13, 0x18, &empty(), &notes_at(5, 0));
    let both = sorted(vec![k_10.clone(), known(&other_b)]);
    merges(name, slice::from_ref(&k_10), &[&other_b], &both);
    let name = "the same file again";
    merges(
        name,
        slice::from_ref(&k_11),
        &[&eleventh],
        slice::from_ref(&k_11),
    );
    let name = "records of this device are not kept";
    let c = from(
        "C",
        &[known(&file(
            "A",
            4,
            1,
            &empty(),
            &note(notes_at(10, 0), "2", json!([])),
        ))],
    );
    merges(name, &[], &[&c], &[known(&c)]);

    // 25 uploads: all of them remove records, and the last 20 are kept.
    let all: Vec<_> = (1..=25)
        .map(|n| made_up(n, u8::try_from(n).unwrap(), n))
        .collect();
    let long = file(
        "B",
        26,
        0x19,
        &empty(),
        &note(notes_at(30, 0), "1", json!(all)),
    );
    let mut kept = known(&long);
    kept[4] = json!(all[5..]);
    let first = json!([device("B"), "1", bytes(1, 8), "0", []]);
    let name = "a file with 25 uploads: all count, and the last 20 are kept";
    merges(name, &[first], &[&long], slice::from_ref(&kept));
    let name = "an older file that is no longer among the last 20 gets a second record";
    let old = json!([device("B"), "1", bytes(1, 8), "0", []]);
    let c = from("C", slice::from_ref(&old));
    let mut both = sorted(vec![kept.clone(), old]);
    both.push(known(&c));
    merges(name, &[kept], &[&c], &both);
    cases
}
