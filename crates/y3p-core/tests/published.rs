//! Test vectors that others published, and values from another implementation.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::string_slice,
    clippy::unwrap_used
)]

use std::collections::BTreeMap;

use argon2::{Argon2, AssociatedData, Block, ParamsBuilder, Version};
use hkdf::Hkdf;
use sha2::Sha256;
use y3p_core::crypto::{HashSetting, argon2id, derive, open, seal};
use y3p_core::{Algorithm, Error, OtpSettings, totp};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// Lines of `name = hex`. Lines that start with `#` or `[` are for people.
fn read(text: &str) -> BTreeMap<&str, Vec<u8>> {
    text.lines()
        .filter(|line| !line.starts_with(['#', '[']))
        .filter_map(|line| line.split_once('='))
        .map(|(name, digits)| {
            let digits = digits.trim();
            let bytes = (0..digits.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap())
                .collect();
            (name.trim(), bytes)
        })
        .collect()
}

/// Uses settings that y3p never allows, so it calls the crate itself.
#[test]
fn argon2id_rfc_9106() {
    let case = read(include_str!("published/argon2id.txt"));
    let params = ParamsBuilder::new()
        .m_cost(32)
        .t_cost(3)
        .p_cost(4)
        .data(AssociatedData::new(&case["data"]).unwrap())
        .output_len(32)
        .build()
        .unwrap();
    let mut blocks = vec![Block::new(); params.block_count()];
    let mut tag = [0; 32];
    Argon2::new_with_secret(
        &case["secret"],
        argon2::Algorithm::Argon2id,
        Version::V0x13,
        params,
    )
    .unwrap()
    .hash_password_into_with_memory(&case["password"], &case["salt"], &mut tag, &mut blocks[..])
    .unwrap();
    assert_eq!(tag[..], case["tag"]);
}

/// Values made with libsodium-wrappers-sumo 0.9.0:
///
/// ```js
/// const salt = Uint8Array.from({ length: 16 }, (_, i) => i)
/// sodium.crypto_pwhash(32, 'correct horse battery staple', salt,
///   passes, memory_in_bytes, sodium.crypto_pwhash_ALG_ARGON2ID13, 'hex')
/// ```
///
/// `crypto.argon2Sync` of Node 26.15.0 gives the same.
#[test]
fn argon2id_libsodium() {
    let salt = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    for (setting, expected) in [
        (
            HashSetting::Standard, // 3 passes, 67108864 bytes
            "hash = 0d1a3c6523c8f06e4e0af9c515aa5b5448cfebd6838f2d52c3d8b6ef8ddc3c2e",
        ),
        (
            HashSetting::LowMemory, // 6 passes, 33554432 bytes
            "hash = 92c3e5c7d221ec767849522a67249cd5682a94ac770a566582c6e60040b3a5c7",
        ),
    ] {
        let hash = argon2id(b"correct horse battery staple", &salt, setting).unwrap();
        assert_eq!(hash[..], read(expected)["hash"], "{setting:?}");
    }
}

#[test]
fn hkdf_rfc_5869() {
    let cases = include_str!("published/hkdf-sha256.txt");
    let cases: Vec<_> = cases.split("\n\n").skip(1).map(read).collect();
    assert_eq!(cases.len(), 3);
    for case in cases {
        let (prk, hkdf) = Hkdf::<Sha256>::extract(Some(&case["salt"]), &case["ikm"]);
        assert_eq!(prk[..], case["prk"]);
        let mut okm = vec![0; case["okm"].len()];
        hkdf.expand(&case["info"], &mut okm).unwrap();
        assert_eq!(okm, case["okm"]);

        // Ours gives 32 bytes, which are the same whatever the length.
        // Its inputs come in parts.
        let (a, b) = case["ikm"].split_at(5);
        let info: Vec<_> = case["info"].chunks(3).collect();
        let key = derive(&[a, b], &case["salt"], &info);
        assert_eq!(key[..], case["okm"][..32]);
    }
}

#[test]
fn xchacha20_poly1305_draft_03() {
    let case = read(include_str!("published/xchacha20-poly1305.txt"));
    let key = case["key"][..].try_into().unwrap();
    let nonce = case["iv"][..].try_into().unwrap();
    let sealed = seal(key, nonce, &case["aad"], &case["plaintext"]).unwrap();
    assert_eq!(sealed, [&case["ciphertext"][..], &case["tag"]].concat());

    let plain = open(key, nonce, &case["aad"], &sealed).unwrap();
    assert_eq!(**plain, case["plaintext"]);
    assert_eq!(open(key, nonce, b"", &sealed), Err(Error::Damaged));
}

/// The secrets are those of the reference code in appendix A of the RFC.
#[test]
fn totp_rfc_6238() {
    let table = include_str!("published/totp.txt");
    let rows: Vec<Vec<&str>> = table
        .lines()
        .filter(|line| line.starts_with('|'))
        .map(|line| line.split('|').map(str::trim).collect())
        .collect();
    assert_eq!(rows.len(), 18);
    for row in rows {
        let [_, seconds, _, _, code, mode, _] = row[..] else {
            panic!("{row:?}");
        };
        let (algorithm, length) = match mode {
            "SHA1" => (Algorithm::Sha1, 20),
            "SHA256" => (Algorithm::Sha256, 32),
            "SHA512" => (Algorithm::Sha512, 64),
            _ => panic!("{mode}"),
        };
        let mut settings = OtpSettings {
            secret: b"1234567890".repeat(7)[..length].to_vec().into(),
            algorithm,
            digits: 8,
            period: 30,
        };
        let unix_ms = seconds.parse::<u64>().unwrap() * 1000;
        assert_eq!(*totp(&settings, unix_ms).unwrap().0, code, "{row:?}");
        settings.digits = 6;
        assert_eq!(*totp(&settings, unix_ms).unwrap().0, code[2..], "{row:?}");
    }
}
