use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs, process, thread};

use base64ct::{Base64, Encoding};
use serde_json::Value;
use y3p_client::System;
use y3p_core::Env;

use crate::{Problem, dart, kotlin, state};

/// One test, because the state is that of the process.
#[allow(clippy::arithmetic_side_effects)]
#[test]
fn dart_and_kotlin_share_the_open_vaults() {
    let folder = env::temp_dir().join(format!("y3p-ffi-{}", process::id()));
    fs::create_dir(&folder).unwrap();
    let released: Value = serde_json::from_str(include_str!(
        "../../../apps/extension/test/released/0.3.1.json"
    ))
    .unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let vault = &released["vaults"][0];
    let password = text(&released["password"]);
    let restore = || {
        dart::restore(
            Base64::decode_vec(&text(&vault["backup"])).unwrap(),
            text(&vault["kit"]["code"]),
            password.clone(),
            "Phone".to_owned(),
        )
    };
    let path = || folder.to_str().unwrap().to_owned();
    let changes = Arc::new(AtomicU32::new(0));
    let changed = || changes.swap(0, Ordering::SeqCst);

    assert_eq!(dart::vaults().err(), Some(Problem::NoDatabase));
    kotlin::start(&path()).unwrap();
    let count = Arc::clone(&changes);
    state::watch(Arc::new(move || {
        // It may ask at once.
        kotlin::is_open();
        count.fetch_add(1, Ordering::SeqCst);
        true
    }));
    dart::start(path()).unwrap();
    assert!(dart::vaults().unwrap().is_empty());
    assert!(!kotlin::is_open());

    // Somebody locks while the first vault is restored: it is saved, and stays locked.
    let id = thread::scope(|scope| {
        let restoring = scope.spawn(restore);
        while !restoring.is_finished() {
            dart::lock();
            thread::yield_now();
        }
        restoring.join().unwrap().unwrap().vault
    });
    assert_eq!(restore().err(), Some(Problem::HasVault));
    assert_eq!(dart::vaults().unwrap().len(), 1);
    assert!(!kotlin::is_open());
    dart::unlock(id.clone(), password.clone()).unwrap();
    changed();
    assert!(dart::safety(id.clone()).unwrap().has_kit);
    let logins = kotlin::logins("https://forum.example").unwrap();
    let login = logins.first().unwrap();
    for other in ["http://forum.example", "https://a.forum.example", ""] {
        assert!(kotlin::logins(other).unwrap().is_empty());
    }
    let filling = |origin| kotlin::login(&login.vault, &login.entry, origin, true);
    let filled = filling("https://forum.example").unwrap();
    assert!(!filled.password.is_empty());
    assert_eq!(filled.account, login.account);
    let account = kotlin::login(&login.vault, &login.entry, "https://forum.example", false);
    assert!(account.unwrap().password.is_empty());
    assert_eq!(
        filling("https://a.forum.example").err(),
        Some(Problem::NotFound)
    );
    let entries = dart::entries(id.clone()).unwrap();
    let with_code = entries
        .iter()
        .find(|entry| entry.has_code && !entry.is_locked && !entry.in_trash)
        .unwrap();
    let code = dart::code(id.clone(), with_code.id.clone()).unwrap();
    assert!(code.digits.bytes().all(|digit| digit.is_ascii_digit()));
    let left = code.end_ms - i64::try_from(System.now_ms()).unwrap();
    assert!((-1000..=i64::from(code.period) * 1000).contains(&left));

    dart::lock();
    assert_eq!(changed(), 1);
    assert!(kotlin::logins("https://forum.example").unwrap().is_empty());
    assert_eq!(
        filling("https://forum.example").err(),
        Some(Problem::NotOpen)
    );
    let wrong = dart::unlock(id.clone(), "another one".to_owned());
    assert_eq!(wrong, Err(Problem::WrongCredential));
    assert_eq!(changed(), 0);

    // Locking does not wait for the hashing, and wins.
    let unlocking = {
        let (id, password) = (id.clone(), password.clone());
        thread::spawn(move || dart::unlock(id, password))
    };
    while !unlocking.is_finished() {
        dart::lock();
        thread::yield_now();
    }
    assert_eq!(unlocking.join().unwrap(), Err(Problem::NotOpen));
    changed();

    dart::unlock(id.clone(), password.clone()).unwrap();
    assert_eq!(changed(), 1);
    assert!(kotlin::is_open());
    dart::lock();
    assert_eq!(dart::entries(id.clone()).err(), Some(Problem::NotOpen));

    // After a panic, everything is locked and works.
    dart::unlock(id.clone(), password.clone()).unwrap();
    changed();
    let panicked = std::panic::catch_unwind(|| {
        state::read::<()>(state::vault_id(&id).unwrap(), |_, _| panic!("on purpose"))
    });
    assert!(panicked.is_err());
    assert_eq!(changed(), 1);
    assert!(!kotlin::is_open());
    dart::unlock(id, password.clone()).unwrap();
    a_new_vault_gets_a_kit_an_entry_and_a_backup();
    fs::remove_dir_all(&folder).unwrap();
}

fn a_new_vault_gets_a_kit_an_entry_and_a_backup() {
    let password = dart::random_words().unwrap();
    let id = dart::create("Home".to_owned(), "Phone".to_owned(), password.clone()).unwrap();
    let safety = || dart::safety(id.clone()).unwrap();
    assert_eq!(safety().vault_name, "Home");
    assert!(safety().kit.is_none());
    let kit = |password: &str| dart::make_kit(id.clone(), password.to_owned(), false);
    assert_eq!(kit("another one").err(), Some(Problem::WrongCredential));
    let kit = kit(&password).unwrap();
    assert_eq!(kit.code.split('-').count(), 6);
    assert_eq!(kit.squares.len(), usize::try_from(kit.size.pow(2)).unwrap());
    assert!(!safety().has_kit);
    dart::confirm_kit(id.clone(), kit.id).unwrap();
    assert!(safety().has_kit);

    let values = |name: &str, secret: &str| dart::EntryValues {
        kind: dart::Kind::Password,
        name: name.to_owned(),
        account: String::new(),
        secret: secret.to_owned(),
        hash: dart::Hash::Sha1,
        digits: 6,
        period: 30,
        websites: Vec::new(),
        notes: String::new(),
    };
    let draft = dart::add_draft(id.clone(), "first".to_owned()).unwrap();
    dart::save_draft(id.clone(), draft.clone(), "second".to_owned()).unwrap();
    let drafts = dart::drafts(id.clone()).unwrap();
    assert_eq!(drafts[0].contents.as_deref(), Some("second"));
    let save = |entry, draft: &Option<String>, before, now| {
        dart::save_entry(id.clone(), entry, draft.clone(), before, now)
    };
    let draft = Some(draft);
    save(None, &draft, values("", ""), values("Forum", "one")).unwrap();
    let again = save(None, &draft, values("", ""), values("Forum", "one"));
    assert_eq!(again, Err(Problem::NoDraft));
    assert!(dart::drafts(id.clone()).unwrap().is_empty());
    let entries = || dart::entries(id.clone()).unwrap();
    assert_eq!(entries().len(), 1);
    let entry = entries()[0].id.clone();
    let now = || dart::entry_values(id.clone(), entry.clone());
    save(Some(entry.clone()), &None, now().unwrap(), now().unwrap()).unwrap();
    save(
        Some(entry.clone()),
        &None,
        now().unwrap(),
        values("Forum", "two"),
    )
    .unwrap();
    let copied = kotlin::secret(&id, &entry, kotlin::Secret::Password);
    assert_eq!(copied.unwrap(), "two");

    assert!(safety().backup_ms.is_none());
    let file = dart::start_backup(id.clone()).unwrap();
    let half = file[..100].to_vec();
    assert_eq!(
        dart::finish_backup(id.clone(), half),
        Err(Problem::NoBackup)
    );
    dart::finish_backup(id.clone(), file).unwrap();
    assert!(safety().backup_ms.is_some());
    assert_eq!(safety().missing, Some(0));
    dart::trash_entry(id.clone(), entry.clone()).unwrap();
    assert!(entries()[0].in_trash);
    assert_eq!(now().err(), Some(Problem::NotFound));
    dart::put_back_entry(id.clone(), entry.clone()).unwrap();
    assert!(!entries()[0].in_trash);
    dart::trash_entry(id.clone(), entry.clone()).unwrap();
    dart::erase_entry(id.clone(), entry.clone()).unwrap();
    assert!(entries().is_empty());
}
