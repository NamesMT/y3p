//! Unlocking with a passkey: section 7 of codes.md and section 2 of lock.md. The keys, encrypted with a secret that
//! only a fingerprint reader, phone or security key of the user gives.

use zeroize::Zeroizing;

use super::{Approval, Vault};
use crate::crypto::{Derived, LABEL_PREFIX, LockKey, VaultKey, derive, open, seal};
use crate::{Env, Error, Lock, VaultId};

/// A nonce, the vault key and the tag.
const LENGTH: usize = 72;

/// What the client stores beside the vault. Neither part opens anything without the passkey.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedForPasskey {
    /// For [`open_with_passkey`].
    pub key: Vec<u8>,
    /// For [`open_lock_with_passkey`].
    pub lock: Vec<u8>,
}

impl Vault {
    /// Encrypts the vault key with the secret of a passkey, to store beside the vault. Whoever has
    /// both opens the vault, so it needs an [`Approval`].
    ///
    /// `lock_secret` is what the passkey gives for a second input. The lock key is encrypted with
    /// that one, so unlocking the vault never gives it. `InvalidValue` if the two are equal.
    ///
    /// Takes 24 random bytes for each key, the nonce.
    pub fn seal_for_passkey(
        &self,
        env: &mut dyn Env,
        approval: Approval,
        secret: &[u8; 32],
        lock_secret: &[u8; 32],
    ) -> Result<SealedForPasskey, Error> {
        let lock = approval.check(self)?;
        if secret == lock_secret {
            return Err(Error::InvalidValue);
        }
        Ok(SealedForPasskey {
            key: seal_key(env, KEY, self.id, secret, self.key.as_bytes())?,
            lock: seal_key(env, LOCK, self.id, lock_secret, lock.as_bytes())?,
        })
    }

    /// The lock key that [`Vault::seal_for_passkey`] sealed, for one action of the user on locked
    /// entries. The errors are those of [`open_with_passkey`].
    pub fn open_lock_with_passkey(
        &self,
        lock_secret: &[u8; 32],
        sealed: &[u8],
    ) -> Result<Lock, Error> {
        let vault = self.hash();
        let key = open_lock_key(self.id, lock_secret, sealed)?;
        Ok(Lock { vault, key })
    }
}

/// The reverse of [`Vault::seal_for_passkey`]. `Damaged` if the length is wrong, and
/// `WrongCredential` for another passkey or vault, or after any change.
pub fn open_with_passkey(
    vault: VaultId,
    secret: &[u8; 32],
    sealed: &[u8],
) -> Result<VaultKey, Error> {
    VaultKey::from_bytes(&open_key(KEY, vault, secret, sealed)?)
}

/// The same for the lock key: see [`Vault::open_lock_with_passkey`].
pub(crate) fn open_lock_key(
    vault: VaultId,
    lock_secret: &[u8; 32],
    sealed: &[u8],
) -> Result<LockKey, Error> {
    LockKey::from_bytes(&open_key(LOCK, vault, lock_secret, sealed)?)
}

const KEY: &[u8] = b"passkey";
const LOCK: &[u8] = b"passkey/lock";

fn seal_key(
    env: &mut dyn Env,
    label: &[u8],
    vault: VaultId,
    secret: &[u8; 32],
    plain: &[u8; 32],
) -> Result<Vec<u8>, Error> {
    let mut nonce = [0; 24];
    env.fill_random(&mut nonce)?;
    let (info, key) = passkey_key(label, vault, secret);
    let sealed = seal(&key, &nonce, &info, plain)?;
    Ok([&nonce[..], &sealed].concat())
}

fn open_key(
    label: &[u8],
    vault: VaultId,
    secret: &[u8; 32],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let sealed: &[u8; LENGTH] = sealed.try_into().map_err(|_| Error::Damaged)?;
    let (nonce, sealed) = sealed.split_first_chunk().ok_or(Error::Damaged)?;
    let (info, key) = passkey_key(label, vault, secret);
    open(&key, nonce, &info, sealed).map_err(|error| match error {
        Error::Damaged => Error::WrongCredential,
        other => other,
    })
}

fn passkey_key(label: &[u8], vault: VaultId, secret: &[u8; 32]) -> (Vec<u8>, Derived) {
    let info = [LABEL_PREFIX, label, &vault.0].concat();
    let key = derive(&[secret], &[], &[&info]);
    (info, key)
}

#[cfg(test)]
mod tests {
    use super::{open_lock_key, open_with_passkey};
    use crate::crypto::VaultKey;
    use crate::test_tools::example_lock;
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
    const SEALED_LOCK: &str = "
        191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f30f7f5a58bff839f04
        7d3f2f8e55901f15f4710daab9368c20ba862d01478eedf2147b182104b5d1b3
        e90d335975af83ed";

    fn secret() -> [u8; 32] {
        up(0x60, 32).try_into().unwrap()
    }

    fn lock_secret() -> [u8; 32] {
        up(0x80, 32).try_into().unwrap()
    }

    #[test]
    fn passkey_example() {
        let vault = example();
        let env = &mut Bytes(up(1, 48));
        let approval = Approval::for_tests(&vault);
        let sealed = vault
            .seal_for_passkey(env, approval, &secret(), &lock_secret())
            .unwrap();
        assert!(env.0.is_empty());
        assert_eq!(sealed.key, hex(SEALED));
        assert_eq!(sealed.lock, hex(SEALED_LOCK));
        let opened = open_with_passkey(place().0, &secret(), &sealed.key).unwrap();
        assert_eq!(opened.as_bytes(), key().as_bytes());
        let lock = vault
            .open_lock_with_passkey(&lock_secret(), &sealed.lock)
            .unwrap();
        assert_eq!(lock.vault, vault.hash());
        assert_eq!(lock.key.as_bytes(), example_lock().as_bytes());

        for available in [23, 47] {
            let env = &mut Bytes(vec![0; available]);
            let approval = Approval::for_tests(&vault);
            let failed = vault.seal_for_passkey(env, approval, &secret(), &lock_secret());
            assert_eq!(failed, Err(Error::RandomFailed));
        }
    }

    /// Whoever unlocks the vault with the passkey must not get the lock key as well.
    #[test]
    fn unlocking_never_gives_the_lock_key() {
        let vault = place().0;
        let wrong = Some(Error::WrongCredential);
        let lock =
            |secret: &[u8; 32], sealed: &str| open_lock_key(vault, secret, &hex(sealed)).err();
        assert_eq!(lock(&secret(), SEALED_LOCK), wrong);
        assert_eq!(lock(&secret(), SEALED), wrong);
        let key = open_with_passkey(vault, &lock_secret(), &hex(SEALED_LOCK));
        assert_eq!(key.err(), wrong);

        // A client that asked the passkey for the same twice.
        let example = example();
        let approval = Approval::for_tests(&example);
        let refused = example.seal_for_passkey(&mut Bytes(vec![]), approval, &secret(), &secret());
        assert_eq!(refused, Err(Error::InvalidValue));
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
        let mut other_id = example();
        other_id.id = VaultId([7; 16]);
        // Anybody can make a vault with the same id, but not with the same key.
        let mut other_key = example();
        other_key.key = VaultKey::from_bytes(&[7; 32]).unwrap();
        for other in [other_id, other_key] {
            let approval = Approval::for_tests(&other);
            let env = &mut Bytes(up(1, 24));
            let refused = vault.seal_for_passkey(env, approval, &secret(), &lock_secret());
            assert_eq!(refused, Err(Error::WrongPlace));
        }
    }
}
