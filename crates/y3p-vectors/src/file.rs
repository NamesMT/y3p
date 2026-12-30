//! Sections 3, 5 and 6 of format.md, up to step 14 of reading.

use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use y3p_core::Error::{
    Damaged, InvalidValue, NeedsNewerVersion, TooLarge, UnknownFormat, WrongPlace,
};
use y3p_core::crypto::{derive, seal};

use crate::body;
use crate::cases::{Cases, with};
use crate::example::{FORMAT, TICK, device, stated, stated_hex, up, vault, vault_key};
use crate::output::hex;
use crate::slots::{PREFIX, VERSION, example_slots, no_recovery, slot};

const BLOCK: usize = 32_768;
const MIB: usize = 1024 * 1024;

/// The names of the two cases whose files others use.
const EXAMPLE: &str = "format.md 12";
const TWO_BLOCKS: &str = "format.md 3: 32,765 bytes of contents take 2 blocks";

struct File {
    sequence: u64,
    min_reader: u16,
    slots: Vec<u8>,
}

impl File {
    fn example() -> Self {
        Self {
            sequence: 1,
            min_reader: 1,
            slots: example_slots(),
        }
    }

    /// Another sequence gives another key, so no key encrypts two bodies.
    fn numbered(sequence: u64) -> Self {
        Self {
            sequence,
            ..Self::example()
        }
    }

    fn header(&self) -> Vec<u8> {
        [
            &b"Y3PV"[..],
            &VERSION,
            &[1],
            &vault(),
            &device(),
            &self.sequence.to_be_bytes(),
            &self.min_reader.to_be_bytes(),
            &up::<32>(0xc0),
            &up::<24>(0xe0),
            &u32::try_from(self.slots.len()).unwrap().to_be_bytes(),
            &self.slots,
        ]
        .concat()
    }

    fn info(&self) -> Vec<u8> {
        let sequence = self.sequence.to_be_bytes();
        [PREFIX, b"file", &vault(), &device(), &sequence].concat()
    }

    fn key(&self) -> [u8; 32] {
        **derive(&[&vault_key()], &up::<32>(0xc0), &[&self.info()])
    }

    /// The file with this plain body, right or not.
    fn sealed(&self, plain: &[u8]) -> Vec<u8> {
        let header = self.header();
        let body = seal(&self.key(), &up(0xe0), &header, plain).unwrap();
        [header, body].concat()
    }
}

/// A plain body of this length that declares this many bytes of contents.
fn plain(declared: u32, contents: &[u8], length: usize) -> Vec<u8> {
    let mut plain = [&declared.to_be_bytes(), contents].concat();
    plain.resize(length, 0);
    plain
}

/// What a writer needs for this file. Slots and contents can be in parts.
fn new(file: &File, slots: Json, contents: Json) -> Json {
    json!({
        "vault_key": hex(&vault_key()),
        "vault_id": hex(&vault()),
        "device_id": hex(&device()),
        "sequence": file.sequence.to_string(),
        "min_reader": file.min_reader,
        "file_salt": hex(&up::<32>(0xc0)),
        "nonce": hex(&up::<24>(0xe0)),
        "slots": slots,
        "contents": contents,
    })
}

/// The limits of section 5, step 5. The largest files are not in their case, only their
/// fingerprints.
fn limits(cases: &mut Cases) {
    // One block less than 16 MiB: the header and the tag need room too.
    let most = 511 * BLOCK - 4;
    let contents = |length: usize| json!([{ "repeat": "07", "times": length }]);
    let slots = || hex(&example_slots()).into();

    let file = File::numbered(4);
    let declared = u32::try_from(most).unwrap();
    let whole = file.sealed(&plain(declared, &vec![7; most], 511 * BLOCK));
    let expect = json!({ "fingerprint": hex(&Sha256::digest(&whole)) });
    let name = "format.md 5, step 5: 511 blocks, the most under 16 MiB";
    cases.gives(name, new(&file, slots(), contents(most)), expect);
    let name = "format.md 5, step 5: 1 byte more, which is over 16 MiB";
    cases.refused(name, new(&file, slots(), contents(most + 1)), TooLarge);

    // Two unknown slots fill the rest. Neither is over the limit by itself.
    let filled = |total: usize| {
        let first = 131_000;
        let second = total - example_slots().len() - 37 - first - 37;
        let unknown = [(1, first), (2, second)]
            .map(|(id, length)| (slot(9, id, 1, device(), &vec![7; length]), length));
        let mut parts = vec![slots()];
        for (slot, length) in &unknown {
            parts.push(hex(&slot[..37]).into());
            parts.push(json!({ "repeat": "07", "times": length }));
        }
        let [(first, _), (second, _)] = unknown;
        (
            [example_slots(), first, second].concat(),
            Json::Array(parts),
        )
    };
    let (bytes, parts) = filled(256 * 1024);
    let file = File {
        slots: bytes,
        ..File::numbered(5)
    };
    let whole = file.sealed(&plain(0, &[], BLOCK));
    let expect = json!({ "fingerprint": hex(&Sha256::digest(&whole)) });
    let name = "format.md 5, step 5: 256 KiB of slots, the most";
    cases.gives(name, new(&file, parts, "".into()), expect);
    let (_, parts) = filled(256 * 1024 + 1);
    let name = "format.md 5, step 5: 1 byte over 256 KiB of slots";
    cases.refused(name, new(&file, parts, "".into()), TooLarge);
}

pub fn file() -> Cases {
    let mut cases = Cases::default();
    let place = json!({ "vault_id": hex(&vault()), "device_id": hex(&device()) });
    let mut gives = |name: &str, file: &File, contents: &[u8], json: Json| {
        let length = u32::try_from(contents.len()).unwrap();
        let blocks = (contents.len() + 4).div_ceil(BLOCK);
        let whole = file.sealed(&plain(length, contents, blocks * BLOCK));
        let input = new(file, hex(&file.slots).into(), json);
        let expect = json!({
            "info": hex(&file.info()),
            "body_key": hex(&file.key()),
            "file": hex(&whole),
            "fingerprint": hex(&Sha256::digest(&whole)),
        });
        if name == EXAMPLE {
            stated_hex(
                FORMAT,
                "**First 101 bytes of the file**```text",
                &whole[..101],
            );
            stated_hex(FORMAT, "info", &file.info());
            stated_hex(FORMAT, "body key", &file.key());
            stated_hex(FORMAT, "encrypted, start", &whole[464..496]);
            stated_hex(FORMAT, "tag", &whole[whole.len() - 16..]);
            stated(FORMAT, "| File length |", &format!("{} bytes", whole.len()));
            stated_hex(FORMAT, "| Fingerprint | `", &Sha256::digest(&whole));
        }
        cases.gives(name, input, expect);
        whole
    };
    let repeated = |times: usize| (vec![7; times], json!([{ "repeat": "07", "times": times }]));

    let body = body::example();
    let good = gives(EXAMPLE, &File::example(), &body, hex(&body).into());
    gives(
        "format.md 3: no contents take 1 block",
        &File::numbered(2),
        &[],
        "".into(),
    );
    let slots = [
        &example_slots()[..190],
        &no_recovery(TICK),
        &slot(9, 1, 5, [7; 8], b"later"),
    ];
    let other = File {
        sequence: u64::MAX,
        min_reader: u16::MAX,
        slots: slots.concat(),
    };
    let (contents, json) = repeated(32_764);
    let name = "format.md 3: 32,764 bytes of contents fill 1 block. Greatest sequence and minimum \
                reader version, unknown slot";
    gives(name, &other, &contents, json);
    let (contents, json) = repeated(32_765);
    let two_blocks = gives(TWO_BLOCKS, &File::numbered(3), &contents, json);

    // Parts of these two files.
    let part = |start: usize, end: usize| json!({ "file_of": EXAMPLE, "start": start, "end": end });
    let all = good.len();
    let changed = |at: usize, new: &str| {
        let after = at + new.len() / 2;
        json!([part(0, at), new, part(after, all)])
    };
    let read = |file: Json| json!({ "vault_key": hex(&vault_key()), "file": file });
    let expecting = |file: Json, place: &Json| with(read(file), json!({ "place": place }));

    let expect = json!({ "contents": hex(&body) });
    cases.gives(
        "step 11: the expected place",
        expecting(part(0, all), &place),
        expect.clone(),
    );
    cases.gives("step 11: no expected place", read(part(0, all)), expect);

    // Every wrong value in the header is before the place, the key and the body in the order
    // of the steps. Offsets: 0 magic, 4 version, 6 type, 31 sequence, 39 reader version, 97
    // length of the slots, 101 slots.
    let over = "00040001";
    let zeros = |times: usize| json!([{ "repeat": "00", "times": times }]);
    for (name, file, error) in [
        (
            "step 1 before 2: 1 byte over 16 MiB, all zero",
            zeros(16 * MIB + 1),
            TooLarge,
        ),
        ("step 2: 16 MiB, all zero", zeros(16 * MIB), UnknownFormat),
        (
            "step 2: a pairing code",
            hex(b"Y3PC\0\x01").into(),
            UnknownFormat,
        ),
        (
            "step 2 before 3: one wrong byte",
            "58".into(),
            UnknownFormat,
        ),
        ("step 2 before 4", changed(0, "583350560001"), UnknownFormat),
        ("step 3: empty", "".into(), Damaged),
        ("step 3: 1 byte", "59".into(), Damaged),
        ("step 3: 5 bytes", "59335056ff".into(), Damaged),
        (
            "step 4 before 5: a trial version",
            "59335056ff01".into(),
            UnknownFormat,
        ),
        (
            "step 4: another version before it",
            "593350560002".into(),
            UnknownFormat,
        ),
        ("step 4 before 6", changed(4, "000202"), UnknownFormat),
        ("step 5: 6 bytes", "593350560001".into(), Damaged),
        (
            "step 6 before 7: 7 bytes of type 2",
            "59335056000102".into(),
            NeedsNewerVersion,
        ),
        ("step 6: type 0", changed(6, "00"), NeedsNewerVersion),
        ("step 7: 100 bytes", part(0, 100), Damaged),
        (
            "step 7: sequence 0",
            changed(31, "0000000000000000"),
            Damaged,
        ),
        (
            "step 7 before 8: sequence 0 and too many slots",
            json!([
                part(0, 31),
                "0000000000000000",
                part(39, 97),
                over,
                part(101, all)
            ]),
            Damaged,
        ),
        (
            "step 8 before 9: over 262,144 bytes of slots",
            changed(97, over),
            TooLarge,
        ),
        (
            "step 9 before 10: 262,144 bytes of slots, not there",
            changed(97, "00040000"),
            Damaged,
        ),
        ("step 9: no body", part(0, 464), Damaged),
        ("step 9: a body of only a tag", part(0, 480), Damaged),
        ("step 9: 1 byte short", part(0, all - 1), Damaged),
        ("step 9: 1 byte long", json!([part(0, all), "00"]), Damaged),
        ("step 13: other nonce", changed(73, "e1"), Damaged),
        ("step 13: other file salt", changed(41, "c1"), Damaged),
        ("step 13: other sequence", changed(38, "02"), Damaged),
        (
            "step 13: other minimum reader version",
            changed(40, "02"),
            Damaged,
        ),
        ("step 13: other vault id", changed(7, "01"), Damaged),
        ("step 13: other device id", changed(23, "a2"), Damaged),
        (
            "step 13: forged date of the recovery slot",
            changed(308, "7f"),
            Damaged,
        ),
        (
            "step 13: Argon2id setting 1 changed to 2",
            changed(138, "02"),
            Damaged,
        ),
        (
            "step 13: first byte of the body",
            changed(464, "44"),
            Damaged,
        ),
        (
            "step 13: last byte of the tag",
            changed(all - 1, "59"),
            Damaged,
        ),
        (
            "step 13: without its recovery slot contents",
            json!([
                part(0, 97),
                "000000e3",
                part(101, 324),
                "00000000",
                part(464, all),
            ]),
            Damaged,
        ),
        (
            "step 13: header of this file, body of another",
            json!([
                part(0, 464),
                { "file_of": TWO_BLOCKS, "start": 464, "end": two_blocks.len() },
            ]),
            Damaged,
        ),
        (
            "step 13: second block cut off",
            json!([{ "file_of": TWO_BLOCKS, "start": 0, "end": two_blocks.len() - BLOCK }]),
            Damaged,
        ),
    ] {
        cases.refused(name, read(file), error);
    }

    let other_vault = json!({ "vault_id": hex(&up::<16>(1)), "device_id": hex(&device()) });
    let other_device = json!({ "vault_id": hex(&vault()), "device_id": hex(&up::<8>(0xa2)) });
    let bad_slots = changed(101, "02");
    let other_key = hex(&up::<32>(0x21));
    let short_key = hex(&up::<31>(0x20));
    for (name, input, error) in [
        (
            "credential: vault key of 31 bytes, and an empty file",
            json!({ "vault_key": short_key, "file": "" }),
            InvalidValue,
        ),
        (
            "step 7 before 11: minimum reader version 0, in another place",
            expecting(changed(39, "0000"), &other_vault),
            Damaged,
        ),
        (
            "step 10 before 11: wrong slots, in another place",
            expecting(bad_slots, &other_vault),
            Damaged,
        ),
        (
            "step 11: another vault",
            expecting(part(0, all), &other_vault),
            WrongPlace,
        ),
        (
            "step 11 before 13: another device, and a wrong vault key",
            json!({ "vault_key": other_key, "place": other_device, "file": part(0, all) }),
            WrongPlace,
        ),
        (
            "step 13: wrong vault key",
            json!({ "vault_key": other_key, "file": part(0, all) }),
            Damaged,
        ),
    ] {
        cases.refused(name, input, error);
    }

    // These open, so their writer had the key.
    let last = |declared: u32, at: usize| {
        let mut plain = plain(declared, &[], BLOCK);
        plain[at] = 1;
        plain
    };
    for (name, plain) in [
        ("1 byte more than there is", plain(32_765, &[], BLOCK)),
        ("2^32-1 bytes declared", plain(u32::MAX, &[], BLOCK)),
        ("a block too many", plain(32_764, &[], 2 * BLOCK)),
        ("first byte of the padding is not zero", last(100, 104)),
        (
            "last byte of the padding is not zero",
            last(32_763, BLOCK - 1),
        ),
    ] {
        let file = File::example().sealed(&plain);
        cases.refused(format!("step 14: {name}"), read(hex(&file).into()), Damaged);
    }
    // These open too, and nothing in them is wrong but the length of the body.
    for (name, plain) in [
        ("a body of 5 bytes that opens", plain(1, &[7], 5)),
        (
            "a body 1 byte over a block that opens",
            plain(32_765, &[7; 32_765], BLOCK + 1),
        ),
    ] {
        let file = File::example().sealed(&plain);
        cases.refused(format!("step 9: {name}"), read(hex(&file).into()), Damaged);
    }

    // A file over 4 MiB from storage: only the first 7 bytes decide.
    let stored = |start: Json, length: usize| {
        let zeros = json!({ "repeat": "00", "times": length - 7 });
        with(read(json!([start, zeros])), json!({ "from_storage": true }))
    };
    let large = 4 * MIB + 1;
    for (name, start, length, error) in [
        ("4 MiB, the most", part(0, 7), 4 * MIB, Damaged),
        ("1 byte over 4 MiB", part(0, 7), large, TooLarge),
        (
            "over 4 MiB, step 2: a pairing code",
            hex(b"Y3PC\0\x01\x01").into(),
            large,
            UnknownFormat,
        ),
        (
            "over 4 MiB, step 4: a trial version",
            "59335056ff0101".into(),
            large,
            UnknownFormat,
        ),
        (
            "over 4 MiB, step 6: type 2",
            "59335056000102".into(),
            large,
            NeedsNewerVersion,
        ),
        (
            "over 16 MiB, step 6: type 2",
            "59335056000102".into(),
            16 * MIB + 1,
            NeedsNewerVersion,
        ),
    ] {
        cases.refused(
            format!("from storage, {name}"),
            stored(start, length),
            error,
        );
    }
    limits(&mut cases);
    cases
}
