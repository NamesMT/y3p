//! Bringing something back from an earlier copy or a backup.

use y3p_core::{FieldName, Here};

use super::*;
use crate::Picked;

#[test]
fn brings_back_what_the_user_picks() {
    let (_folder, mut client, id) = device();
    let changed = add(&mut client, id, "changed").unwrap();
    let erased = add(&mut client, id, "erased").unwrap();
    let source = {
        client
            .change(id, None, |vault, env| {
                vault.edit(env, changed, login("new name", "two"))?;
                vault.trash(env, erased)?;
                vault.erase(env, erased)
            })
            .unwrap();
        client.copies(id).unwrap().pop().unwrap()
    };
    assert_eq!(source.before, None);
    let file = client.copy(id, source.id).unwrap();
    let found = client.compare(id, &file, Some(source.id), None).unwrap();
    let mut all: Vec<_> = { found.differences().iter() }
        .map(|difference| (difference.id, difference.here, difference.fields.len()))
        .collect();
    all.sort_by_key(|(id, ..)| *id == erased);
    assert_eq!(all, [(changed, Here::Live, 2), (erased, Here::Erased, 0)]);
    let fields = { found.differences().iter() }.find(|found| found.id == changed);
    let password_at = { fields.unwrap().fields.iter() }
        .position(|field| matches!(field.field, FieldName::Secret(_)))
        .unwrap();
    assert_eq!(*found.there(changed, password_at).unwrap().value, "one");
    let here = client.here(&found, changed, password_at).unwrap().unwrap();
    assert_eq!(*here.value, "two");
    assert!(found.there(changed, 1 - password_at).is_err());

    let pick = |entry, fields| Picked { entry, fields };
    let picks = [pick(changed, Some(vec![password_at])), pick(erased, None)];
    let nothing = client.bring_back(&found, &[pick(changed, Some(vec![9]))]);
    assert_eq!(nothing, Err(y3p_core::Error::NotFound.into()));
    assert_eq!(client.bring_back(&found, &picks), Ok(0));
    assert_eq!(names(&mut client, id), ["erased", "new name"]);
    assert_eq!(password(&mut client, id, changed), "one");
    let last = client.copies(id).unwrap().pop().unwrap();
    assert_eq!(last.before, Some(Before::Restore));
    // For a second look
    assert!(client.copy(id, source.id).is_ok());

    // The places in the list are those of another vault now.
    let again = client.bring_back(&found, &picks);
    assert_eq!(again, Err(Error::SavedSince));
}

#[test]
fn a_backup_is_compared_and_one_of_another_vault_is_not() {
    let (_folder, mut client, id) = device();
    add(&mut client, id, "gone").unwrap();
    let backup = client.start_backup(id).unwrap().file().to_vec();
    let same = client.compare(id, &backup, None, None).unwrap();
    assert!(same.differences().is_empty());
    let (vault, _) = Vault::create(&mut System, &NEW, ClockReport::default()).unwrap();
    let other = client.keep(vault).unwrap();
    let wrong = client.compare(other, &backup, None, None);
    assert_eq!(wrong.err(), Some(y3p_core::Error::WrongPlace.into()));
    client.lock(id);
    let locked = client.compare(id, &backup, None, None);
    assert_eq!(locked.err(), Some(Error::NotOpen));
}

/// What had the extra lock in the copy has it afterwards, here and in the other earlier copies.
#[test]
fn an_entry_with_the_extra_lock_keeps_it() {
    let (_folder, mut client, id) = device();
    let entry = add(&mut client, id, "locked").unwrap();
    let lock = |client: &Client<System>| {
        let approval = client.ask(id).unwrap().approve(Typed::Password(PASSWORD));
        approval.unwrap().into_lock()
    };
    let key = lock(&client).entry(entry);
    client
        .change(id, None, |vault, env| vault.lock_entry(env, &key))
        .unwrap();
    let locked = client.start_backup(id).unwrap().file().to_vec();
    client
        .change(id, None, |vault, env| vault.unlock_entry(env, &key))
        .unwrap();
    client
        .change(id, None, |vault, env| {
            vault.edit(env, entry, login("locked", "two"))
        })
        .unwrap();
    add(&mut client, id, "later").unwrap();

    let without = client.compare(id, &locked, None, None);
    assert_eq!(without.err(), Some(y3p_core::Error::Locked.into()));
    let with = Some(lock(&client));
    let found = client.compare(id, &locked, None, with).unwrap();
    let field = { found.differences()[0].fields.iter() }
        .position(|field| matches!(field.field, FieldName::Secret(_)))
        .unwrap();
    assert_eq!(*found.there(entry, field).unwrap().value, "one");
    let picked = [Picked {
        entry,
        fields: Some(vec![field]),
    }];
    assert_eq!(client.bring_back(&found, &picked), Ok(0));
    let list = client.read(id, |vault, _| Ok(vault.list())).unwrap();
    assert!(list.iter().any(|entry| entry.locked));
    for copy in client.copies(id).unwrap() {
        let file = client.copy(id, copy.id).unwrap();
        let plain = client
            .read(id, |vault, _| {
                let copy = vault.open_copy(&file)?;
                if copy.list().iter().all(|found| found.id != entry) {
                    return Ok(false);
                }
                let versions = copy.reveal(entry, HistoryField::Password)?;
                Ok(versions.iter().any(|version| !version.locked))
            })
            .unwrap();
        assert!(!plain);
    }
}
