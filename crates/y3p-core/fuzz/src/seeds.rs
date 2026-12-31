//! What the corpus of each target starts with.

use std::collections::BTreeMap;

use y3p_core::cbor::{Value, decode, encode};
use y3p_core::crypto::{HashSetting, RecoveryCode, SecretKey};
use y3p_core::limits::MAX_TICK;
use y3p_core::test_tools::skip_argon2id;
use y3p_core::{Kit, Slots, decode_body, encode_body, open_file, write_kit};

use crate::codes::Code;
use crate::files::{AS_WRITTEN, MORE_PADDING, OTHER_LENGTH, OTHER_PADDING, key};
use crate::rounds::{Choices, write_file};
use crate::vectors::add_vectors;
use crate::world::{CODE, DEVICES, KEY, Story, VAULT, world};
use crate::{NOW, part};

/// One input. A target accepts it, unless its name starts with `bad_`, or with `other_` if
/// it can be either.
pub struct Seed {
    pub target: &'static str,
    pub name: String,
    pub data: Vec<u8>,
}

/// All seeds of all targets.
pub fn seeds() -> Vec<Seed> {
    skip_argon2id(true);
    let mut seeds = vec![];
    let mut add = |target, name: &str, parts: &[&[u8]]| {
        seeds.push(Seed {
            target,
            name: name.to_owned(),
            data: parts.concat(),
        });
    };

    for (at, bytes) in published().iter().enumerate() {
        add("cbor", &format!("other_published_{at}"), &[bytes]);
        add("password", &format!("other_published_{at}"), &[bytes]);
    }
    add_files(&mut add);
    add_rounds(&mut add);
    add_codes(&mut add);
    add(
        "site_passkey",
        "bad_handle",
        &[&[0], &part(&[1; 65]), &part(b"new")],
    );
    add(
        "site_passkey",
        "bad_unverified_prf",
        &[&[4], &part(b"a"), &part(b"new"), &part(b"")],
    );
    add(
        "site_passkey",
        "bad_sign_in",
        &[&[1], &part(b"a"), &part(b"new")],
    );
    add_vectors(&mut add);
    seeds
}

pub(crate) type Add<'a> = dyn FnMut(&'static str, &str, &[&[u8]]) + 'a;

/// Values that others have published.
fn published() -> Vec<Vec<u8>> {
    let files = [
        include_str!("../../tests/published/argon2id.txt"),
        include_str!("../../tests/published/hkdf-sha256.txt"),
        include_str!("../../tests/published/xchacha20-poly1305.txt"),
    ];
    let lines = files.iter().flat_map(|text| text.lines());
    let lines = lines.filter(|line| !line.starts_with('#'));
    let values = lines.filter_map(|line| line.split_once('='));
    let byte = |pair: &[u8]| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap();
    values
        .map(|(_, digits)| digits.trim().as_bytes().chunks(2).map(byte).collect())
        .collect()
}

/// The slots and the contents of a file of the world.
fn read(file: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let (header, body) = open_file(file, &key(), None).unwrap();
    (header.slots.to_bytes(), body.to_vec())
}

fn add_files(add: &mut Add<'_>) {
    let world = world();
    for Story { name, stored, .. } in &world.stories {
        let bodies = stored.values().map(|file| read(file));
        let bodies: Vec<_> = bodies.collect();
        for (at, (slots, body)) in bodies.iter().enumerate() {
            let name = &format!("{name}_{at}");
            let file = [
                &[1, 1][..],
                &7_u64.to_be_bytes(),
                &part(slots),
                &[AS_WRITTEN, 0, 0, 0, 0],
            ];
            add("open_file", name, &[&file.concat(), body]);
            add("body", name, &[&[1], body]);
            add("cbor", &format!("bad_{name}"), &[body]);
        }
        let [(_, a), .., (_, b)] = &bodies[..] else {
            panic!("{name}: one file");
        };
        add("merge", name, &[&part(a), &part(b)]);
    }

    let file = &world.saved[0].file;
    let (slots, body) = read(file);
    add("open_file", "whole", &[&[0], file]);
    let start = &file[..101 + slots.len()];
    add("header", "start", &[&[0], start]);
    let newer = &world.newer_slots;
    let length = u32::try_from(newer.len()).unwrap().to_be_bytes();
    add(
        "header",
        "newer_slots",
        &[&[0], &start[..97], &length, newer],
    );
    let slots_of_file = Slots::from_bytes(&slots).unwrap();
    let mut parts = vec![1];
    for slot in [slots_of_file.password(), slots_of_file.recovery()] {
        let slot = slot.unwrap();
        parts.extend([slot.kind, 0]);
        parts.extend(slot.stamp.tick.to_be_bytes());
        parts.push(slot.stamp.device.0[0]);
        parts.extend(part(&slot.contents));
    }
    add("header", "slots", &[&parts]);
    let unknown = [&[3, 7][..], &1_u64.to_be_bytes(), &[7], &part(b"later")];
    add("header", "unknown_slot", &[&parts, &unknown.concat()]);
    let later = [
        &[1, 1, 0][..],
        &1_u64.to_be_bytes(),
        &[7],
        &part(b"\x03later"),
    ];
    let recovery = slots_of_file.recovery().unwrap();
    let stamp = [&recovery.stamp.tick.to_be_bytes()[..], &[7]].concat();
    let recovery = [&[2, 0][..], &stamp, &part(&recovery.contents)];
    add(
        "header",
        "later_password",
        &[&later.concat(), &recovery.concat()],
    );
    for (name, change, number) in [
        ("bad_length", OTHER_LENGTH, 7),
        ("bad_padding", OTHER_PADDING, 7),
        ("bad_more_padding", MORE_PADDING, 0),
    ] {
        let start = [&[1, 1][..], &7_u64.to_be_bytes(), &part(&slots)].concat();
        let change = [&[change][..], &u32::to_be_bytes(number)].concat();
        add("open_file", name, &[&start, &change, &body]);
    }
    let read_only = [&[1, 2][..], &7_u64.to_be_bytes(), &part(&slots), &[0; 5]].concat();
    let later = with_more(&body, true);
    add("open_file", "read_only", &[&read_only, &later]);
    add("body", "read_only", &[&[2], &later]);
    add("body", "bad_later", &[&[1], &later]);
    let more = with_more(&body, false);
    add("body", "more", &[&[1], &more]);
    add("merge", "more", &[&part(&body), &part(&more)]);

    let (shared, _) = decode_body(&body, 1, DEVICES[0]).unwrap();
    let records = shared.entries.values().map(|entry| &entry.fields).take(2);
    let records = records.chain(shared.devices.values());
    let fields = records.chain([&shared.settings]).flat_map(BTreeMap::values);
    for (at, field) in fields.enumerate() {
        let bytes = encode(&field.to_value()).unwrap();
        add("cbor", &format!("field_{at}"), &[&bytes]);
    }
}

/// A body with what no version writes yet: reserved fields, and keys that a later version can
/// use while this one still reads the file. `needs_later`: also those that this one refuses.
fn with_more(body: &[u8], needs_later: bool) -> Vec<u8> {
    let bytes = |bytes: &[u8]| Value::Bytes(bytes.to_vec());
    let record = Value::Map(vec![(1, Value::Array(vec![Value::Uint(2), Value::Null]))]);
    let row = Value::Array(vec![bytes(&[1]), record]);
    let key = vec![bytes(&[3; 16]), bytes(&[4; 8]), Value::Uint(5)];
    let stamp = vec![Value::Uint(1), bytes(&DEVICES[1].0)];
    let item = vec![Value::Array(key), Value::Array(stamp), Value::Bool(true)];
    let items = Value::Array(vec![Value::Array(item)]);
    let unknown_items = Value::Array(vec![Value::Uint(3), items]);
    let moved = Value::Array(vec![Value::Uint(1), Value::Uint(NOW)]);

    let mut pairs = decode(body).unwrap().into_map().unwrap();
    for (key, value) in &mut pairs {
        match value {
            Value::Map(settings) if *key == 1 => {
                settings.push((4, unknown_items.clone()));
                if needs_later {
                    let unknown = vec![Value::Uint(4), Value::Null];
                    settings.push((9, Value::Array(unknown)));
                }
            }
            Value::Map(notes) => {
                notes.extend([(6, moved.clone()), (16, Value::Bool(true))]);
                if needs_later {
                    notes.push((9, Value::Null));
                }
            }
            _ => {}
        }
    }
    pairs.push((16, Value::Array(vec![row])));
    if needs_later {
        pairs.push((6, Value::Null));
    }
    encode(&Value::Map(pairs)).unwrap().to_vec()
}

fn add_rounds(add: &mut Add<'_>) {
    let everything = Choices {
        knows_list: true,
        ..Choices::default()
    };
    for Story { name, ours, stored } in &world().stories {
        let files = stored.iter();
        let files = files.map(|(device, file)| write_file(*device, file, &read(file).1));
        let files: Vec<_> = files.collect();
        let files = files.concat();
        let ours = *ours;
        for (name, choices) in [
            (name.to_string(), Choices { ours, ..everything }),
            (
                format!("{name}_keep"),
                Choices {
                    ours,
                    keeps: true,
                    clock: 1,
                    ..everything
                },
            ),
            (
                format!("{name}_stop"),
                Choices {
                    ours,
                    stops: true,
                    clock: 2,
                    ..everything
                },
            ),
        ] {
            add("round", &name, &[&[choices.byte(), 0b1111], &files]);
        }

        if *name == "other_removed" {
            let choices = Choices {
                ours,
                merges_removed: true,
                ..everything
            };
            let data = [&[choices.byte(), 0b1111], &files[..]];
            add("round", "other_removed_merged", &data);
        }
        if *name == "other_edited" {
            let (device, file) = stored.last_key_value().unwrap();
            let file = write_file(*device, file, &with_more(&read(file).1, false));
            add("round", "more", &[&[everything.byte(), 0b0011], &file]);
        }
        // No tick is left for what the user wants to keep.
        if *name == "all_trashed" {
            let (device, file) = stored.last_key_value().unwrap();
            let (shared, mut notes) = decode_body(&read(file).1, 1, *device).unwrap();
            notes.last_tick = MAX_TICK;
            let body = encode_body(&shared, &notes, *device).unwrap();
            let choices = Choices {
                keeps: true,
                ..everything
            };
            let file = write_file(*device, file, &body);
            add("round", "refused", &[&[choices.byte(), 0b0011], &file]);
            add(
                "round",
                "bad_twice",
                &[&[choices.byte(), 0b0011], &file, &file],
            );
        }
    }
    // A file of another version, one that needs a later one, and one that is damaged.
    let files = [
        &[1 | 4][..],
        &part(b"Y3PV\xff\x01\x01"),
        &[2 | 32, 1],
        &part(b""),
        &[3, 1],
        &part(b""),
    ];
    let choices = [everything.byte(), 0];
    add("round", "unreadable", &[&choices, &files.concat()]);
}

fn add_codes(add: &mut Add<'_>) {
    let secret = || SecretKey::of(VAULT, &key());
    let kits = [
        (
            "normal",
            Kit::Normal(RecoveryCode::from_bytes(&CODE).unwrap()),
        ),
        ("strict", Kit::Strict(secret())),
    ];
    for (name, kit) in kits {
        let code = write_kit(&kit);
        add("kit", name, &[code.as_bytes()]);
        let typed = code.to_lowercase().replace('-', " ").replace('0', "o");
        add("kit", &format!("{name}_typed"), &[typed.as_bytes()]);
        add(
            "kit",
            &format!("bad_{name}"),
            &[code.replacen('0', "2", 1).as_bytes(), b"U"],
        );
    }

    for (name, password) in [
        ("plain", "horse-battery"),
        ("composed", "caf\u{e9} e\u{301}"),
        ("wide", "１２３４ ｶﾞ"),
        ("marks", "a\u{323}\u{307}\u{1e9b}\u{fdfa}"),
        ("hangul", "\u{1112}\u{1161}\u{11ab}각한글"),
        ("bad_short", "abe\u{301}"),
    ] {
        add("password", name, &[password.as_bytes()]);
    }

    let map = |values: Vec<Value>| Value::Map((1..).zip(values).collect());
    let text = |text: &str| Value::Text(text.to_owned());
    let bytes = |bytes: &[u8]| Value::Bytes(bytes.to_vec());
    let server = vec![text("https://y3p.test"), text("code")];
    let mut s3 = ["https://s3.test", "eu", "bucket", "", "id", "secret"]
        .map(text)
        .to_vec();
    s3.push(Value::Bool(true));
    let device =
        |device, sequence| Value::Array(vec![bytes(device), Value::Uint(sequence), bytes(&[9; 8])]);
    let [a, b, ..] = &DEVICES;
    let drive = ["1234", "ana@mail.test", "folder"].map(text).to_vec();
    let one_drive = ["tenant.1234", "alex@mail.test"].map(text).to_vec();
    for (name, kind, settings) in [
        ("server", 1, server),
        ("s3", 2, s3),
        ("drive", 3, drive),
        ("onedrive", 4, one_drive),
    ] {
        let storage = Value::Array(vec![Value::Uint(kind), map(settings)]);
        let devices = Value::Array(vec![device(&a.0, 3), device(&b.0, 1)]);
        let pairing = map(vec![
            bytes(&VAULT.0),
            bytes(secret().as_bytes()),
            storage.clone(),
            bytes(&KEY),
            devices,
        ]);
        let update = Value::Map(vec![(1, bytes(&VAULT.0)), (3, storage)]);
        for (purpose, contents) in [("pairing", pairing), ("update", update)] {
            let contents = encode(&contents).unwrap();
            for setting in [HashSetting::Standard, HashSetting::LowMemory] {
                let code = Code {
                    is_sealed: true,
                    is_update: purpose == "update",
                    setting,
                };
                let name = format!("{purpose}_{name}_{}", code.byte());
                add("pairing", &name, &[&[code.byte()], &contents]);
                let whole = Code {
                    is_sealed: false,
                    ..code
                };
                let text = code.seal(setting, &[1; 16], &[2; 24], &contents);
                add(
                    "pairing",
                    &format!("{name}_whole"),
                    &[&[whole.byte()], text.as_bytes()],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use y3p_core::{Report, RoundOutcome, ToSave};

    use super::seeds;
    use crate::world::DEVICES;
    use crate::{body, cbor, header, kit, merge, open_file, pairing, password, round};

    /// Changed contents never get past the tag, and most random bytes are no contents. So
    /// each target needs seeds that get past every check.
    #[test]
    fn targets_accept_their_seeds() {
        let mut targets = BTreeMap::new();
        for seed in seeds() {
            let run = match seed.target {
                "cbor" => cbor,
                "header" => header,
                "open_file" => open_file,
                "body" => body,
                "merge" => merge,
                "round" => |data: &[u8]| round(data).is_some(),
                "kit" => kit,
                "pairing" => pairing,
                "password" => password,
                "site_passkey" => crate::site_passkey,
                other => panic!("no target {other}"),
            };
            let accepted = run(&seed.data);
            let (target, name) = (seed.target, seed.name);
            if !name.starts_with("other_") {
                assert_eq!(accepted, !name.starts_with("bad_"), "{target} {name}");
            }
            let names: &mut BTreeSet<_> = targets.entry(target).or_default();
            assert!(names.insert(name), "two seeds of {target} with one name");
        }
        assert_eq!(targets.len(), 10);
    }

    #[test]
    fn seeds_of_rounds_end_in_every_way() {
        let seeds = seeds().into_iter().filter(|seed| seed.target == "round");
        let ends = seeds.map(|seed| (seed.name, round(&seed.data)));
        let ends: BTreeMap<_, _> = ends.collect();
        let end = |name: &str| ends[name].as_ref().unwrap();

        // The bodies of the vectors are read in a round too.
        for (name, end) in &ends {
            let reports = end.iter().flat_map(|end| &end.reports);
            let mut unread = reports.filter(|report| matches!(report, Report::Unreadable(_)));
            assert!(!name.starts_with("vector_") || unread.next().is_none());
        }

        // The files are the same ones as in the story, so the devices know them.
        assert_eq!(end("nothing_new").to_save, ToSave::Nothing);
        assert_eq!(end("nothing_new").reports, []);
        assert_eq!(end("other_edited").to_save, ToSave::File);
        assert!(matches!(end("copied").to_save, ToSave::AsNewDevice { .. }));
        assert_eq!(end("sent_by_a_copy").to_save, ToSave::File);
        assert_eq!(end("unseen_edit").to_save, ToSave::File);
        assert_eq!(end("removed").outcome, RoundOutcome::Removed);
        let [a, b, c, d] = DEVICES;
        let older = [Report::OlderThanKnown(b), Report::StorageWentBack];
        assert_eq!(end("older_files").reports, older);
        assert_eq!(end("more").reports.len(), 1);

        // Storage has a file of `b`, and says that it has none.
        let mut reports = end("unreadable").reports.clone();
        reports.sort();
        let expected = [
            Report::Unreadable(d),
            Report::NotRecognised(b),
            Report::NeedsNewerVersion(c),
            Report::Missing(a),
            Report::Missing(b),
        ];
        assert_eq!(reports, expected);
        for name in [
            "all_trashed",
            "all_erased",
            "all_trashed_keep",
            "all_erased_keep",
        ] {
            assert!(end(name).asked);
            assert_eq!(end(name).outcome, RoundOutcome::Complete);
        }
        // What a round changes for the user, unless it is stopped.
        let late = Report::RemovedDeviceChanged(b);
        assert!(end("other_removed").reports.contains(&late));
        assert!(!end("other_removed_merged").reports.contains(&late));
        assert_eq!(end("other_removed_stop").reports, [late]);
        let changes = &end("password_changed").reports;
        assert!(matches!(
            changes[..],
            [Report::PasswordChanged { .. }, Report::KitChanged { .. }]
        ));
        assert_eq!(end("password_changed_stop").reports, []);
        assert_eq!(end("unseen_edit").reports, []);

        let refused = &end("refused").outcome;
        assert_eq!(
            *refused,
            RoundOutcome::Refused(y3p_core::Error::ClockExhausted)
        );
    }
}
