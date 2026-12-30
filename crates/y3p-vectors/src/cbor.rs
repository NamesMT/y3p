//! Section 7 of format.md.

use serde_json::{Value as Json, json};
use y3p_core::Error::{self, Damaged, InvalidValue, TooLarge};
use y3p_core::cbor::{Value, decode, encode};

use crate::cases::Cases;
use crate::notation::unhex;
use crate::output;

/// The most items in one input.
const MOST: usize = 4_000_000;

/// An array that declares this many items, with zeros and then `end` in it.
fn zeros(declared: usize, zeros: usize, end: &str) -> Json {
    json!([format!("9a{declared:08x}"), { "repeat": "00", "times": zeros }, end])
}

pub fn cbor() -> Cases {
    let mut cases = Cases::default();
    let deepest = "81".repeat(15) + "80";
    for (name, bytes) in [
        ("0", "00"),
        ("23, the last in 1 byte", "17"),
        ("24, the first in 2 bytes", "1818"),
        ("255", "18ff"),
        ("256", "190100"),
        ("65,535", "19ffff"),
        ("65,536", "1a00010000"),
        ("2^32-1", "1affffffff"),
        ("2^32", "1b0000000100000000"),
        (
            "2^53+1, which no JavaScript number can hold",
            "1b0020000000000001",
        ),
        ("2^64-1", "1bffffffffffffffff"),
        ("no bytes", "40"),
        ("2 bytes", "4200ff"),
        ("24 bytes", &("5818".to_owned() + &"07".repeat(24))),
        ("empty text", "60"),
        ("text that is not ASCII", "62c3a9"),
        ("text that is not normalised", "6365cc81"),
        ("U+0000 in text", "6100"),
        ("U+10FFFF", "64f48fbfbf"),
        ("a byte order mark is text like any other", "64efbbbf61"),
        ("empty array", "80"),
        ("array in an array", "820180"),
        ("empty map", "a0"),
        ("map with keys of 1, 2 and 3 bytes", "a31700181800190100f5"),
        ("map with the greatest key", "a11bffffffffffffffff00"),
        ("false", "f4"),
        ("true", "f5"),
        ("null", "f6"),
        ("arrays 16 deep", &deepest),
        ("a number inside 16 arrays", &("81".repeat(16) + "00")),
        ("null inside 16 maps", &("a100".repeat(16) + "f6")),
    ] {
        let value = decode(&unhex(bytes)).unwrap();
        cases.gives(
            name,
            json!({ "cbor": bytes }),
            json!({ "value": output::json(&value) }),
        );
    }
    let most = zeros(MOST - 1, MOST - 1, "");
    cases.gives("4,000,000 items", json!({ "cbor": most }), json!({}));

    for (name, bytes) in [
        ("step 1: empty input", ""),
        ("step 1: array without its last item", "8200"),
        ("step 1: map without its last value", "a201000200f5"),
        (
            "step 1: map without its last value, and an even count",
            "a2010002",
        ),
        ("step 3: indefinite bytes", "5fff"),
        ("step 3: indefinite text", "7fff"),
        ("step 3: indefinite array", "9fff"),
        ("step 3: indefinite map", "bfff"),
        ("step 3: break", "ff"),
        ("step 3: reserved length", "1c"),
        ("step 3: negative number", "20"),
        ("step 3: tag", "c000"),
        ("step 3: undefined", "f7"),
        ("step 3: simple value 0", "e0"),
        ("step 3: false in 2 bytes", "f814"),
        ("step 3: 16-bit float", "f90000"),
        ("step 3: 32-bit float", "fa00000000"),
        ("step 3: 64-bit float", "fb0000000000000000"),
        ("step 3: text as a map key", "a1600000"),
        ("step 3: bytes as a map key", "a1400000"),
        ("step 3: null as a map key", "a1f600"),
        ("step 3: number cut short", "18"),
        ("step 3: long number cut short", "1b01000000000000"),
        ("step 3: 23 in 2 bytes", "1817"),
        ("step 3: 255 in 3 bytes", "1900ff"),
        ("step 3: 65,535 in 5 bytes", "1a0000ffff"),
        ("step 3: 2^32-1 in 9 bytes", "1b00000000ffffffff"),
        ("step 3: long form of the length of bytes", "580100"),
        ("step 3: long form of the length of text", "780161"),
        ("step 3: long form of a count of items", "980100"),
        ("step 3: long form of a count of pairs", "b8010000"),
        ("step 3: long form of a map key", "a1180100"),
        ("step 4: bytes cut short", "4200"),
        ("step 4: text cut short", "6261"),
        ("step 4: 2^64-1 bytes", "5bffffffffffffffff"),
        (
            "step 4: 2^32+1 bytes, which is 1 in 32 bits",
            "5b000000010000000100",
        ),
        ("step 4: not UTF-8", "61ff"),
        ("step 4: UTF-8 cut short", "61c3"),
        ("step 4: overlong UTF-8", "62c080"),
        ("step 4: surrogate", "63eda080"),
        ("step 4: above U+10FFFF", "64f4908080"),
        ("step 5: arrays 17 deep", &("81".repeat(16) + "80")),
        ("step 5: maps 17 deep", &("a100".repeat(16) + "a0")),
        ("step 6: more items than bytes", "830000"),
        (
            "step 6: 2^32+1 items, which is 1 in 32 bits",
            "9b000000010000000100",
        ),
        (
            "step 6: 2^63+1 pairs, twice that is 2 in 64 bits",
            "bb80000000000000010000",
        ),
        (
            "step 6: 2^31+1 pairs, twice that is 2 in 32 bits",
            "ba800000010000",
        ),
        ("step 7: map keys not in order", "a202000100"),
        ("step 7: repeated map key", "a201000100"),
        ("step 7: map keys of 2 lengths not in order", "a21818001700"),
        ("trailing item", "0000"),
        ("trailing byte that is no item", "80ff"),
    ] {
        cases.refused(name, json!({ "cbor": bytes }), Damaged);
    }

    // The number of items decides before everything but the end of the input.
    let maps = json!(["9a00145856", { "repeat": "a10000", "times": 1_333_334 }]);
    let order: [(&str, Json, Error); 8] = [
        ("step 2: 4,000,001 items", zeros(MOST, MOST, ""), TooLarge),
        (
            "step 2: 4,000,003 items, of which 1,333,334 are map keys",
            maps,
            TooLarge,
        ),
        (
            "step 1 before 2: no byte left for item 4,000,001",
            zeros(MOST, MOST - 2, "1818"),
            Damaged,
        ),
        (
            "step 2 before 3: item 4,000,001 is not allowed",
            zeros(MOST, MOST - 1, "ff"),
            TooLarge,
        ),
        (
            "step 2 before 6: item 4,000,001 is an impossible array",
            zeros(MOST, MOST - 1, "9affffffff"),
            TooLarge,
        ),
        (
            "step 2 before 7: the repeated key is item 4,000,001",
            zeros(MOST - 3, MOST - 4, "a201000100"),
            TooLarge,
        ),
        (
            "step 6 before 2: one item more than bytes left",
            zeros(MOST + 1, MOST, ""),
            Damaged,
        ),
        (
            "step 6 before 2: item 4,000,000 is a map that declares 2 pairs in 3 bytes",
            zeros(MOST - 1, MOST - 2, "a2010002"),
            Damaged,
        ),
    ];
    for (name, bytes, error) in order {
        cases.refused(name, json!({ "cbor": bytes }), error);
    }

    // JSON readers do not agree about unpaired surrogates, so these are given in another way.
    let smiley = encode(&Value::Text("a\u{1f600}".into())).unwrap();
    let name = "writing, text with a surrogate pair";
    let expect = json!({ "cbor": output::hex(&smiley) });
    cases.gives(name, json!({ "utf16": "0061d83dde00" }), expect);
    for (name, units) in [
        ("only a high surrogate", "d83d"),
        ("a low surrogate before a high one", "0061de00d83d0061"),
    ] {
        let name = format!("format.md 8: writing, {name}");
        cases.refused(name, json!({ "utf16": units }), InvalidValue);
    }

    for (name, a, b, order) in [
        (
            "format.md 7: longer text is greater",
            json!("t:aa"),
            json!("t:b"),
            "greater",
        ),
        (
            "equal values",
            json!(["1", "t:a"]),
            json!(["1", "t:a"]),
            "equal",
        ),
        ("numbers", json!("255"), json!("256"), "less"),
        (
            "longer bytes are greater",
            json!("h:ff"),
            json!("h:0000"),
            "less",
        ),
        (
            "a number is less than bytes",
            json!("18446744073709551615"),
            json!("h:"),
            "less",
        ),
        (
            "bytes are less than text",
            json!("h:ffff"),
            json!("t:"),
            "less",
        ),
        (
            "text is less than an array",
            json!("t:zz"),
            json!([]),
            "less",
        ),
        (
            "an array is less than a map",
            json!(["1"]),
            json!({}),
            "less",
        ),
        (
            "a map is less than false",
            json!({ "1": "1" }),
            json!(false),
            "less",
        ),
        ("false is less than true", json!(false), json!(true), "less"),
        ("true is less than null", json!(true), json!(null), "less"),
        (
            "the longer array is greater",
            json!(["1", "0"]),
            json!(["2"]),
            "greater",
        ),
        (
            "the first item that differs decides",
            json!(["1", "9"]),
            json!(["2", "0"]),
            "less",
        ),
        (
            "map keys decide before the next value",
            json!({ "1": "9" }),
            json!({ "2": "0" }),
            "less",
        ),
    ] {
        cases.gives(
            format!("comparing, {name}"),
            json!({ "a": a, "b": b }),
            json!({ "order": order }),
        );
    }
    cases
}
