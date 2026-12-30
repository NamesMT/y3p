//! Alone in its binary: WebAssembly memory never shrinks, so memory that an earlier test used
//! and gave back would hide what this one uses.

#![allow(clippy::arithmetic_side_effects)]

use y3p_import::{Reason, read_file};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const TWO_PASSWORDS: &str = include_str!("files/authenticator-two-passwords.json");

/// How far the memory of this WebAssembly instance reaches. Only there: a native test still
/// checks the results.
fn memory_bytes() -> usize {
    #[cfg(target_arch = "wasm32")]
    return core::arch::wasm32::memory_size::<0>() * 64 * 1024;
    #[cfg(not(target_arch = "wasm32"))]
    0
}

#[test]
fn a_file_does_not_decide_how_much_memory_a_password_takes() {
    // 4 GiB, 1,000 passes and 16 lanes, in both keys.
    let hostile = TWO_PASSWORDS.replace("m=19456,p=1,t=2", "m=4194304,p=16,t=1000");
    assert_eq!(hostile.matches("m=4194304").count(), 2);

    let before = memory_bytes();
    let found = read_file(hostile.as_bytes(), Some("synthetic-password-a")).unwrap();
    let used = memory_bytes() - before;

    assert_eq!(found.entries.len(), 2);
    let reasons: Vec<_> = found.refused.iter().map(|entry| entry.reason).collect();
    assert_eq!(reasons, [Reason::Unreadable]);
    // Room for one run of Argon2id, although there were two.
    if cfg!(target_arch = "wasm32") {
        let mib = 1024 * 1024;
        assert!((19 * mib..24 * mib).contains(&used), "used {used} bytes");
    }
}
