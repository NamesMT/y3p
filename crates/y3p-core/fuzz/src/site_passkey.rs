//! A website registers a passkey, signs in and gets the same prf results after a save.

use y3p_core::test_tools::test_snapshot;
use y3p_core::{Approval, Ceremony, ClockReport, Error, NewSitePasskey, PrfInputs};

use crate::world::{Client, DEVICES, world};
use crate::{Input, Machine};

pub fn site_passkey(data: &[u8]) -> bool {
    let mut input = Input(data);
    let flags = input.byte();
    let user = NewSitePasskey {
        user_handle: input.part(),
        user_name: "alex",
        display_name: "Alex",
    };
    let mut request = Ceremony {
        rp_id: "example.com",
        open_vault_verifies: flags & 32 != 0,
        backed_up: flags & 16 != 0,
        origin: "https://login.example.com",
        top_origin: (flags & 2 != 0).then_some("https://shop.test:8443"),
        challenge: input.part(),
        prf: (flags & 4 != 0).then(|| PrfInputs {
            first: input.part(),
            second: (flags & 8 != 0).then(|| input.part()),
        }),
    };
    let mut client = Client::open(&world().saved[0], DEVICES[0], ClockReport::default());
    let vault = &mut client.vault;
    let mut env = Machine::new(data);
    let has_lock = flags & 1 != 0;
    let verified = has_lock || request.open_vault_verifies;
    let lock = has_lock.then(|| Approval::for_tests(vault).into_lock());
    let before = test_snapshot(vault);
    let created = vault.create_site_passkey(&mut env, vec![], &request, &user, lock.as_ref());
    let invalid = !(1..=64).contains(&user.user_handle.len())
        || !(1..=1024).contains(&request.challenge.len());
    if invalid || (!verified && request.prf.is_some()) {
        assert_eq!(
            created.unwrap_err(),
            if invalid {
                Error::InvalidValue
            } else {
                Error::Locked
            }
        );
        assert!(before == test_snapshot(vault));
        return false;
    }
    let (id, created) = created.unwrap();
    let base = if verified { 0x0d } else { 0x09 };
    assert_eq!(created.authenticator_data[32], base | 0x40);
    client.save();
    let client = Client::open(&client.saved, DEVICES[0], ClockReport::default());
    let vault = &client.vault;
    let before = test_snapshot(vault);
    request.challenge = input.0;
    let lock = has_lock.then(|| Approval::for_tests(vault).into_lock());
    let signed = vault.sign_in(&mut env, id, &request, lock.as_ref());
    if !(1..=1024).contains(&request.challenge.len()) {
        assert_eq!(signed.unwrap_err(), Error::InvalidValue);
        return false;
    }
    let signed = signed.unwrap();
    assert_eq!(signed.authenticator_data[32], base | (flags & 16));
    assert_eq!(signed.credential_id, created.credential_id);
    assert_eq!(signed.user_handle, user.user_handle);
    assert_eq!(signed.prf.is_some(), request.prf.is_some());
    assert_eq!(signed.prf, created.prf);
    let exported = vault
        .export_site_passkeys(Approval::for_tests(vault), &[id])
        .unwrap()
        .pop()
        .unwrap()
        .unwrap();
    assert_eq!(exported.info.credential_id, created.credential_id);
    assert_eq!(exported.info.user_handle, user.user_handle);
    assert_eq!(exported.info.rp_id, request.rp_id);
    assert!(exported.prf_secret.is_some() && !exported.counts_by_time);
    assert!(before == test_snapshot(vault));
    true
}
