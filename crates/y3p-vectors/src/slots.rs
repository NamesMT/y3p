//! Section 4 of format.md.

use hkdf::Hkdf;
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use y3p_core::Error::{
    Damaged, InvalidValue, NeedsNewerVersion, PasswordTooShort, TooLarge, WrongCredential,
};
use y3p_core::crypto::{HashSetting, argon2id, seal};

use crate::cases::{Cases, with};
use crate::codes::password_bytes;
use crate::example::{
    FORMAT, PASSWORD, TICK, device, lock_key, recovery_code, secret_key, stated_hex, up, vault,
    vault_key,
};
use crate::notation::bytes;
use crate::output::hex;

pub const PREFIX: &[u8] = b"y3p/1/";
pub const VERSION: [u8; 2] = [0, 2];

const MAX_TICK: u64 = (1 << 63) - 1;

/// What the wrapped keys in a slot are made from.
struct New<'a> {
    vault: [u8; 16],
    tick: u64,
    device: [u8; 8],
    /// The byte in the authenticated data: 0 for a recovery slot.
    setting: u8,
    salt: [u8; 32],
    nonce: [u8; 24],
    ikm: &'a [u8],
}

pub fn hash(password: &[u8], salt: &[u8; 16], setting: u8) -> Vec<u8> {
    let setting = match setting {
        1 => HashSetting::Standard,
        2 => HashSetting::LowMemory,
        _ => panic!("no setting {setting}"),
    };
    argon2id(password, salt, setting).unwrap().to_vec()
}

/// A whole slot.
pub fn slot(kind: u8, id: u8, tick: u64, device: [u8; 8], contents: &[u8]) -> Vec<u8> {
    let length = u32::try_from(contents.len()).unwrap();
    [
        &[kind][..],
        &[id; 16],
        &tick.to_be_bytes(),
        &device,
        &length.to_be_bytes(),
        contents,
    ]
    .concat()
}

/// The end of the contents of a slot, and every value on the way there.
fn wrap(kind: u8, new: &New<'_>) -> (Vec<u8>, Json) {
    let name = if kind == 1 { "password" } else { "recovery" };
    let (root, hkdf) = Hkdf::<Sha256>::extract(Some(&new.salt), new.ikm);
    let key = |use_: &str| {
        let info = [PREFIX, name.as_bytes(), use_.as_bytes(), &new.vault].concat();
        let mut key = [0; 32];
        hkdf.expand(&info, &mut key).unwrap();
        key
    };
    let (wrap, check) = (key("/wrap"), key("/check"));
    let aad = [
        &VERSION[..],
        &[kind],
        &[0; 16],
        &new.vault,
        &new.tick.to_be_bytes(),
        &new.device,
        &[new.setting],
    ]
    .concat();
    let wrapped = seal(&wrap, &new.nonce, &aad, &[vault_key(), lock_key()].concat()).unwrap();
    let steps = json!({
        "root": hex(&root),
        "wrap": hex(&wrap),
        "check": hex(&check),
        "aad": hex(&aad),
        "wrapped_keys": hex(&wrapped),
    });
    let contents = [&new.salt[..], &new.nonce, &wrapped, &check].concat();
    (contents, steps)
}

struct Password<'a> {
    text: &'a str,
    setting: u8,
    hash_salt: [u8; 16],
    vault: [u8; 16],
    tick: u64,
    device: [u8; 8],
    salt: [u8; 32],
    nonce: [u8; 24],
}

impl Password<'_> {
    fn example() -> Self {
        Self {
            text: PASSWORD,
            setting: 1,
            hash_salt: up(0x60),
            vault: vault(),
            tick: TICK + 1,
            device: device(),
            salt: up(0x70),
            nonce: up(0x90),
        }
    }

    fn input(&self) -> Json {
        json!({
            "vault_id": hex(&self.vault),
            "tick": self.tick.to_string(),
            "device_id": hex(&self.device),
            "password": self.text,
            "secret_key": hex(&secret_key(&self.vault)),
            "vault_key": hex(&vault_key()),
            "lock_key": hex(&lock_key()),
            "setting": self.setting,
            "hash_salt": hex(&self.hash_salt),
            "slot_salt": hex(&self.salt),
            "nonce": hex(&self.nonce),
        })
    }

    fn slot(&self) -> (Vec<u8>, Json) {
        let hash = hash(&password_bytes(self.text), &self.hash_salt, self.setting);
        let new = New {
            vault: self.vault,
            tick: self.tick,
            device: self.device,
            setting: self.setting,
            salt: self.salt,
            nonce: self.nonce,
            ikm: &[&hash[..], &secret_key(&self.vault)].concat(),
        };
        let (end, steps) = wrap(1, &new);
        let contents = [&[self.setting][..], &self.hash_salt, &end].concat();
        let slot = slot(1, 0, self.tick, self.device, &contents);
        let steps = with(json!({ "hash": hex(&hash) }), steps);
        (slot.clone(), with(steps, json!({ "slot": hex(&slot) })))
    }
}

/// The password slot of the example.
pub fn example_password() -> Vec<u8> {
    Password::example().slot().0
}

fn recovery_slot(tick: u64) -> (Vec<u8>, Json) {
    let new = New {
        vault: vault(),
        tick,
        device: device(),
        setting: 0,
        salt: up(0xb0),
        nonce: up(0xd0),
        ikm: &recovery_code(),
    };
    let (contents, steps) = wrap(2, &new);
    let slot = slot(2, 0, tick, device(), &contents);
    (slot.clone(), with(steps, json!({ "slot": hex(&slot) })))
}

/// The recovery slot of the example.
pub fn example_recovery() -> Vec<u8> {
    recovery_slot(TICK + 2).0
}

pub fn example_slots() -> Vec<u8> {
    [example_password(), example_recovery()].concat()
}

/// The recovery slot of a vault without a normal kit.
pub fn no_recovery(tick: u64) -> Vec<u8> {
    slot(2, 0, tick, device(), &[])
}

/// A copy with other bytes from `at` on.
pub fn changed(bytes: &[u8], at: usize, new: &[u8]) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    bytes.splice(at..at + new.len(), new.iter().copied());
    bytes
}

/// A copy with one other bit in this byte.
pub fn flipped(bytes: &[u8], at: usize) -> Vec<u8> {
    changed(bytes, at, &[bytes[at] ^ 1])
}

pub fn password() -> Cases {
    let mut cases = Cases::default();
    let example = Password::example();
    let (good, steps) = example.slot();
    for (name, step) in [
        ("Argon2id", "hash"),
        ("root", "root"),
        ("wrap", "wrap"),
        ("check", "check"),
        ("aad", "aad"),
        ("wrapped keys", "wrapped_keys"),
        ("The whole slot, 222 bytes:```text", "slot"),
    ] {
        let value = steps[step].as_str().unwrap();
        crate::example::stated(FORMAT, name, value);
    }
    stated_hex(FORMAT, "| Secret key | `", &secret_key(&vault()));
    cases.gives("format.md 12", example.input(), steps);
    let other = Password {
        text: "\u{fb03}\u{e9}\u{301} １２",
        setting: 2,
        vault: up(0x11),
        tick: MAX_TICK,
        device: [0xff; 8],
        ..Password::example()
    };
    let name = "setting 2, a password that NFKC changes, and the last tick";
    cases.gives(name, other.input(), other.slot().1);

    let read = |slot: &[u8]| {
        json!({
            "vault_id": hex(&vault()),
            "password": PASSWORD,
            "secret_key": hex(&secret_key(&vault())),
            "slot": hex(slot),
        })
    };
    let but = |key: &str, value: Json| with(read(&good), json!({ key: value }));
    let refused = [
        (
            "credential: password too short",
            but("password", "abc".into()),
            PasswordTooShort,
        ),
        (
            "credential: secret key of 15 bytes",
            but("secret_key", hex(&up::<15>(0x40)).into()),
            InvalidValue,
        ),
        (
            "credential: password too short, and secret key of 15 bytes",
            with(
                but("password", "abc".into()),
                json!({ "secret_key": hex(&up::<15>(0x40)) }),
            ),
            PasswordTooShort,
        ),
        (
            "step 1: setting 3",
            read(&changed(&good, 37, &[3])),
            NeedsNewerVersion,
        ),
        (
            "step 1: empty slot",
            read(&slot(1, 0, TICK, device(), &[])),
            NeedsNewerVersion,
        ),
        (
            "credential before step 1: password too short, and setting 3",
            with(
                read(&changed(&good, 37, &[3])),
                json!({ "password": "abc" }),
            ),
            PasswordTooShort,
        ),
        (
            "step 2: wrong password",
            but("password", "horse-batterz".into()),
            WrongCredential,
        ),
        (
            "step 2: wrong secret key",
            but("secret_key", hex(&up::<16>(0x41)).into()),
            WrongCredential,
        ),
        (
            "step 2: slot of another vault",
            but("vault_id", hex(&up::<16>(1)).into()),
            WrongCredential,
        ),
        // Offsets: 37 setting, 38 hash salt, 54 slot salt, 86 nonce, 110 wrapped keys, 190 check.
        (
            "step 2: setting 1 changed to 2",
            read(&changed(&good, 37, &[2])),
            WrongCredential,
        ),
        (
            "step 2: other hash salt",
            read(&flipped(&good, 38)),
            WrongCredential,
        ),
        (
            "step 2: other slot salt",
            read(&flipped(&good, 54)),
            WrongCredential,
        ),
        (
            "step 2: other check value",
            read(&flipped(&good, 221)),
            WrongCredential,
        ),
        (
            "step 2 before 3: other check value and wrapped keys",
            read(&flipped(&flipped(&good, 190), 110)),
            WrongCredential,
        ),
        ("step 3: other nonce", read(&flipped(&good, 86)), Damaged),
        (
            "step 3: other wrapped keys",
            read(&flipped(&good, 110)),
            Damaged,
        ),
        ("step 3: forged tick", read(&flipped(&good, 24)), Damaged),
        (
            "step 3: forged device id",
            read(&flipped(&good, 32)),
            Damaged,
        ),
    ];
    for (name, input, error) in refused {
        cases.refused(name, input, error);
    }
    cases
}

pub fn recovery() -> Cases {
    let mut cases = Cases::default();
    let (good, steps) = recovery_slot(TICK + 2);
    stated_hex(FORMAT, "**Recovery slot**, 205 bytes:```text", &good);
    let new = |tick: u64, code: Json| {
        json!({
            "vault_id": hex(&vault()),
            "tick": tick.to_string(),
            "device_id": hex(&device()),
            "recovery_code": code,
        })
    };
    let random = json!({
        "vault_key": hex(&vault_key()),
        "lock_key": hex(&lock_key()),
        "slot_salt": hex(&up::<32>(0xb0)),
        "nonce": hex(&up::<24>(0xd0)),
    });
    let code = hex(&recovery_code());
    let input = |tick| with(new(tick, code.clone().into()), random.clone());
    cases.gives("format.md 12", input(TICK + 2), steps);
    cases.gives("tick 1", input(1), recovery_slot(1).1);
    let empty = no_recovery(TICK + 2);
    let name = "no recovery code: a strict kit, or no kit";
    cases.gives(
        name,
        new(TICK + 2, Json::Null),
        json!({ "slot": hex(&empty) }),
    );

    let read = |slot: &[u8]| json!({ "vault_id": hex(&vault()), "recovery_code": code, "slot": hex(slot) });
    let but = |key: &str, value: String| with(read(&good), json!({ key: value }));
    for (name, input, error) in [
        (
            "credential: recovery code of 17 bytes",
            but("recovery_code", hex(&up::<17>(0x50))),
            InvalidValue,
        ),
        ("step 1: empty slot", read(&empty), WrongCredential),
        (
            "step 2: wrong recovery code",
            but("recovery_code", hex(&up::<16>(0x51))),
            WrongCredential,
        ),
        (
            "step 2: slot of another vault",
            but("vault_id", hex(&up::<16>(1))),
            WrongCredential,
        ),
        // Offsets: 37 slot salt, 69 nonce, 93 wrapped keys, 173 check.
        (
            "step 2: other slot salt",
            read(&flipped(&good, 37)),
            WrongCredential,
        ),
        (
            "step 2 before 3: other check value and wrapped keys",
            read(&flipped(&flipped(&good, 173), 93)),
            WrongCredential,
        ),
        ("step 3: other nonce", read(&flipped(&good, 69)), Damaged),
        (
            "step 3: other wrapped keys",
            read(&flipped(&good, 93)),
            Damaged,
        ),
        ("step 3: forged tick", read(&flipped(&good, 24)), Damaged),
        (
            "step 3: forged device id",
            read(&flipped(&good, 32)),
            Damaged,
        ),
    ] {
        cases.refused(name, input, error);
    }
    cases
}

/// Reading the slots bytes of a file: steps 8 and 10 of section 6.
pub fn all() -> Cases {
    let mut cases = Cases::default();
    let (password, recovery) = (example_password(), example_recovery());
    let parsed = |kind: u8, id: u8, tick: u64, device: &[u8], contents: Json| {
        json!({
            "type": kind,
            "slot_id": hex(&[id; 16]),
            "tick": tick.to_string(),
            "device_id": hex(device),
            "contents": contents,
        })
    };
    let first = parsed(1, 0, TICK + 1, &device(), hex(&password[37..]).into());
    let second = parsed(2, 0, TICK + 2, &device(), hex(&recovery[37..]).into());
    let empty = parsed(2, 0, 5, &device(), "".into());
    let no_file = |_: &str| panic!("no file here");
    let mut gives = |name: &str, slots: Json, all: Json| {
        let fingerprint = Sha256::digest(bytes(&slots, &no_file));
        if name == "format.md 12" {
            stated_hex(FORMAT, "the slots fingerprint is `", &fingerprint);
        }
        let expect = json!({ "slots": all, "fingerprint": hex(&fingerprint) });
        cases.gives(name, json!({ "slots": slots }), expect);
    };
    let both = [&password[..], &recovery].concat();
    gives("format.md 12", hex(&both).into(), json!([first, second]));

    let short = [&password[..], &no_recovery(5)].concat();
    gives(
        "empty recovery slot",
        hex(&short).into(),
        json!([first, empty]),
    );

    // Type 0 is unknown too, and comes first. An unknown slot can hold anything, also nothing.
    let unknown = [
        slot(0, 9, 1, [0; 8], b"zero"),
        short.clone(),
        slot(3, 0, MAX_TICK, [0xff; 8], &[]),
        slot(3, 1, 7, device(), &[2]),
        slot(255, 0, 8, device(), &[0; 3]),
    ];
    let all = json!([
        parsed(0, 9, 1, &[0; 8], hex(b"zero").into()),
        first,
        empty,
        parsed(3, 0, MAX_TICK, &[0xff; 8], "".into()),
        parsed(3, 1, 7, &device(), "02".into()),
        parsed(255, 0, 8, &device(), "000000".into()),
    ]);
    gives(
        "unknown types, and the last tick",
        hex(&unknown.concat()).into(),
        all,
    );

    // A password slot of a later version can hold anything after its first byte, or nothing.
    for (name, contents) in [
        ("empty password slot", vec![]),
        (
            "password slot with setting 3",
            [&[3], &password[38..]].concat(),
        ),
        ("password slot with setting 0, 1 byte", vec![0]),
        ("password slot with setting 255, 200 bytes", vec![255; 200]),
    ] {
        let slots = [slot(1, 0, 6, device(), &contents), no_recovery(5)];
        let later = parsed(1, 0, 6, &device(), hex(&contents).into());
        gives(name, hex(&slots.concat()).into(), json!([later, empty]));
    }

    // An unknown slot that fills all slots up to a length.
    let filled = |length: usize| {
        let contents = json!({ "repeat": "07", "times": length - short.len() - 37 });
        let head = slot(9, 0, 1, device(), &vec![7; length - short.len() - 37]);
        let start = [&short[..], &head[..37]].concat();
        (json!([hex(&start), contents]), json!([contents]))
    };
    let (slots, contents) = filled(256 * 1024);
    let last = parsed(9, 0, 1, &device(), contents);
    gives(
        "256 KiB together, the most",
        slots,
        json!([first, empty, last]),
    );

    let (too_long, _) = filled(256 * 1024 + 1);
    cases.refused(
        "step 8: 1 byte over 256 KiB",
        json!({ "slots": too_long }),
        TooLarge,
    );
    let not_slots = json!([{ "repeat": "ff", "times": 256 * 1024 + 1 }]);
    let name = "step 8 before 10: over 256 KiB and not even slots";
    cases.refused(name, json!({ "slots": not_slots }), TooLarge);

    let password_with = |at: usize, new: &[u8]| [changed(&password, at, new), no_recovery(5)];
    let recovery_of = |length: usize| [password.clone(), slot(2, 0, 5, device(), &vec![7; length])];
    let longer = slot(1, 0, 5, device(), &[&password[37..], &[0]].concat());
    let shorter = slot(1, 0, 5, device(), &password[37..221]);
    let later = slot(1, 1, 5, device(), &[3]);
    let low_memory = slot(1, 0, 5, device(), &[2; 186]);
    for (name, slots) in [
        ("no slots", vec![]),
        ("no recovery slot", password.clone()),
        ("no password slot", recovery.clone()),
        ("recovery slot first", [&recovery[..], &password].concat()),
        (
            "two password slots",
            [&password[..], &password, &recovery].concat(),
        ),
        ("two recovery slots", [&both[..], &recovery].concat()),
        (
            "unknown slots with ids not in order",
            [
                &short[..],
                &slot(3, 2, 1, device(), &[]),
                &slot(3, 1, 1, device(), &[]),
            ]
            .concat(),
        ),
        (
            "unknown slot twice",
            [
                &short[..],
                &slot(3, 1, 1, device(), &[]),
                &slot(3, 1, 2, device(), &[]),
            ]
            .concat(),
        ),
        (
            "password slot with another id",
            password_with(16, &[1]).concat(),
        ),
        (
            "recovery slot with another id",
            [&password[..], &slot(2, 1, 5, device(), &[])].concat(),
        ),
        (
            "second recovery slot with another id",
            [&short[..], &slot(2, 1, 5, device(), &[])].concat(),
        ),
        ("tick 0", password_with(17, &[0; 8]).concat()),
        (
            "tick 2^63",
            password_with(17, &(1_u64 << 63).to_be_bytes()).concat(),
        ),
        (
            "tick 0 in an unknown slot",
            [&short[..], &slot(9, 0, 0, device(), &[])].concat(),
        ),
        (
            "password slot of a later version with another id",
            [later, no_recovery(5)].concat(),
        ),
        (
            "password slot with setting 2, 1 byte long",
            [low_memory, no_recovery(5)].concat(),
        ),
        (
            "password slot 1 byte short",
            [shorter, no_recovery(5)].concat(),
        ),
        (
            "password slot 1 byte long",
            [longer, no_recovery(5)].concat(),
        ),
        ("recovery slot 1 byte short", recovery_of(167).concat()),
        ("recovery slot 1 byte long", recovery_of(169).concat()),
        ("cut in the head of a slot", both[..222 + 36].to_vec()),
        ("cut in the contents of a slot", both[..426].to_vec()),
        ("1 byte left over", [&short[..], &[0]].concat()),
        (
            "contents of 2^32-1 bytes",
            changed(&short, short.len() - 4, &[0xff; 4]),
        ),
    ] {
        cases.refused(
            format!("step 10: {name}"),
            json!({ "slots": hex(&slots) }),
            Damaged,
        );
    }
    cases
}
