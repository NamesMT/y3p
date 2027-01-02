//! Passkeys of websites in an open vault (`spec/passkeys.md`): new ones, signing in, and the export.

use std::fmt;

use zeroize::Zeroizing;

use super::{Approval, Vault};
use crate::edit::{SITE_PASSKEY, SITE_PASSKEY_INFO, holds, open_with};
use crate::limits::MAX_USER_HANDLE_BYTES;
use crate::site_passkey::{ES256, fit, private};
use crate::webauthn::{is_private_key, pkcs8, time_counter};
use crate::{
    Assertion, Attestation, Edit, Entry, EntryId, EntryType, Env, Error, History, HistoryField,
    Lock, NewSitePasskey, SitePasskey, SitePasskeyInfo, SiteRequest, cbor::Value,
};

/// How often a new private key is drawn. One in 4 billion is none.
const TRIES: usize = 8;

/// A passkey for the unencrypted export.
#[derive(Clone, PartialEq, Eq)]
pub struct SitePasskeyExport {
    pub info: SitePasskeyInfo,
    /// PKCS#8 in DER.
    pub private_key: Zeroizing<Vec<u8>>,
    /// 32 bytes.
    pub prf_secret: Option<Zeroizing<Vec<u8>>>,
    /// As in [`SitePasskey`].
    pub counts_by_time: bool,
}

/// Shows nothing of it.
impl fmt::Debug for SitePasskeyExport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SitePasskeyExport").finish_non_exhaustive()
    }
}

/// A passkey that can sign, with its opened field 17.
struct Usable {
    info: SitePasskeyInfo,
    secret: Value,
}

impl Vault {
    /// Makes a passkey for a website, always in a new password entry. `edits` are the other values
    /// of that entry: its name, account, icon and website.
    ///
    /// The client saves the vault before the website gets the [`Attestation`].
    ///
    /// The website is told that the user was verified with a `lock`, when they have shown for this
    /// very request who they are, or if
    /// [`Ceremony::open_vault_verifies`](crate::Ceremony::open_vault_verifies). Without both, it cannot
    /// have [`PrfInputs`](crate::PrfInputs): `Locked`. The new entry has no extra lock.
    ///
    /// `InvalidValue` if the RP ID and the origins do not fit, or a length is wrong. Any passkey
    /// that the vault has for the same account stays.
    ///
    /// Takes random bytes in this order: credential id (16), private key (32, and again if that is
    /// none), prf secret (32), entry id (16).
    pub fn create_site_passkey<'a>(
        &mut self,
        env: &mut dyn Env,
        mut edits: Vec<Edit>,
        request: impl Into<SiteRequest<'a>>,
        new: &NewSitePasskey<'_>,
        lock: Option<&Lock>,
    ) -> Result<(EntryId, Attestation), Error> {
        self.check_lock(lock)?;
        self.check_writable()?;
        let request = request.into();
        request.check()?;
        if !(1..=MAX_USER_HANDLE_BYTES).contains(&new.user_handle.len()) {
            return Err(Error::InvalidValue);
        }
        let is_verified = request.is_verified(lock);
        if request.prf.is_some() && !is_verified {
            return Err(Error::Locked);
        }

        let mut credential_id = [0; 16];
        env.fill_random(&mut credential_id)?;
        let private_key = new_private_key(env)?;
        let mut prf_secret = Zeroizing::new(vec![0; 32]);
        env.fill_random(&mut prf_secret)?;
        let id = EntryId::random(env)?;
        let now_ms = env.now_ms();

        let attestation = request.attest(&credential_id, &private_key, &prf_secret, is_verified)?;
        edits.push(Edit::SitePasskey(SitePasskey {
            credential_id: credential_id.to_vec(),
            algorithm: ES256,
            private_key,
            prf_secret: Some(prf_secret),
            counts_by_time: false,
            rp_id: request.rp_id.to_owned(),
            user_handle: new.user_handle.to_vec(),
            user_name: new.user_name.to_owned().into(),
            display_name: new.display_name.to_owned().into(),
            created_ms: now_ms,
        }));
        self.change(now_ms, |shared, next| {
            shared.add_entry(id, EntryType::Password, next, edits)
        })?;
        Ok((id, attestation))
    }

    /// Signs in to a website with the passkey of an entry. Changes nothing, so it also works in a
    /// vault that takes no edits.
    ///
    /// `lock` as in [`Vault::create_site_passkey`]. `Locked` without one if the entry has the extra
    /// lock, or if there are [`PrfInputs`](crate::PrfInputs) and the open vault does not verify.
    ///
    /// `InvalidValue` if the RP ID and the origins do not fit. `NotFound` if the entry has no passkey
    /// for this RP ID, or is in the trash. `NeedsNewerVersion` for another algorithm than ES256.
    /// `InvalidContents` if the passkey cannot be used, for example because somebody has changed
    /// what is readable of it.
    ///
    /// Takes 32 random bytes.
    pub fn sign_in<'a>(
        &self,
        env: &mut dyn Env,
        id: EntryId,
        request: impl Into<SiteRequest<'a>>,
        lock: Option<&Lock>,
    ) -> Result<Assertion, Error> {
        self.check_lock(lock)?;
        let request = request.into();
        request.check()?;
        let entry = self.shared.entries.get(&id);
        let entry = entry.filter(|entry| !entry.in_trash());
        let entry = entry.ok_or(Error::NotFound)?;
        let Usable { info, secret } = usable(id, entry, Some(&request), lock)?;
        let private = private(&secret).ok_or(Error::InvalidContents)?;

        let mut random = Zeroizing::new([0; 32]);
        env.fill_random(&mut random[..])?;
        let counter = if private.counts_by_time {
            time_counter(env.now_ms())
        } else {
            0
        };
        let (key, prf_secret) = (private.key, private.prf_secret);
        let is_verified = request.is_verified(lock);
        let assertion = request.assert(key, prf_secret, &random, counter, is_verified)?;
        Ok(Assertion {
            credential_id: info.credential_id,
            user_handle: info.user_handle,
            ..assertion
        })
    }

    /// The passkeys of these entries with their private keys, for the unencrypted export. Nothing
    /// else gives those. Also from the trash, and from a vault that takes no edits.
    ///
    /// One that cannot be used has its own error, as in [`Vault::sign_in`]: then the export is not
    /// complete.
    pub fn export_site_passkeys(
        &self,
        approval: Approval,
        ids: &[EntryId],
    ) -> Result<Vec<Result<SitePasskeyExport, Error>>, Error> {
        let lock = approval.into_lock();
        self.check_lock(Some(&lock))?;
        let export = |id: &EntryId| {
            let entry = self.shared.entries.get(id).ok_or(Error::NotFound)?;
            let Usable { info, secret } = usable(*id, entry, None, Some(&lock))?;
            let private = private(&secret).ok_or(Error::InvalidContents)?;
            Ok(SitePasskeyExport {
                info,
                private_key: pkcs8(private.key)?,
                prf_secret: private.prf_secret.map(|secret| secret.to_vec().into()),
                counts_by_time: private.counts_by_time,
            })
        };
        Ok(ids.iter().map(export).collect())
    }

    fn check_lock(&self, lock: Option<&Lock>) -> Result<(), Error> {
        if lock.is_some_and(|lock| lock.vault != self.hash()) {
            return Err(Error::WrongPlace);
        }
        Ok(())
    }
}

/// Steps 4 to 11 of signing in (section 5). An export has no request.
fn usable(
    id: EntryId,
    entry: &Entry,
    request: Option<&SiteRequest<'_>>,
    lock: Option<&Lock>,
) -> Result<Usable, Error> {
    if !holds(entry.kind, SITE_PASSKEY) {
        return Err(Error::NotAllowedForType);
    }
    let field = HistoryField::SitePasskey;
    let current = entry.history(field).and_then(History::current);
    let (held, readable) = match (current, entry.single(SITE_PASSKEY_INFO)) {
        (Some((_, version)), Some(readable)) => (&version.value, readable),
        (None, None) => return Err(Error::NotFound),
        _ => return Err(Error::InvalidContents),
    };
    let info = SitePasskeyInfo::from_value(readable).ok_or(Error::InvalidContents)?;
    if request.is_some_and(|request| request.rp_id != info.rp_id) {
        return Err(Error::NotFound);
    }
    if info.algorithm != ES256 {
        return Err(Error::NeedsNewerVersion);
    }
    if request.is_some_and(|request| request.prf.is_some() && !request.is_verified(lock)) {
        return Err(Error::Locked);
    }
    let key = lock.map(|lock| lock.entry(id));
    let secret = open_with(key.as_ref(), field, held)?;
    // Whoever has the vault key can change what is readable, and not what is sealed.
    let has_key = private(&secret).is_some_and(|private| is_private_key(private.key));
    if !fit(&secret, readable) || !has_key {
        return Err(Error::InvalidContents);
    }
    Ok(Usable { info, secret })
}

fn new_private_key(env: &mut dyn Env) -> Result<Zeroizing<Vec<u8>>, Error> {
    let mut key = Zeroizing::new(vec![0; 32]);
    for _ in 0..TRIES {
        env.fill_random(&mut key)?;
        if is_private_key(&key) {
            return Ok(key);
        }
    }
    Err(Error::RandomFailed)
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    use p256::ecdsa::{Signature, VerifyingKey};
    use sha2::{Digest, Sha256};

    use super::super::testing::{
        Machine, NOW, entry, example, file, name, password, place, saved, snapshot,
    };
    use super::super::{Credential, Vault};
    use crate::cbor::Value;
    use crate::crypto::VaultKey;
    use crate::edit::{SITE_PASSKEY, SITE_PASSKEY_INFO};
    use crate::testing::example_slots;
    use crate::{
        AppCeremony, Approval, Assertion, Attestation, BrowserCeremony, Ceremony, ClockReport,
        Edit, EntryId, EntryType, Error, Field, HistoryField, Lock, NewSitePasskey, PrfInputs,
        SitePasskey, SiteRequest, VaultId,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const REQUEST: Ceremony<'_> = Ceremony {
        rp_id: "example.com",
        challenge: b"challenge",
        origin: "https://login.example.com",
        top_origin: None,
        open_vault_verifies: false,
        backed_up: false,
        prf: None,
    };
    const PRF: PrfInputs<'_> = PrfInputs {
        first: b"one",
        second: Some(b"two"),
    };
    const WITH_PRF: Ceremony<'_> = Ceremony {
        prf: Some(PRF),
        ..REQUEST
    };
    const USER: NewSitePasskey<'_> = NewSitePasskey {
        user_handle: b"user 7",
        user_name: "alex",
        display_name: "Alex",
    };

    fn lock(vault: &Vault) -> Lock {
        Approval::for_tests(vault).into_lock()
    }

    /// Its random bytes are others for each new entry.
    fn machine(vault: &Vault) -> Machine {
        let mut env = Machine::at(NOW);
        env.given = vec![u8::try_from(vault.shared.entries.len()).unwrap(); 96];
        env
    }

    fn create(vault: &mut Vault, lock: Option<&Lock>) -> (EntryId, Attestation) {
        let env = &mut machine(vault);
        vault
            .create_site_passkey(env, vec![name("Example")], &REQUEST, &USER, lock)
            .unwrap()
    }

    fn sign(
        vault: &Vault,
        id: EntryId,
        ceremony: &Ceremony<'_>,
        lock: Option<&Lock>,
    ) -> Result<Assertion, Error> {
        vault.sign_in(&mut Machine::at(NOW), id, ceremony, lock)
    }

    fn passkey() -> SitePasskey {
        SitePasskey {
            credential_id: vec![1; 20],
            algorithm: 1,
            private_key: vec![3; 32].into(),
            prf_secret: None,
            counts_by_time: true,
            rp_id: "example.com".to_owned(),
            user_handle: vec![],
            user_name: String::new().into(),
            display_name: String::new().into(),
            created_ms: 5,
        }
    }

    /// An entry with a passkey from another app.
    fn import(vault: &mut Vault, passkey: SitePasskey) -> Result<EntryId, Error> {
        let edits = vec![password("x"), Edit::SitePasskey(passkey)];
        vault.add_entry(&mut machine(vault), EntryType::Password, edits)
    }

    /// As a website does it.
    fn verify(public_key: &[u8], assertion: &Assertion) {
        let key = VerifyingKey::from_sec1_bytes(&public_key[26..]).unwrap();
        let client = Sha256::digest(&assertion.client_data);
        let message = [&assertion.authenticator_data[..], &client].concat();
        let signature = Signature::from_der(&assertion.signature).unwrap();
        key.verify_prehash(&Sha256::digest(message), &signature)
            .unwrap();
    }

    fn field(vault: &mut Vault, id: EntryId, number: u64) -> &mut Value {
        let entry = vault.shared.entries.get_mut(&id).unwrap();
        match entry.fields.get_mut(&number).unwrap() {
            Field::Single(_, value) => value,
            Field::History(history) => {
                &mut history.versions.values_mut().next_back().unwrap().value
            }
            _ => panic!("another kind"),
        }
    }

    fn set(vault: &mut Vault, id: EntryId, number: u64, part: usize, value: Value) {
        let Value::Array(parts) = field(vault, id, number) else {
            panic!("no parts");
        };
        parts[part] = value;
    }

    #[test]
    fn a_new_passkey_signs_in() {
        let mut vault = example();
        let lock = lock(&vault);
        let mut env = Machine::at(NOW + 7);
        let given = [vec![1; 16], vec![2; 32], vec![3; 32], vec![4; 16]].concat();
        env.given = given;
        let edits = vec![name("Example"), Edit::Account(Some("me".to_owned().into()))];
        let made = vault.create_site_passkey(&mut env, edits, &WITH_PRF, &USER, Some(&lock));
        let (id, made) = made.unwrap();
        assert!(env.given.is_empty());
        assert!(vault.needs_saving());
        assert_eq!(id, EntryId([4; 16]));
        assert_eq!(made.credential_id, [1; 16]);
        assert_eq!(made.authenticator_data.len(), 148);
        assert!(made.attestation_object.ends_with(&made.authenticator_data));

        let secret = [
            Value::Uint(1),
            Value::Bytes(vec![1; 16]),
            Value::Text("example.com".to_owned()),
            Value::Bytes(b"user 7".to_vec()),
            Value::Bytes(vec![2; 32]),
            Value::Bytes(vec![3; 32]),
            Value::Uint(0),
        ];
        let readable = [
            Value::Text("alex".to_owned()),
            Value::Text("Alex".to_owned()),
            Value::Uint(NOW + 7),
        ];
        let info = [&secret[..4], &readable].concat();
        assert!(*field(&mut vault, id, SITE_PASSKEY) == Value::Array(secret.to_vec()));
        assert!(*field(&mut vault, id, SITE_PASSKEY_INFO) == Value::Array(info));
        let list = vault.list();
        let summary = list.iter().find(|entry| entry.id == id).unwrap();
        assert_eq!((summary.kind, summary.name.as_str()), (2, "Example"));
        assert!(!summary.locked);

        // It is there after saving.
        let saved = vault.save(&mut env).unwrap();
        let vault = super::super::testing::open(&env, &saved).unwrap();
        let signed = sign(&vault, id, &WITH_PRF, Some(&lock)).unwrap();
        verify(&made.public_key, &signed);
        assert_eq!(signed.credential_id, made.credential_id);
        assert_eq!(signed.user_handle, b"user 7");
        assert_eq!(signed.prf, made.prf);
        let prf = signed.prf.unwrap();
        assert_ne!(Some(prf.first), prf.second);
        assert!(!vault.needs_saving());

        // Two for the same account stay two.
        let mut vault = vault;
        let (second, _) = create(&mut vault, None);
        assert_ne!(second, id);
        verify(&made.public_key, &sign(&vault, id, &REQUEST, None).unwrap());
    }

    /// Only a lock key or the word of the client says that the user was verified: not that the vault
    /// is open, and not that the entry has no extra lock.
    #[test]
    fn user_is_verified_with_a_lock_key_or_if_the_client_says_so() {
        const VERIFIED: u8 = 4;
        let mut vault = example();
        let lock = lock(&vault);
        for (lock, open_vault_verifies) in [
            (None, false),
            (Some(&lock), false),
            (None, true),
            (Some(&lock), true),
        ] {
            let request = Ceremony {
                open_vault_verifies,
                ..REQUEST
            };
            let is_verified = lock.is_some() || open_vault_verifies;
            let flag = if is_verified { VERIFIED } else { 0 };
            let env = &mut machine(&vault);
            let (id, made) = vault
                .create_site_passkey(env, vec![name("Example")], &request, &USER, lock)
                .unwrap();
            assert_eq!(made.authenticator_data[32], 0x49 | flag);
            assert_eq!(made.prf, None);
            let signed = sign(&vault, id, &request, lock).unwrap();
            assert_eq!(signed.authenticator_data[32], 0x09 | flag);
            assert_eq!(signed.prf, None);
            let backed_up = Ceremony {
                backed_up: true,
                ..request
            };
            let signed = sign(&vault, id, &backed_up, lock).unwrap();
            assert_eq!(signed.authenticator_data[32], 0x19 | flag);
            verify(&made.public_key, &signed);
        }
    }

    /// What the client says about the user and the backup reaches the website from Android too, and
    /// nothing more.
    #[test]
    fn requests_from_android_say_only_what_the_client_says() {
        let app = |open_vault_verifies, backed_up, prf| {
            SiteRequest::linked_app(AppCeremony {
                rp_id: "example.com",
                challenge: b"challenge",
                certificate: &[7; 32],
                open_vault_verifies,
                backed_up,
                prf,
            })
        };
        let browser = |open_vault_verifies, backed_up, prf| {
            SiteRequest::known_browser(BrowserCeremony {
                rp_id: "example.com",
                origin: "https://example.com",
                client_data_hash: &[7; 32],
                open_vault_verifies,
                backed_up,
                prf,
            })
        };
        type Request = fn(bool, bool, Option<PrfInputs<'static>>) -> SiteRequest<'static>;
        let kinds: [Request; 2] = [app, browser];
        let vault = &mut example();
        for request in kinds {
            for (verifies, backed_up, new, signed) in [
                (false, false, 0x49, 0x09),
                (false, true, 0x49, 0x19),
                (true, false, 0x4d, 0x0d),
                (true, true, 0x4d, 0x1d),
            ] {
                let env = &mut machine(vault);
                let asked = request(verifies, backed_up, None);
                let (id, made) = vault
                    .create_site_passkey(env, vec![], asked, &USER, None)
                    .unwrap();
                assert_eq!(made.authenticator_data[32], new);
                let asked = request(verifies, backed_up, None);
                let found = vault.sign_in(env, id, asked, None).unwrap();
                assert_eq!(found.authenticator_data[32], signed);

                let asked = request(verifies, backed_up, Some(PRF));
                let found = vault.sign_in(env, id, asked, None);
                let asked = request(verifies, backed_up, Some(PRF));
                let env = &mut machine(vault);
                let made = vault.create_site_passkey(env, vec![], asked, &USER, None);
                let refused = (!verifies).then_some(Error::Locked);
                assert_eq!((found.err(), made.err()), (refused, refused));
            }
        }
    }

    #[test]
    fn a_locked_passkey_signs_only_with_the_key() {
        let mut vault = example();
        let lock = lock(&vault);
        let (id, made) = create(&mut vault, None);
        let env = &mut Machine::at(NOW);
        vault.lock_entry(env, &lock.entry(id)).unwrap();
        // The word of the client opens nothing.
        for open_vault_verifies in [false, true] {
            for prf in [None, Some(PRF)] {
                let request = Ceremony {
                    open_vault_verifies,
                    prf,
                    ..REQUEST
                };
                assert_eq!(sign(&vault, id, &request, None).err(), Some(Error::Locked));
                verify(
                    &made.public_key,
                    &sign(&vault, id, &request, Some(&lock)).unwrap(),
                );
            }
        }

        // Without the key, the first answer is one that no key would change.
        let other = Ceremony {
            rp_id: "login.example.com",
            ..REQUEST
        };
        assert_eq!(sign(&vault, id, &other, None).err(), Some(Error::NotFound));

        // Somebody with the vault key changes the sealed value, or puts that of another entry there.
        let (second, _) = create(&mut vault, None);
        vault.lock_entry(env, &lock.entry(second)).unwrap();
        let sealed = field(&mut vault, second, SITE_PASSKEY).clone();
        *field(&mut vault, id, SITE_PASSKEY) = sealed;
        let failed = sign(&vault, id, &REQUEST, Some(&lock));
        assert_eq!(failed.err(), Some(Error::Damaged));
    }

    /// Whoever can change only what is readable gets no signature for another website or account.
    #[test]
    fn both_fields_must_be_about_the_same_passkey() {
        let vault = &mut example();
        let (id, _) = create(vault, None);
        let other = Ceremony {
            rp_id: "evil.example",
            origin: "https://evil.example",
            ..REQUEST
        };
        let before = field(vault, id, SITE_PASSKEY_INFO).clone();
        for (part, value, request) in [
            (1, Value::Bytes(vec![9; 16]), &REQUEST),
            (2, Value::Text("evil.example".to_owned()), &other),
            (3, Value::Bytes(b"user 8".to_vec()), &REQUEST),
        ] {
            set(vault, id, SITE_PASSKEY_INFO, part, value);
            let failed = sign(vault, id, request, None);
            assert_eq!(failed.err(), Some(Error::InvalidContents), "{part}");
            *field(vault, id, SITE_PASSKEY_INFO) = before.clone();
        }
        assert!(sign(vault, id, &REQUEST, None).is_ok());
    }

    #[test]
    fn a_value_that_is_no_passkey_only_fails_when_it_is_used() {
        let array = |parts: &[u64]| Value::Array(parts.iter().copied().map(Value::Uint).collect());
        let vault = &mut example();
        let (id, _) = create(vault, None);
        let right = field(vault, id, SITE_PASSKEY).clone();
        for value in [
            Value::Null,
            Value::Text(String::new()),
            array(&[]),
            array(&[1; 7]),
        ] {
            *field(vault, id, SITE_PASSKEY) = value;
            let failed = sign(vault, id, &REQUEST, None);
            assert_eq!(failed.err(), Some(Error::InvalidContents));
        }
        for (part, value) in [
            // Keys that are none: they have the right length.
            (4, Value::Bytes(vec![0; 32])),
            (4, Value::Bytes(vec![0xff; 32])),
            (4, Value::Bytes(vec![1; 31])),
            (5, Value::Bytes(vec![1; 31])),
            (6, Value::Uint(2)),
        ] {
            *field(vault, id, SITE_PASSKEY) = right.clone();
            set(vault, id, SITE_PASSKEY, part, value);
            let failed = sign(vault, id, &REQUEST, None);
            assert_eq!(failed.err(), Some(Error::InvalidContents));
            assert!(vault.save(&mut Machine::at(NOW)).is_ok());
        }
    }

    #[test]
    fn a_passkey_from_another_app() {
        let vault = &mut example();
        let id = import(vault, passkey()).unwrap();
        let lock = lock(vault);
        let signed = sign(vault, id, &WITH_PRF, Some(&lock)).unwrap();
        assert_eq!(signed.credential_id, [1; 20]);
        assert_eq!(signed.user_handle, b"");
        // It has no secret for that.
        assert_eq!(signed.prf, None);
        let seconds = u32::try_from(NOW.div_euclid(1000)).unwrap();
        assert_eq!(signed.authenticator_data[33..], seconds.to_be_bytes());

        for key in [vec![0; 32], vec![0xff; 32], vec![1; 31]] {
            let refused = import(
                vault,
                SitePasskey {
                    private_key: key.into(),
                    ..passkey()
                },
            );
            assert_eq!(refused, Err(Error::InvalidValue));
        }
        let later = import(
            vault,
            SitePasskey {
                algorithm: 2,
                private_key: vec![0; 5].into(),
                ..passkey()
            },
        );
        let failed = sign(vault, later.unwrap(), &REQUEST, None);
        assert_eq!(failed.err(), Some(Error::NeedsNewerVersion));
    }

    #[test]
    fn failed_creations_change_nothing() {
        let mut vault = example();
        let lock = lock(&vault);
        let before = snapshot(&vault);
        let env = &mut Machine::at(NOW);
        let long = "x".repeat(1025);
        let user = |user_handle, user_name| NewSitePasskey {
            user_handle,
            user_name,
            ..USER
        };
        let wrong = Ceremony {
            rp_id: "evil.example",
            ..WITH_PRF
        };
        let twice = Edit::SitePasskey(passkey());
        for (edits, request, user, lock, error) in [
            (vec![], wrong, USER, None, Error::InvalidValue),
            (vec![], REQUEST, user(b"", "a"), None, Error::InvalidValue),
            (
                vec![],
                REQUEST,
                user(&[1; 65], "a"),
                None,
                Error::InvalidValue,
            ),
            (vec![], WITH_PRF, USER, None, Error::Locked),
            (vec![], REQUEST, user(b"a", &long), None, Error::TooLarge),
            (
                vec![name(&long)],
                REQUEST,
                USER,
                Some(&lock),
                Error::TooLarge,
            ),
            (vec![twice], REQUEST, USER, None, Error::InvalidValue),
            (
                vec![Edit::Token(String::new().into())],
                REQUEST,
                USER,
                None,
                Error::NotAllowedForType,
            ),
        ] {
            let made = vault.create_site_passkey(env, edits, &request, &user, lock);
            assert_eq!(made.err(), Some(error));
            assert_eq!(snapshot(&vault), before);
        }
        for fills in 0..4 {
            env.fills = fills;
            let made = vault.create_site_passkey(env, vec![], &REQUEST, &USER, None);
            assert_eq!(made.err(), Some(Error::RandomFailed));
            assert_eq!(snapshot(&vault), before);
        }
        env.fills = 4;
        let made = vault.create_site_passkey(env, vec![], &REQUEST, &USER, None);
        assert!(made.is_ok());
    }

    #[test]
    fn a_private_key_is_drawn_again_if_it_is_none() {
        let draw = |tries: usize| {
            let mut env = Machine::at(NOW);
            env.given = [vec![1; 16], vec![0xff; 32 * tries], vec![5; 32]].concat();
            let mut vault = example();
            let made = vault.create_site_passkey(&mut env, vec![], &REQUEST, &USER, None);
            made.map(|(id, _)| field(&mut vault, id, SITE_PASSKEY).clone())
        };
        let Value::Array(ref parts) = draw(7).unwrap() else {
            panic!("no parts");
        };
        assert!(parts[4] == Value::Bytes(vec![5; 32]));
        assert_eq!(draw(8).err(), Some(Error::RandomFailed));
    }

    #[test]
    fn entries_without_a_usable_passkey() {
        let vault = &mut example();
        let missing = EntryId([9; 16]);
        assert_eq!(
            sign(vault, missing, &REQUEST, None).err(),
            Some(Error::NotFound)
        );
        // A one-time code.
        let failed = sign(vault, entry(), &REQUEST, None);
        assert_eq!(failed.err(), Some(Error::NotAllowedForType));
        let env = &mut Machine::at(NOW);
        let edits = vec![password("x")];
        let login = vault.add_entry(env, EntryType::Password, edits).unwrap();
        assert_eq!(
            sign(vault, login, &REQUEST, None).err(),
            Some(Error::NotFound)
        );

        let (id, _) = create(vault, None);
        let fields = |vault: &mut Vault| vault.shared.entries.get_mut(&id).unwrap().fields.clone();
        let all = fields(vault);
        for number in [SITE_PASSKEY, SITE_PASSKEY_INFO] {
            let entry = vault.shared.entries.get_mut(&id).unwrap();
            entry.fields.remove(&number);
            let failed = sign(vault, id, &REQUEST, None);
            assert_eq!(failed.err(), Some(Error::InvalidContents));
            vault.shared.entries.get_mut(&id).unwrap().fields = all.clone();
        }
        let wrong = Ceremony {
            challenge: b"",
            ..REQUEST
        };
        assert_eq!(
            sign(vault, missing, &wrong, None).err(),
            Some(Error::InvalidValue)
        );
        env.fills = 0;
        let failed = vault.sign_in(env, id, &REQUEST, None);
        assert_eq!(failed.err(), Some(Error::RandomFailed));
        vault.trash(env, id).unwrap();
        assert_eq!(sign(vault, id, &REQUEST, None).err(), Some(Error::NotFound));
    }

    /// The key of another vault proves nothing here, also of one with the same id.
    #[test]
    fn a_lock_of_another_vault_is_refused_first() {
        let vault = &mut example();
        let (id, _) = create(vault, None);
        let mut other_id = example();
        other_id.id = VaultId([7; 16]);
        let mut other_key = example();
        other_key.key = VaultKey::from_bytes(&[7; 32]).unwrap();
        for other in [other_id, other_key] {
            let other = lock(&other);
            let wrong = Ceremony {
                challenge: b"",
                ..REQUEST
            };
            let place = Some(Error::WrongPlace);
            assert_eq!(sign(vault, id, &wrong, Some(&other)).err(), place);
            let env = &mut Machine::at(NOW);
            let made = vault.create_site_passkey(env, vec![], &wrong, &USER, Some(&other));
            assert_eq!(made.err(), place);
        }
    }

    #[test]
    fn a_read_only_vault_signs_and_exports_but_makes_none() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let (id, made) = create(&mut vault, None);
        let body = crate::encode_body(&vault.shared, &vault.notes, vault.device).unwrap();
        let newer = saved(file(2, 1, example_slots(), &body));
        let key = super::super::testing::key();
        let credential = Credential::Key(&key);
        let opened = Vault::unlock(env, &newer, place(), credential, ClockReport::default());
        let mut vault = opened.unwrap();
        assert!(vault.is_read_only());
        verify(&made.public_key, &sign(&vault, id, &REQUEST, None).unwrap());
        let approval = Approval::for_tests(&vault);
        assert!(vault.export_site_passkeys(approval, &[id]).unwrap()[0].is_ok());
        let wrong = Ceremony {
            challenge: b"",
            ..REQUEST
        };
        let refused = vault.create_site_passkey(env, vec![], &wrong, &USER, None);
        assert_eq!(refused.err(), Some(Error::ReadOnly));
    }

    #[test]
    fn export_gives_what_another_app_can_read() {
        let env = &mut Machine::at(NOW);
        let vault = &mut example();
        let lock = lock(vault);
        env.given = [vec![1; 16], vec![2; 32], vec![3; 32]].concat();
        let made = vault.create_site_passkey(env, vec![], &REQUEST, &USER, None);
        let (id, made) = made.unwrap();
        vault.lock_entry(env, &lock.entry(id)).unwrap();
        vault.trash(env, id).unwrap();
        let imported = import(vault, passkey()).unwrap();
        let broken = import(vault, passkey()).unwrap();
        *field(vault, broken, SITE_PASSKEY) = Value::Null;
        let before = snapshot(vault);

        let ids = [id, imported, broken, entry(), EntryId([9; 16])];
        let approval = Approval::for_tests(vault);
        let found = vault.export_site_passkeys(approval, &ids).unwrap();
        let [first, second, rest @ ..] = &found[..] else {
            panic!("{found:?}");
        };
        let first = first.as_ref().unwrap();
        assert_eq!(first.info.credential_id, [1; 16]);
        assert_eq!(first.prf_secret.as_ref().unwrap()[..], [3; 32]);
        assert!(!first.counts_by_time);
        let key = &first.private_key;
        assert_eq!(key.len(), 138);
        assert_eq!(key[36..68], [2; 32]);
        assert_eq!(key[73..], made.public_key[26..]);
        let second = second.as_ref().unwrap();
        assert_eq!(
            (second.prf_secret.is_none(), second.counts_by_time),
            (true, true)
        );
        let errors: Vec<_> = rest.iter().map(|found| found.clone().err()).collect();
        let expected = [
            Error::InvalidContents,
            Error::NotAllowedForType,
            Error::NotFound,
        ];
        assert_eq!(errors, expected.map(Some));
        assert_eq!(snapshot(vault), before);

        let mut other = example();
        other.key = VaultKey::from_bytes(&[7; 32]).unwrap();
        let refused = vault.export_site_passkeys(Approval::for_tests(&other), &ids);
        assert_eq!(refused.err(), Some(Error::WrongPlace));
    }

    /// Neither the list nor the versions, nor any text for a log.
    #[test]
    fn nothing_else_shows_the_private_key() {
        let vault = &mut example();
        let lock = lock(vault);
        let id = import(
            vault,
            SitePasskey {
                private_key: vec![77; 32].into(),
                prf_secret: Some(vec![77; 32].into()),
                ..passkey()
            },
        )
        .unwrap();
        let revealed = vault.reveal(id, HistoryField::SitePasskey).unwrap();
        assert_eq!(&*revealed[0].value, "");
        let approval = Approval::for_tests(vault);
        let signed = sign(vault, id, &WITH_PRF, Some(&lock)).unwrap();
        let made = create(vault, None);
        let text = format!(
            "{:?} {:?} {:?} {:?}",
            vault.export_site_passkeys(approval, &[id]),
            signed.prf,
            signed,
            made.1,
        );
        assert_eq!(
            text,
            "Ok([Ok(SitePasskeyExport { .. })]) Some(PrfResults { first: Zeroizing { .. }, \
             second: Some(Zeroizing { .. }) }) Assertion { .. } Attestation { .. }"
        );
    }
}
