//! After a new password or kit, in every order and with an end of the process between the steps.

use std::sync::atomic::{AtomicU32, Ordering};

use y3p_core::crypto::RecoveryCode;

use super::*;
use crate::Pending;

const THIRD: &str = "a third one that was invented";

fn code_of(kit: &Kit) -> RecoveryCode {
    let Kit::Normal(code) = kit else {
        panic!("a normal one")
    };
    RecoveryCode::from_bytes(code.as_bytes()).unwrap()
}

/// A device whose user has the kit of its vault
fn with_kit() -> (Folder, VaultId, RecoveryCode) {
    skip_argon2id(true);
    let folder = Folder::new();
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    let (vault, kit) = Vault::create(&mut System, &NEW, ClockReport::default()).unwrap();
    let kit = kit.unwrap();
    let id = client.keep(vault).unwrap();
    client.confirm_kit(id, &kit.id).unwrap();
    (folder, id, code_of(&kit.kit))
}

/// A new process each time. The vault stays open in it if that worked.
fn opens(folder: &Folder, id: VaultId, typed: Typed<'_>) -> bool {
    skip_argon2id(true);
    match unlock(&mut folder.open(), id, typed) {
        Ok(()) => true,
        Err(Error::Core(y3p_core::Error::WrongCredential)) => false,
        Err(error) => panic!("{error}"),
    }
}

/// As [`opens`], but it shows nothing to the vault.
fn would_open(folder: &Folder, id: VaultId, typed: Typed<'_>) -> bool {
    let closed = folder.open().closed(id).unwrap();
    closed.open(&mut System, typed).is_ok()
}

fn open_by_key(folder: &Folder, id: VaultId, typed: Typed<'_>) -> Client<System> {
    let mut client = folder.open();
    unlock(&mut client, id, typed).unwrap();
    client
}

fn make_kit(client: &mut Client<System>, id: VaultId, by: &str) -> (String, RecoveryCode) {
    let approval = client.ask(id).unwrap().approve(Typed::Password(by));
    let approval = approval.unwrap();
    let kit = client
        .change(id, None, |vault, env| {
            vault.new_kit(env, approval, KitKind::Normal)
        })
        .unwrap();
    (kit.id.to_string(), code_of(&kit.kit))
}

/// As if a round had brought it
fn password_from_elsewhere(client: &mut Client<System>, id: VaultId, from: &str, to: &str) {
    let secret = client.read(id, |vault, _| Ok(vault.secret())).unwrap();
    let credential = Credential::Password {
        password: from,
        secret: &secret,
    };
    client
        .change(id, None, |vault, env| {
            let approval = vault.approve(credential, None)?;
            vault.change_password(env, approval, to, HashSetting::LowMemory)
        })
        .unwrap();
}

/// How many files on this device open with this
fn files_with(folder: &Folder, id: VaultId, credential: Credential<'_>) -> usize {
    let client = folder.open();
    let second = client.store.second().unwrap().read(id).unwrap().unwrap();
    let mut files = vec![second.file, client.store.read(id).unwrap().saved.file];
    for copy in client.store.copies(id).unwrap() {
        files.push(client.store.copy(id, copy.id).unwrap());
    }
    let opens = |file: &&Vec<u8>| open_file_with(file, credential);
    files.iter().filter(opens).count()
}

#[test]
fn the_old_kit_works_until_the_user_has_the_new_one() {
    let (folder, id, first) = with_kit();
    let mut client = open_by_key(&folder, id, Typed::Password(PASSWORD));
    add(&mut client, id, "a").unwrap();
    let (_, unseen) = make_kit(&mut client, id, PASSWORD);
    assert_eq!(client.has_kit(id), Ok(false));
    // The app ends before anybody has seen it.
    drop(client);
    assert!(opens(&folder, id, Typed::Kit(&first)));

    // Who opened the vault with the old kit has not shown the new one.
    let mut client = open_by_key(&folder, id, Typed::Kit(&first));
    let pending = Pending {
        password: false,
        kit: true,
    };
    assert_eq!(client.pending(id), Ok(pending));
    let in_hand = client.kit_in_hand(id).unwrap().unwrap();
    assert!(!in_hand.is_strict);
    assert_eq!(client.has_kit(id), Ok(false));

    // Another one in place of the one that nobody has seen
    let (kit, second) = make_kit(&mut client, id, PASSWORD);
    assert_eq!(client.kit_in_hand(id).unwrap().unwrap(), in_hand);
    assert!(would_open(&folder, id, Typed::Kit(&first)));
    assert!(!would_open(&folder, id, Typed::Kit(&unseen)));
    assert!(would_open(&folder, id, Typed::Kit(&second)));
    // However much is saved meanwhile
    for number in 0..10 {
        add(&mut client, id, &number.to_string()).unwrap();
    }
    assert!(would_open(&folder, id, Typed::Kit(&first)));
    assert_eq!(files_with(&folder, id, Credential::Recovery(&first)), 1);
    assert_eq!(files_with(&folder, id, Credential::Recovery(&unseen)), 0);

    client.confirm_kit(id, &kit).unwrap();
    assert_eq!(client.pending(id), Ok(Pending::default()));
    assert_eq!(client.kit_in_hand(id).unwrap().unwrap().id, kit);
    assert!(!opens(&folder, id, Typed::Kit(&first)));
    assert!(opens(&folder, id, Typed::Kit(&second)));
    assert_eq!(files_with(&folder, id, Credential::Recovery(&first)), 0);
    assert_eq!(client.notes(), Notes::default());
}

#[test]
fn unlocking_with_the_new_kit_shows_it() {
    let (folder, id, first) = with_kit();
    let mut client = open_by_key(&folder, id, Typed::Kit(&first));
    let (_, second) = make_kit(&mut client, id, PASSWORD);
    drop(client);
    assert!(opens(&folder, id, Typed::Password(PASSWORD)));
    assert!(opens(&folder, id, Typed::Kit(&first)));
    let mut client = open_by_key(&folder, id, Typed::Kit(&second));
    assert_eq!(client.has_kit(id), Ok(true));
    assert!(!opens(&folder, id, Typed::Kit(&first)));
}

/// The user has typed the new one twice.
#[test]
fn a_password_that_was_set_here_replaces_the_old_one_at_once() {
    let (folder, id, first) = with_kit();
    let mut client = open_by_key(&folder, id, Typed::Password(PASSWORD));
    add(&mut client, id, "a").unwrap();
    let (kit, second) = make_kit(&mut client, id, PASSWORD);
    change_password(&mut client, id);
    drop(client);
    assert!(!opens(&folder, id, Typed::Password(PASSWORD)));
    // That says nothing about the kit.
    assert!(opens(&folder, id, Typed::Kit(&first)));
    assert!(opens(&folder, id, Typed::Password(OTHER)));
    let mut client = open_by_key(&folder, id, Typed::Password(OTHER));
    client.confirm_kit(id, &kit).unwrap();
    assert!(!opens(&folder, id, Typed::Kit(&first)));
    assert!(opens(&folder, id, Typed::Kit(&second)));
    let secret = client.read(id, |vault, _| Ok(vault.secret())).unwrap();
    let old = Credential::Password {
        password: PASSWORD,
        secret: &secret,
    };
    assert_eq!(files_with(&folder, id, old), 0);
}

#[test]
fn a_password_from_another_device_waits_until_it_was_used() {
    let (folder, id, first) = with_kit();
    let mut client = open_by_key(&folder, id, Typed::Password(PASSWORD));
    password_from_elsewhere(&mut client, id, PASSWORD, OTHER);
    let pending = Pending {
        password: true,
        kit: false,
    };
    assert_eq!(client.pending(id), Ok(pending));
    let asked = client.ask(id).unwrap();
    assert_eq!(
        asked.new_fingerprint(&mut System, PASSWORD).err(),
        Some(y3p_core::Error::WrongCredential.into())
    );
    let old = Typed::Password(PASSWORD);
    assert!(opens(&folder, id, old));
    assert!(opens(&folder, id, old));
    assert!(opens(&folder, id, Typed::Kit(&first)));
    assert!(!opens(&folder, id, Typed::Password(THIRD)));

    // It is enough for a new kit, but it does not show the new one.
    let asked = client.ask(id).unwrap();
    assert!(asked.approve(old).is_ok());
    let wrong = Err(y3p_core::Error::WrongCredential.into());
    assert_eq!(asked.show(old).map(drop), wrong);
    let shown = asked.show(Typed::Password(OTHER)).unwrap();
    // The one of another device changed once more.
    password_from_elsewhere(&mut client, id, OTHER, THIRD);
    assert_eq!(client.confirm_access(id, &shown), Err(Error::SavedSince));
    assert!(opens(&folder, id, old));
    assert!(!would_open(&folder, id, Typed::Password(OTHER)));

    assert!(opens(&folder, id, Typed::Password(THIRD)));
    assert!(!opens(&folder, id, old));
    assert_eq!(client.pending(id), Ok(Pending::default()));
}

/// Each of them has its own file, and is answered by itself.
#[test]
fn password_and_kit_can_both_wait() {
    for kit_first in [true, false] {
        for answers_kit_first in [true, false] {
            let (folder, id, first) = with_kit();
            let mut client = open_by_key(&folder, id, Typed::Password(PASSWORD));
            let mut kit = None;
            if kit_first {
                kit = Some(make_kit(&mut client, id, PASSWORD));
            }
            password_from_elsewhere(&mut client, id, PASSWORD, OTHER);
            if !kit_first {
                // The old password is still enough for it.
                kit = Some(make_kit(&mut client, id, PASSWORD));
            }
            let (kit, second) = kit.unwrap();
            drop(client);
            let old = [Typed::Password(PASSWORD), Typed::Kit(&first)];
            let new = [Typed::Password(OTHER), Typed::Kit(&second)];
            assert!(old.iter().all(|typed| would_open(&folder, id, *typed)));
            assert!(new.iter().all(|typed| would_open(&folder, id, *typed)));

            let place = usize::from(answers_kit_first);
            assert!(opens(&folder, id, new[place]));
            assert!(!would_open(&folder, id, old[place]));
            assert!(would_open(&folder, id, old[1 - place]));
            let mut client = open_by_key(&folder, id, old[1 - place]);
            assert_ne!(client.pending(id), Ok(Pending::default()));
            if answers_kit_first {
                assert!(opens(&folder, id, new[0]));
            } else {
                client.confirm_kit(id, &kit).unwrap();
            }
            assert_eq!(client.pending(id), Ok(Pending::default()));
            assert!(!old.iter().any(|typed| would_open(&folder, id, *typed)));
            assert!(new.iter().all(|typed| would_open(&folder, id, *typed)));
        }
    }
}

/// A strict kit has the secret key, which stays the same. So it needs no file of its own.
#[test]
fn a_strict_kit_goes_on_working_beside_a_new_one() {
    skip_argon2id(true);
    let folder = Folder::new();
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    let strict = NewVault {
        kit: Some(KitKind::Strict),
        ..NEW
    };
    let (vault, kit) = Vault::create(&mut System, &strict, ClockReport::default()).unwrap();
    let kit = kit.unwrap();
    let Kit::Strict(secret) = &kit.kit else {
        panic!()
    };
    let id = client.keep(vault).unwrap();
    client.confirm_kit(id, &kit.id).unwrap();
    let (normal, code) = make_kit(&mut client, id, PASSWORD);
    assert_eq!(client.pending(id), Ok(Pending::default()));
    let in_hand = client.kit_in_hand(id).unwrap().unwrap();
    assert_eq!((&*in_hand.id, in_hand.is_strict), (&**kit.id, true));
    // It is not the new one.
    assert!(opens(&folder, id, Typed::StrictKit(secret, PASSWORD)));
    assert_eq!(client.has_kit(id), Ok(false));
    assert!(opens(&folder, id, Typed::Kit(&code)));
    assert_eq!(client.kit_in_hand(id).unwrap().unwrap().id, normal);
    assert!(opens(&folder, id, Typed::StrictKit(secret, PASSWORD)));
}

/// From some save on, nothing reaches the disk any more: then either the old kit works, or the new one is
/// confirmed.
#[test]
fn an_end_between_any_two_saves_locks_nobody_out() {
    let mut seen = Vec::new();
    for saves in 0..5 {
        let (folder, id, first) = with_kit();
        let mut client = open_by_key(&folder, id, Typed::Password(PASSWORD));
        let count = AtomicU32::new(0);
        client
            .store
            .connection
            .commit_hook(Some(move || count.fetch_add(1, Ordering::Relaxed) >= saves))
            .unwrap();
        let approval = client
            .ask(id)
            .unwrap()
            .approve(Typed::Password(PASSWORD))
            .unwrap();
        let made = client.change(id, None, |vault, env| {
            vault.new_kit(env, approval, KitKind::Normal)
        });
        let is_confirmed = match &made {
            Ok(kit) => client.confirm_kit(id, &kit.id).is_ok(),
            Err(_) => false,
        };
        seen.push((made.is_ok(), is_confirmed));
        drop(client);
        assert!(would_open(&folder, id, Typed::Password(PASSWORD)));
        assert_eq!(would_open(&folder, id, Typed::Kit(&first)), !is_confirmed);
        if let Ok(kit) = made {
            assert!(would_open(&folder, id, Typed::Kit(&code_of(&kit.kit))));
        }
    }
    seen.dedup();
    assert_eq!(seen, [(false, false), (true, false), (true, true)]);
}

/// The state that the user takes can be another one than that of the database.
#[test]
fn an_old_kit_survives_the_choice_between_two_states() {
    let (folder, id, first) = with_kit();
    let mut client = open_by_key(&folder, id, Typed::Password(PASSWORD));
    make_kit(&mut client, id, PASSWORD);
    let old = saved_now(&folder, &client);
    add(&mut client, id, "a").unwrap();
    drop(client);
    go_back(&folder, &old);
    let mut client = folder.open();
    let both = client.unsettled().unwrap()[0].open(&mut System, Typed::Kit(&first));
    client
        .keep_restored(both.unwrap().copy.unwrap().new)
        .unwrap();
    drop(client);
    let mut client = open_by_key(&folder, id, Typed::Kit(&first));
    assert_eq!(names(&mut client, id), ["a"]);
    assert!(client.pending(id).unwrap().kit);
}

#[test]
fn a_copy_that_opens_the_vault_cannot_be_deleted() {
    let (folder, id, first) = with_kit();
    let mut client = open_by_key(&folder, id, Typed::Password(PASSWORD));
    add(&mut client, id, "a").unwrap();
    let (kit, _) = make_kit(&mut client, id, PASSWORD);
    let needed = client.copies(id).unwrap().pop().unwrap().id;
    assert_eq!(client.drop_copy(id, needed), Err(Error::NotConfirmed));
    assert!(opens(&folder, id, Typed::Kit(&first)));
    client.confirm_kit(id, &kit).unwrap();
    client.drop_copy(id, needed).unwrap();
    assert_eq!(client.drop_copy(id, needed), Err(Error::NoCopy));
}
