//! Base32 as people type it and as other apps write it.

use zeroize::Zeroizing;

/// The position of a symbol is its value.
const SYMBOLS: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// Reads it in any case. White space, hyphens and `=` are left out, and left-over bits
/// are ignored, as other apps do. `None` for another character or an impossible length.
pub(crate) fn read(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    // Never more bytes than characters, so it does not grow and leave a copy.
    let mut bytes = Zeroizing::new(Vec::with_capacity(text.len()));
    // The lowest `count` bits of `bits` are not in `bytes` yet.
    let (mut bits, mut count) = (0_u16, 0_u32);
    let left_out = |char: &char| matches!(char, '\t' | '\n' | '\r' | ' ' | '-' | '=');
    for char in text.chars().filter(|char| !left_out(char)) {
        bits = bits << 5 | value(char)?;
        count = count.saturating_add(5);
        if let Some(rest) = count.checked_sub(8) {
            let [_, byte] = bits.checked_shr(rest)?.to_be_bytes();
            bytes.push(byte);
            count = rest;
        }
    }
    // Then the last symbol adds nothing, so one is missing or too many.
    (count < 5).then_some(bytes)
}

fn value(symbol: char) -> Option<u16> {
    let symbol = symbol.to_ascii_uppercase();
    (0..)
        .zip(SYMBOLS)
        .find(|(_, other)| char::from(**other) == symbol)
        .map(|(value, _)| value)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::read;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    /// The core reads the same cases.
    const CASES: &str = include_str!("../tests/files/base32.json");

    #[test]
    fn shared_cases() {
        let cases: Value = serde_json::from_str(CASES).unwrap();
        let list = |name| {
            let list: &Vec<Value> = cases[name].as_array().unwrap();
            assert!(!list.is_empty());
            list.iter()
                .map(|case| (&case["case"], case["text"].as_str().unwrap(), case))
        };
        for (name, text, case) in list("read") {
            let bytes = read(text).unwrap();
            let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(hex, case["bytes"].as_str().unwrap(), "{name}");
        }
        for (name, text, _) in list("mistakes") {
            assert_eq!(read(text), None, "{name}");
        }
        // The size is checked with the other limits of an entry.
        for (name, text, _) in list("wrongSize") {
            let size = read(text).unwrap().len();
            assert!(!(1..=128).contains(&size), "{name}");
        }
    }
}
