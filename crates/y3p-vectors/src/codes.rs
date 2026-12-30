//! Sections 1, 2, 3 and 6 of codes.md.

use hmac::{EagerHash, Hmac, KeyInit, Mac};
use serde_json::{Value as Json, json};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use unicode_normalization::UnicodeNormalization;
use y3p_core::Error::{
    InvalidValue, NeedsNewerVersion, NotAllowedForType, NotFound, PasswordTooShort, TypingMistake,
};

use crate::cases::Cases;
use crate::contents::{bytes, entry, history, shared, trashed};
use crate::example::{CODES, recovery_code, stated, stated_hex, up};
use crate::output::hex;

const SYMBOLS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The password as it is hashed.
pub fn password_bytes(text: &str) -> Vec<u8> {
    text.nfkc().collect::<String>().into_bytes()
}

pub fn nfkc() -> Cases {
    let mut cases = Cases::default();
    for (name, text, bytes) in [
        ("codes.md 1: one code point", "\u{e9}abc", "c3a9616263"),
        ("codes.md 1: letter and accent", "e\u{301}abc", "c3a9616263"),
        ("codes.md 1: full width", "１２３４", "31323334"),
        (
            "codes.md 1: a space at the end counts",
            "1234 ",
            "3132333420",
        ),
        ("codes.md 1: ligature", "\u{fb03}a", "66666961"),
        ("a space at the start counts", " 1234", "2031323334"),
        ("only spaces", "    ", "20202020"),
        ("a no-break space becomes a space", "a\u{a0}bc", "61206263"),
        ("upper and lower case stay", "ABcd", "41426364"),
        (
            "4 code points of 4 bytes",
            "😀😀😀😀",
            &"f09f9880".repeat(4),
        ),
        (
            "accents are put in order",
            "abcq\u{301}\u{323}",
            "61626371cca3cc81",
        ),
        (
            "an accent of the same class blocks the next one",
            "bcda\u{305}\u{301}",
            "62636461cc85cc81",
        ),
        (
            "Hangul is composed",
            "\u{1112}\u{1161}\u{11ab}123",
            "ed959c313233",
        ),
        // U+11A7 is just before the first final consonant.
        (
            "Hangul syllable before U+11A7 stays",
            "\u{ac00}\u{11a7}12",
            "eab080e186a73132",
        ),
        (
            "Hangul letters before U+11A7",
            "\u{1100}\u{1161}\u{11a7}12",
            "eab080e186a73132",
        ),
        (
            "a letter that is never composed again",
            "\u{958}abc",
            "e0a495e0a4bc616263",
        ),
        ("unassigned code points stay", "abc\u{378}", "616263cdb8"),
        ("new in Unicode 18, U+0558", "abc\u{558}", "616263d5a7"),
        ("new in Unicode 18, U+209D", "abc\u{209d}", "61626377"),
    ] {
        assert_eq!(hex(&password_bytes(text)), bytes, "{name}");
        cases.gives(
            name,
            json!({ "text": text }),
            json!({ "password_bytes": bytes }),
        );
    }
    for (name, text) in [
        ("codes.md 1: 3 letters", "abc"),
        ("codes.md 1: 1 code point", "\u{e9}"),
        ("codes.md 1: 2 code points that become 1", "e\u{301}"),
        ("empty", ""),
        ("4 code points that become 3", "abe\u{301}"),
        ("3 code points of 4 bytes", "😀😀😀"),
    ] {
        cases.refused(name, json!({ "text": text }), PasswordTooShort);
    }
    // JSON readers do not agree about these, so they are given in another way.
    for (name, units) in [
        (
            "codes.md 1, step 1: unpaired surrogate",
            "0061006200630064d800",
        ),
        (
            "step 1 before 3: unpaired surrogate in a short text",
            "dc00",
        ),
    ] {
        cases.refused(name, json!({ "utf16": units }), InvalidValue);
    }
    cases
}

fn checksum(version: u8, kind: u8, key: &[u8; 16]) -> (Vec<u8>, [u8; 2]) {
    let hashed = [&b"y3p/kit"[..], &[version, kind], key].concat();
    let hash = Sha256::digest(&hashed);
    (hashed, [hash[0], hash[1]])
}

fn kit_code(version: u8, kind: u8, key: &[u8; 16]) -> String {
    let (_, checksum) = checksum(version, kind, key);
    let mut bits = format!("{version:04b}{kind:02b}");
    for byte in key.iter().chain(&checksum) {
        bits += &format!("{byte:08b}");
    }
    let mut code = String::new();
    for at in (0..150).step_by(5) {
        if at > 0 && at % 25 == 0 {
            code.push('-');
        }
        let value = usize::from_str_radix(&bits[at..at + 5], 2).unwrap();
        code.push(SYMBOLS[value].into());
    }
    code
}

pub fn symbols(random: &[u8]) -> String {
    let symbol = |byte: &u8| char::from(SYMBOLS[usize::from(byte % 32)]);
    random.iter().map(symbol).collect()
}

pub fn kit() -> Cases {
    let mut cases = Cases::default();
    for (name, kind, key) in [
        ("codes.md 3: normal", 1, up(0)),
        ("codes.md 3: strict", 2, up(0x40)),
        ("the recovery code of format.md 12", 1, recovery_code()),
        ("key of zeros", 1, [0; 16]),
        ("key of ones", 2, [0xff; 16]),
    ] {
        let code = kit_code(1, kind, &key);
        let (hashed, checksum) = checksum(1, kind, &key);
        if kind == 1 && key == up(0) {
            stated_hex(CODES, "hashed", &hashed);
            stated_hex(CODES, "checksum", &checksum);
            stated(CODES, "kit code", &code);
        }
        if key == up(0x40) {
            stated(CODES, "key `404142434445464748494a4b4c4d4e4f`: `", &code);
        }
        cases.gives(
            name,
            json!({ "type": kind, "key": hex(&key) }),
            json!({ "hashed": hex(&hashed), "checksum": hex(&checksum), "code": code }),
        );
    }

    for (name, kind, key) in [
        ("writing, type 0", 0, up::<16>(0).to_vec()),
        ("writing, type 3", 3, up::<16>(0).to_vec()),
        ("writing, key of 15 bytes", 1, up::<15>(0).to_vec()),
        ("writing, key of 17 bytes", 2, up::<17>(0).to_vec()),
    ] {
        let input = json!({ "type": kind, "key": hex(&key) });
        cases.refused(name, input, InvalidValue);
    }

    let good = kit_code(1, 1, &up(0));
    for (name, typed) in [
        (
            "codes.md 3: also read",
            "2goo8 2oc2o alg7l o4gm2 rclm7 ozrrw",
        ),
        ("without dashes", &good.replace('-', "")),
        ("I and i for 1", "2G008-20C20-AIG7I-04GM2-RCiM7-0ZRRW"),
        (
            "every space, and dashes anywhere",
            "\t--2G008 - 20C20\r\nA1G71-04GM2\n RC1M7-0ZRRW- \n",
        ),
    ] {
        let expect = json!({ "type": 1, "key": hex(&up::<16>(0)) });
        cases.gives(name, json!({ "code": typed }), expect);
    }

    let last = |end: &str| format!("{}{end}", &good[..34]);
    for (name, typed) in [
        ("step 1: empty", String::new()),
        ("step 1: 29 symbols", last("")),
        ("step 1: 31 symbols", format!("{good}0")),
        ("step 1: U is no symbol", last("U")),
        (
            "step 1: vertical tab is not removed",
            format!("{good}\u{b}"),
        ),
        (
            "step 1: no-break space is not removed",
            format!("{good}\u{a0}"),
        ),
        (
            "step 1: another dash is not removed",
            good.replace('-', "\u{2010}"),
        ),
        ("step 1: full width digit", last("０")),
        (
            "step 1: small dotless i",
            good.replace("A1G71", "A\u{131}G71"),
        ),
        ("step 2: one wrong symbol", good.replace("A1G71", "A1G72")),
        (
            "step 2: two symbols swapped",
            good.replace("20C20", "2C020"),
        ),
        (
            "step 2 before 3: wrong checksum of version 2",
            kit_code(2, 1, &up(0)).replace("A1G71", "A1G72"),
        ),
    ] {
        cases.refused(name, json!({ "code": typed }), TypingMistake);
    }
    for (name, version, kind, error) in [
        ("step 3: version 0", 0, 1, NeedsNewerVersion),
        ("step 3: version 2", 2, 1, NeedsNewerVersion),
        (
            "step 3 before 4: version 15 with type 0",
            15,
            0,
            NeedsNewerVersion,
        ),
        ("step 4: type 0", 1, 0, InvalidValue),
        ("step 4: type 3", 1, 3, InvalidValue),
    ] {
        let code = kit_code(version, kind, &up(0));
        cases.refused(name, json!({ "code": code }), error);
    }

    // Any byte gives a symbol: only its 5 lowest bits count.
    for (name, random) in [
        ("codes.md 3: kit id", up(0x3a)),
        ("kit id", [0xff, 0x20, 0x87, 9]),
    ] {
        let input = json!({ "random": hex(&random) });
        cases.gives(name, input, json!({ "kit_id": symbols(&random) }));
    }
    cases
}

struct Code {
    mac: Vec<u8>,
    offset: u8,
    number: u32,
}

fn one_time<D: EagerHash>(secret: &[u8], counter: u64) -> Code {
    let mac = Hmac::<D>::new_from_slice(secret).unwrap();
    let mac = mac.chain_update(counter.to_be_bytes()).finalize();
    let mac = mac.into_bytes().to_vec();
    let offset = mac[mac.len() - 1] % 16;
    let four = &mac[offset.into()..][..4];
    let number = u32::from_be_bytes(four.try_into().unwrap()) % (1 << 31);
    Code {
        mac,
        offset,
        number,
    }
}

pub fn totp() -> Cases {
    let mut cases = Cases::default();
    let digits = b"1234567890".repeat(7);
    let (sha1, sha256, sha512) = (&digits[..20], &digits[..32], &digits[..64]);
    let input = |secret: &[u8], algorithm: u8, digits: u8, period: u16, time_ms: u64| {
        json!({
            "secret": hex(secret),
            "algorithm": algorithm,
            "digits": digits,
            "period": period,
            "time_ms": time_ms.to_string(),
        })
    };
    // The codes come from the spec and RFC 6238, or are empty if they are only here.
    for (name, secret, algorithm, length, period, time_ms, stated_code) in [
        ("codes.md 6: 6 digits", sha1, 1, 6, 30, 59_000, "287082"),
        ("codes.md 6: 8 digits", sha1, 1, 8, 30, 59_000, "94287082"),
        ("codes.md 6: 1 second left", sha1, 1, 6, 30, 29_999, ""),
        ("codes.md 6: 30 seconds left", sha1, 1, 6, 30, 30_000, ""),
        ("RFC 6238: SHA-256", sha256, 2, 8, 30, 59_000, "46119246"),
        ("RFC 6238: SHA-512", sha512, 3, 8, 30, 59_000, "90693936"),
        (
            "RFC 6238: zero in front",
            sha1,
            1,
            8,
            30,
            1_111_111_109_000,
            "07081804",
        ),
        (
            "RFC 6238: counter over 2^29",
            sha1,
            1,
            8,
            30,
            20_000_000_000_000,
            "65353130",
        ),
        ("7 digits", sha1, 1, 7, 30, 59_000, "4287082"),
        ("time 0", sha1, 1, 6, 30, 0, ""),
        ("shortest secret and period", &[7], 1, 6, 1, 1_999, ""),
        (
            "longest secret and period",
            &[7; 128],
            2,
            6,
            300,
            1_798_761_600_000,
            "",
        ),
        ("last date", sha1, 1, 6, 30, u64::MAX, ""),
    ] {
        let seconds = time_ms / 1000;
        let counter = seconds / u64::from(period);
        let code = match algorithm {
            1 => one_time::<Sha1>(secret, counter),
            2 => one_time::<Sha256>(secret, counter),
            _ => one_time::<Sha512>(secret, counter),
        };
        let shown = format!("{:08}", code.number % 100_000_000);
        let shown = &shown[8 - usize::from(length)..];
        assert!(stated_code.is_empty() || shown == stated_code, "{name}");
        if name == "codes.md 6: 6 digits" {
            stated_hex(CODES, "mac", &code.mac);
            stated(CODES, "offset", &code.offset.to_string());
            stated(CODES, "number", &code.number.to_string());
        }
        let expect = json!({
            "counter": counter.to_string(),
            "mac": hex(&code.mac),
            "offset": code.offset,
            "number": code.number,
            "code": shown,
            "seconds_left": u64::from(period) - seconds % u64::from(period),
        });
        cases.gives(
            name,
            input(secret, algorithm, length, period, time_ms),
            expect,
        );
    }
    for (name, secret, algorithm, length, period) in [
        ("empty secret", &[][..], 1, 6, 30),
        ("secret of 129 bytes", &[7; 129], 1, 6, 30),
        ("algorithm 0", sha1, 0, 6, 30),
        ("algorithm 4", sha1, 4, 6, 30),
        ("5 digits", sha1, 1, 5, 30),
        ("9 digits", sha1, 1, 9, 30),
        ("period 0", sha1, 1, 6, 0),
        ("period 301", sha1, 1, 6, 301),
    ] {
        cases.refused(
            name,
            input(secret, algorithm, length, period, 59_000),
            InvalidValue,
        );
    }
    let mut after = input(sha1, 1, 6, 30, 0);
    after["time_ms"] = "18446744073709551616".into();
    cases.refused("time 2^64", after, InvalidValue);
    code_of_entry(&mut cases, sha1);
    cases
}

/// "The code of an entry" in section 6 of codes.md.
fn code_of_entry(cases: &mut Cases, secret: &[u8]) {
    let settings = |digits: &str| json!([format!("h:{}", hex(secret)), "1", digits, "30"]);
    let (six, eight) = (settings("6"), settings("8"));
    let one = history("", [("A:5", six.clone(), "")]);
    let changed = [("A:5", six.clone(), ""), ("B:6", eight.clone(), "A:5")];
    let conflict = [("A:6", eight.clone(), ""), ("B:6", six.clone(), "")];
    let of = |kind: u64, field: Option<Json>| {
        let fields = field.map(|field| ("6".to_owned(), field));
        entry(kind, "A:9 B:9", Json::Object(fields.into_iter().collect()))
    };
    let trash = |entry: Json| trashed(entry, 1000, "A:9 B:9");
    let restored = trashed(of(1, Some(one.clone())), 1000, "A:9");
    let (id, other) = (bytes(1, 16), bytes(2, 16));
    let input = |entry: Json| {
        json!({
            "shared": shared([(&id, entry)], []),
            "id": hex(&[1; 16]),
            "time_ms": "59000",
        })
    };
    let password = || of(2, Some(one.clone()));
    for (name, entry, code) in [
        ("the only version", of(1, Some(one.clone())), "287082"),
        (
            "the current version, with its own settings",
            of(1, Some(history("", changed))),
            "94287082",
        ),
        (
            "changed on two devices",
            of(1, Some(history("", conflict))),
            "287082",
        ),
        ("restored from the trash", restored, "287082"),
        ("beside a password", password(), "287082"),
    ] {
        let expect = json!({ "code": code, "seconds_left": 1 });
        cases.gives(format!("code of an entry: {name}"), input(entry), expect);
    }
    let mut missing = input(of(1, Some(one.clone())));
    missing["shared"] = shared([(&other, of(1, Some(one.clone())))], []);
    let mut erased = missing.clone();
    erased["shared"] = shared([], [(&id, "A:9")]);
    for (name, input, error) in [
        ("step 1: no such entry", missing, NotFound),
        ("step 1: erased", erased, NotFound),
        (
            "step 1: in the trash",
            input(trash(of(1, Some(one.clone())))),
            NotFound,
        ),
        (
            "step 1 before 2: password in the trash",
            input(trash(password())),
            NotFound,
        ),
        (
            "step 2: token that has a one-time code field",
            input(of(3, Some(one.clone()))),
            NotAllowedForType,
        ),
        (
            "step 2 before 3: unknown type without the field",
            input(of(9, None)),
            NotAllowedForType,
        ),
        ("step 3: no field", input(of(1, None)), NotFound),
        ("step 3: a password alone", input(of(2, None)), NotFound),
        (
            "step 3: no version",
            input(of(1, Some(history("A:9", [])))),
            NotFound,
        ),
    ] {
        cases.refused(format!("code of an entry, {name}"), input, error);
    }
}
