//! Unlocking with a passkey: section 7 of codes.md. The vault key, encrypted with a secret that
//! only a fingerprint reader, phone or security key of the user gives.

use super::{Approval, Vault};
use crate::crypto::{Derived, LABEL_PREFIX, VaultKey, derive, open, seal};
use crate::{Env, Error, VaultId};

/// A nonce, the vault key and the tag.
const LENGTH: usize = 72;

impl Vault {
    /// Encrypts the vault key with the secret of a passkey, to store beside the vault. Whoever has
    /// both opens the vault, so it needs an [`Approval`].
    ///
    /// Takes 24 random bytes, the nonce.
    pub fn seal_for_passkey(
        &self,
        env: &mut dyn Env,
        approval: Approval,
        secret: &[u8; 32],
    ) -> Result<Vec<u8>, Error> {
        approval.check(self.id)?;
        let mut nonce = [0; 24];
        env.fill_random(&mut nonce)?;
        let (info, key) = passkey_key(self.id, secret);
        let sealed = seal(&key, &nonce, &info, self.key.as_bytes())?;
        Ok([&nonce[..], &sealed].concat())
    }
}

/// The reverse of [`Vault::seal_for_passkey`]. `Damaged` if the length is wrong, and
/// `WrongCredential` for another passkey or vault, or after any change.
pub fn open_with_passkey(
    vault: VaultId,
    secret: &[u8; 32],
    sealed: &[u8],
) -> Result<VaultKey, Error> {
    let sealed: &[u8; LENGTH] = sealed.try_into().map_err(|_| Error::Damaged)?;
    let (nonce, sealed) = sealed.split_first_chunk().ok_or(Error::Damaged)?;
    let (info, key) = passkey_key(vault, secret);
    let plain = open(&key, nonce, &info, sealed).map_err(|error| match error {
        Error::Damaged => Error::WrongCredential,
        other => other,
    })?;
    VaultKey::from_bytes(&plain)
}

fn passkey_key(vault: VaultId, secret: &[u8; 32]) -> (Vec<u8>, Derived) {
    let info = [LABEL_PREFIX, b"passkey", &vault.0].concat();
    let key = derive(&[secret], &[], &[&info]);
    (info, key)
}

#[cfg(test)]
mod tests {
    use super::open_with_passkey;
    use crate::testing::{Bytes, hex, up};
    use crate::vault::testing::{example, key, place};
    use crate::{Approval, Error, VaultId};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    // The example in section 7 of the codes.
    const SEALED: &str = "
        0102030405060708090a0b0c0d0e0f1011121314151617185486647463456852
        d8b89c0a6a2dd5ce1f4e0bd6fddaef4934cd63709d7a8bce360068b2df224493
        fe0b398dc0f40381";

    fn secret() -> [u8; 32] {
        up(0x60, 32).try_into().unwrap()
    }

    #[test]
    fn passkey_example() {
        let vault = example();
        let env = &mut Bytes(up(1, 24));
        let approval = Approval::for_tests(&vault);
        let sealed = vault.seal_for_passkey(env, approval, &secret()).unwrap();
        assert!(env.0.is_empty());
        assert_eq!(sealed, hex(SEALED));
        let opened = open_with_passkey(place().0, &secret(), &sealed).unwrap();
        assert_eq!(opened.as_bytes(), key().as_bytes());

        let env = &mut Bytes(vec![0; 23]);
        let failed = vault.seal_for_passkey(env, Approval::for_tests(&vault), &secret());
        assert_eq!(failed, Err(Error::RandomFailed));
    }

    #[test]
    fn sealed_key_belongs_to_one_passkey_and_vault() {
        let (sealed, vault) = (hex(SEALED), place().0);
        let open = |vault, secret: &[u8; 32], sealed: &[u8]| {
            open_with_passkey(vault, secret, sealed).err()
        };
        let wrong = Some(Error::WrongCredential);
        assert_eq!(open(vault, &secret(), &sealed), None);
        assert_eq!(open(vault, &[7; 32], &sealed), wrong);
        assert_eq!(open(VaultId([7; 16]), &secret(), &sealed), wrong);
        for at in 0..sealed.len() {
            let mut changed = sealed.clone();
            changed[at] ^= 1;
            assert_eq!(open(vault, &secret(), &changed), wrong, "byte {at}");
            let cut = open(vault, &secret(), &sealed[..at]);
            assert_eq!(cut, Some(Error::Damaged), "{at} bytes");
        }
        let long = [&sealed[..], &[0]].concat();
        assert_eq!(open(vault, &secret(), &long), Some(Error::Damaged));
    }

    #[test]
    fn approval_of_another_vault_seals_nothing() {
        let vault = example();
        let approval = Approval::of(VaultId([7; 16]));
        let refused = vault.seal_for_passkey(&mut Bytes(up(1, 24)), approval, &secret());
        assert_eq!(refused, Err(Error::WrongPlace));
    }
}
