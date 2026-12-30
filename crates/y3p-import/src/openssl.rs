//! What CryptoJS makes of a text and a passphrase. Old versions of `openssl enc` did the same:
//! AES-256-CBC, with a key that takes a single round of MD5.

use aes::Aes256;
use base64ct::{Base64, Encoding};
use cbc::Decryptor;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use md5::{Digest, Md5};
use zeroize::Zeroizing;

/// Reads base64 of `Salted__`, a salt of 8 bytes, and the encrypted data.
///
/// The format has no check: about 1 of 256 wrong passphrases gives a result too, so the
/// caller must look at what is in it.
pub(crate) fn decrypt(text: &str, passphrase: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let mut envelope = Zeroizing::new(Base64::decode_vec(text).ok()?);
    let (start, rest) = envelope.split_first_chunk_mut::<8>()?;
    let (salt, data) = rest.split_first_chunk_mut::<8>()?;
    if start != b"Salted__" {
        return None;
    }
    let (key, iv) = key_and_iv(passphrase, salt);
    let cipher = Decryptor::<Aes256>::new((&*key).into(), (&*iv).into());
    let plain = cipher.decrypt_padded::<Pkcs7>(data).ok()?;
    Some(plain.to_vec().into())
}

type Secret<const N: usize> = Zeroizing<[u8; N]>;

/// `EVP_BytesToKey` of OpenSSL.
fn key_and_iv(passphrase: &[u8], salt: &[u8; 8]) -> (Secret<32>, Secret<16>) {
    let first = md5([&[], passphrase, salt]);
    let second = md5([&*first, passphrase, salt]);
    let iv = md5([&*second, passphrase, salt]);
    let mut key = Zeroizing::new([0; 32]);
    let halves = first.iter().chain(&*second);
    key.iter_mut()
        .zip(halves)
        .for_each(|(to, from)| *to = *from);
    (key, iv)
}

fn md5(parts: [&[u8]; 3]) -> Secret<16> {
    let mut hash = Md5::new();
    parts.iter().for_each(|part| hash.update(part));
    Zeroizing::new(hash.finalize().into())
}

#[cfg(test)]
pub(crate) mod tests {
    use aes::Aes256;
    use base64ct::{Base64, Encoding};
    use cbc::Encryptor;
    use cbc::cipher::block_padding::Pkcs7;
    use cbc::cipher::{BlockModeEncrypt, KeyIvInit};

    use super::{decrypt, key_and_iv};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const SALT: &[u8; 8] = b"\x01\x02\x03\x04\x05\x06\x07\x08";

    pub(crate) fn encrypt(plain: &[u8], passphrase: &[u8]) -> String {
        let (key, iv) = key_and_iv(passphrase, SALT);
        let mut data = plain.to_vec();
        data.resize(plain.len() + 16, 0);
        let data = Encryptor::<Aes256>::new((&*key).into(), (&*iv).into())
            .encrypt_padded::<Pkcs7>(&mut data, plain.len())
            .unwrap();
        Base64::encode_string(&[&b"Salted__"[..], SALT, data].concat())
    }

    /// From `openssl enc -aes-256-cbc -md md5 -S 0102030405060708`, version 3, which leaves
    /// out the start and the salt.
    #[test]
    fn what_openssl_wrote() {
        for (plain, passphrase, data) in [
            ("Northwind", "correct horse", "T3meQoFAwLXHLjZenOBXJw=="),
            (
                "exactly 16 bytes",
                "x",
                "mafJbBcP5cZQewvyPC6BTeHNvmPgzNppZLQXqJLJcVU=",
            ),
        ] {
            let mut text = b"Salted__".to_vec();
            text.extend_from_slice(SALT);
            text.extend(Base64::decode_vec(data).unwrap());
            let text = Base64::encode_string(&text);
            assert_eq!(encrypt(plain.as_bytes(), passphrase.as_bytes()), text);
            let read = decrypt(&text, passphrase.as_bytes()).unwrap();
            assert_eq!(*read, plain.as_bytes());
        }
    }

    #[test]
    fn damaged_envelopes() {
        let good = encrypt(b"Northwind", b"x");
        assert!(decrypt(&good, b"x").is_some());
        let bytes = Base64::decode_vec(&good).unwrap();
        for length in 0..bytes.len() {
            let text = Base64::encode_string(&bytes[..length]);
            assert_eq!(decrypt(&text, b"x"), None, "{length}");
        }
        let mut other_start = bytes.clone();
        other_start[0] ^= 1;
        for text in [
            &Base64::encode_string(&other_start),
            good.get(1..).unwrap(),
            &format!("{good}\n"),
            "",
            "é",
        ] {
            assert_eq!(decrypt(text, b"x"), None, "{text}");
        }
    }
}
