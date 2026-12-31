//! The values of the worked example in section 12 of format.md, and a check that the spec has
//! the results.

use y3p_core::crypto::derive;

use crate::output::hex;
use crate::slots::PREFIX;

pub const FORMAT: &str = include_str!("../../../spec/format.md");
pub const CODES: &str = include_str!("../../../spec/codes.md");

pub const PASSWORD: &str = "horse-battery";
/// The first tick.
pub const TICK: u64 = 0x01a2_ce8b_d400_0000;

/// Bytes that count upwards.
pub fn up<const N: usize>(first: u8) -> [u8; N] {
    let mut bytes = (first..=u8::MAX).take(N);
    std::array::from_fn(|_| bytes.next().unwrap())
}

pub fn vault() -> [u8; 16] {
    up(0)
}

pub fn device() -> [u8; 8] {
    up(0xa1)
}

pub fn vault_key() -> [u8; 32] {
    up(0x20)
}

pub fn lock_key() -> [u8; 32] {
    up(0x40)
}

/// The one that belongs to the vault key of the example, in this vault (section 2).
pub fn secret_key(vault: &[u8; 16]) -> [u8; 16] {
    let derived = derive(&[&vault_key()], &[], &[PREFIX, b"secret", vault]);
    *derived.first_chunk().unwrap()
}

pub fn recovery_code() -> [u8; 16] {
    up(0x50)
}

/// The text of the spec must have this value, after the word that names it. Spaces and line
/// breaks do not count.
pub fn stated(spec: &str, name: &str, value: &str) {
    let without_spaces = |text: &str| text.split_whitespace().collect::<String>();
    let stated = without_spaces(name) + &without_spaces(value);
    assert!(
        without_spaces(spec).contains(&stated),
        "the spec does not have {name} {value}"
    );
}

/// The same for bytes in hex.
pub fn stated_hex(spec: &str, name: &str, bytes: &[u8]) {
    stated(spec, name, &hex(bytes));
}
