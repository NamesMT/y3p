use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs, process, thread};

use base64ct::{Base64, Encoding};
use serde_json::Value;
use y3p_client::System;
use y3p_core::Env;

use crate::dart::entries::{FormField, Outcome};
use crate::{Problem, dart, kotlin, locking, state};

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

    assert!(dart::vaults().unwrap().is_empty());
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
    dart::keys::unlock(id.clone(), password.clone()).unwrap();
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
    let entries = dart::entries::entries(id.clone()).unwrap();
    let with_code = entries
        .iter()
        .find(|entry| entry.has_code && !entry.is_locked && !entry.in_trash)
        .unwrap();
    let code = dart::entries::code(id.clone(), with_code.id.clone()).unwrap();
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
    let wrong = dart::keys::unlock(id.clone(), "another one".to_owned());
    assert_eq!(wrong, Err(Problem::WrongCredential));
    assert_eq!(changed(), 0);

    // Locking does not wait for the hashing, and wins.
    let unlocking = {
        let (id, password) = (id.clone(), password.clone());
        thread::spawn(move || dart::keys::unlock(id, password))
    };
    while !unlocking.is_finished() {
        dart::lock();
        thread::yield_now();
    }
    assert_eq!(unlocking.join().unwrap(), Err(Problem::NotOpen));
    changed();

    dart::keys::unlock(id.clone(), password.clone()).unwrap();
    assert_eq!(changed(), 1);
    assert!(kotlin::is_open());
    dart::lock();
    assert_eq!(
        dart::entries::entries(id.clone()).err(),
        Some(Problem::NotOpen)
    );

    // After a panic, everything is locked and works.
    dart::keys::unlock(id.clone(), password.clone()).unwrap();
    changed();
    let panicked = std::panic::catch_unwind(|| {
        state::read::<()>(state::vault_id(&id).unwrap(), |_, _| panic!("on purpose"))
    });
    assert!(panicked.is_err());
    assert_eq!(changed(), 1);
    assert!(!kotlin::is_open());
    dart::keys::unlock(id, password.clone()).unwrap();
    a_new_vault_gets_a_kit_an_entry_and_a_backup();
    a_vault_locks_by_itself_and_opens_in_each_way();
    fs::remove_dir_all(&folder).unwrap();
}

fn a_new_vault_gets_a_kit_an_entry_and_a_backup() {
    let password = dart::keys::random_words(5).unwrap();
    let id = dart::keys::create("Home".to_owned(), "Phone".to_owned(), password.clone()).unwrap();
    let safety = || dart::safety(id.clone()).unwrap();
    assert_eq!(safety().vault_name, "Home");
    assert!(safety().kit.is_none());
    let kit = |password: &str| dart::keys::make_kit(id.clone(), password.to_owned(), false);
    assert_eq!(kit("another one").err(), Some(Problem::WrongCredential));
    let kit = kit(&password).unwrap();
    assert_eq!(kit.code.split('-').count(), 6);
    assert_eq!(kit.squares.len(), usize::try_from(kit.size.pow(2)).unwrap());
    assert!(!safety().has_kit);
    dart::keys::confirm_kit(id.clone(), kit.id).unwrap();
    assert!(safety().has_kit);

    let drafts = || dart::entries::drafts(id.clone()).unwrap();
    let keep = |draft, form| dart::entries::keep_form(id.clone(), draft, form).unwrap();
    let save = |draft: &str| dart::entries::save_form(id.clone(), draft.to_owned(), None);
    let mut form = dart::entries::new_form(dart::entries::Kind::Password).unwrap();
    form.values.name = "Forum".to_owned();
    form.values.secret = Some("one".to_owned());
    form.values.recovery_codes = Some("aaaa\nbbbb".to_owned());
    let draft = keep(None, form);
    assert_eq!(drafts()[0].name, "Forum");
    assert_eq!(kotlin::draft_password(&id, &draft).unwrap(), "one");
    let saved = dart::entries::draft_form(id.clone(), draft.clone()).unwrap();
    assert!(saved.is_copied);
    assert_eq!(keep(Some(draft.clone()), saved.form), draft);
    assert!(matches!(save(&draft).unwrap().outcome, Outcome::Saved));
    assert_eq!(save(&draft).err(), Some(Problem::NoDraft));
    assert!(drafts().is_empty());

    let entries = || dart::entries::entries(id.clone()).unwrap();
    assert_eq!(entries().len(), 1);
    assert_eq!(entries()[0].changed_on.as_deref(), Some("Phone"));
    let entry = entries()[0].id.clone();
    let now = || dart::entries::entry_form(id.clone(), entry.clone());
    let edit = |account: &str| {
        let mut form = now().unwrap();
        form.values.account = account.to_owned();
        keep(None, form)
    };
    let (first, second) = (edit("alex"), edit("root"));
    save(&first).unwrap();
    let answer = save(&second).unwrap();
    assert!(matches!(answer.outcome, Outcome::Changed));
    assert!(matches!(answer.fields[..], [FormField::Account]));
    assert_eq!(answer.theirs.unwrap().account, "alex");
    keep(Some(second.clone()), answer.form.unwrap());
    save(&second).unwrap();
    assert_eq!(entries()[0].account.as_deref(), Some("root"));

    let copied = kotlin::secret(&id, &entry, kotlin::Secret::Password);
    assert_eq!(copied.unwrap(), "one");
    let history = || {
        dart::entries::versions(
            id.clone(),
            entry.clone(),
            dart::entries::VersionField::Password,
        )
        .unwrap()
        .into_iter()
        .map(|item| item.id)
        .collect::<Vec<_>>()
    };
    let before = history();
    let mut changed = now().unwrap();
    changed.values.secret = Some("two".to_owned());
    save(&keep(None, changed)).unwrap();
    let after = history();
    assert!(after.len() > before.len());
    let clear = |seen| {
        dart::entries::change_versions(
            id.clone(),
            entry.clone(),
            dart::entries::VersionField::Password,
            seen,
            None,
        )
    };
    assert_eq!(clear(before), Err(Problem::NotFound));
    assert_eq!(history(), after);
    clear(after).unwrap();
    assert_eq!(history().len(), 1);
    assert_eq!(
        kotlin::secret(&id, &entry, kotlin::Secret::Password).unwrap(),
        "two"
    );

    let codes = || dart::entries::recovery_codes(id.clone(), entry.clone()).unwrap();
    let code = codes()[1].id.clone();
    dart::entries::mark_recovery_code(id.clone(), entry.clone(), code.clone(), true).unwrap();
    assert!(codes()[1].used);
    assert_eq!(kotlin::recovery_code(&id, &entry, &code).unwrap(), "bbbb");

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
    dart::entries::trash_entry(id.clone(), entry.clone()).unwrap();
    assert!(entries()[0].in_trash);
    assert_eq!(now().err(), Some(Problem::NotFound));
    dart::entries::put_back_entry(id.clone(), entry.clone()).unwrap();
    assert!(!entries()[0].in_trash);
    dart::entries::trash_entry(id.clone(), entry.clone()).unwrap();
    dart::entries::erase_entry(id.clone(), entry.clone()).unwrap();
    assert!(entries().is_empty());
}

fn a_vault_locks_by_itself_and_opens_in_each_way() {
    let first = "invented words for a test".to_owned();
    let id = dart::keys::create("Work".to_owned(), "Phone".to_owned(), first.clone()).unwrap();
    let kit = dart::keys::make_kit(id.clone(), first.clone(), false).unwrap();
    let here = || {
        let all = dart::vaults().unwrap();
        all.into_iter().find(|vault| vault.id == id).unwrap()
    };
    let wrong = Err(Problem::WrongCredential);

    // Nobody can read it any more, and the thread locks it too.
    locking::forget_use();
    dart::touch();
    assert_eq!(
        dart::entries::entries(id.clone()).err(),
        Some(Problem::NotOpen)
    );
    dart::keys::unlock(id.clone(), first.clone()).unwrap();
    locking::forget_use();
    dart::settings::change_settings(dart::settings::settings().unwrap()).unwrap();
    assert!(!here().is_open);

    kotlin::screen_off();
    dart::keys::unlock(id.clone(), first.clone()).unwrap();
    let mut settings = dart::settings::settings().unwrap();
    settings.lock_with_screen = false;
    dart::settings::change_settings(settings.clone()).unwrap();
    kotlin::screen_off();
    assert!(here().is_open);
    settings.lock_with_screen = true;
    dart::settings::change_settings(settings).unwrap();
    kotlin::screen_off();
    assert!(!here().is_open);
    assert_eq!(here().name, None);
    let listed = || {
        kotlin::vaults()
            .unwrap()
            .into_iter()
            .find(|place| place.id == id)
            .unwrap()
    };
    assert_eq!(listed().name, None);
    assert_eq!(listed().number, here().number);

    // The kit, for who forgot the password.
    let second = "other invented words".to_owned();
    dart::keys::unlock_with_kit(id.clone(), kit.code.clone(), String::new()).unwrap();
    dart::keys::set_password(id.clone(), kit.code, second.clone()).unwrap();
    dart::keys::show_name(id.clone(), true).unwrap();
    dart::keys::rename_vault(id.clone(), "Office".to_owned()).unwrap();
    dart::lock();
    assert_eq!(here().name.as_deref(), Some("Office"));
    assert_eq!(listed().name.as_deref(), Some("Office"));

    // Each wrong one counts, and from the fifth on the next has to wait, also a right one.
    for _ in 0..5 {
        assert_eq!(dart::keys::unlock(id.clone(), first.clone()), wrong);
    }
    // The wait starts with the failed try, even if neither screen asks for a countdown.
    thread::sleep(std::time::Duration::from_millis(100));
    let too_soon = dart::keys::unlock(id.clone(), second.clone());
    assert_eq!(too_soon, Err(Problem::TooSoon));
    let wait = dart::keys::wait_ms(id.clone()).unwrap();
    assert!((1..=1950).contains(&wait));
    thread::sleep(std::time::Duration::from_millis(
        wait.unsigned_abs().saturating_add(10),
    ));
    dart::keys::unlock(id.clone(), second.clone()).unwrap();
    assert_eq!(dart::keys::wait_ms(id.clone()), Ok(0));

    assert_eq!(dart::keys::start_fingerprint(id.clone(), first), wrong);
    dart::keys::start_fingerprint(id.clone(), second.clone()).unwrap();
    kotlin::cancel_fingerprint();
    assert_eq!(kotlin::finger_secret().err(), Some(Problem::NotOpen));
    dart::keys::start_fingerprint(id.clone(), second.clone()).unwrap();
    let secret = kotlin::finger_secret().unwrap();
    kotlin::finish_fingerprint(b"sealed".to_vec()).unwrap();
    dart::lock();
    let prompt = kotlin::fingerprint(&id).unwrap().unwrap();
    assert_eq!(prompt.sealed, b"sealed");
    kotlin::lock();
    assert_eq!(
        kotlin::unlock_with_fingerprint(&id, secret.clone(), prompt.locks),
        Err(Problem::NotOpen)
    );
    assert!(!here().is_open);
    let retry = kotlin::fingerprint(&id).unwrap().unwrap();
    assert_eq!(
        kotlin::unlock_with_fingerprint(&id, vec![0; 64], retry.locks),
        wrong
    );
    kotlin::unlock_with_fingerprint(&id, secret, retry.locks).unwrap();
    dart::keys::change_password(id.clone(), second, "a third one for it".to_owned()).unwrap();
    assert!(!here().has_fingerprint);

    dart::keys::remove_vault(id.clone()).unwrap();
    assert!(here().removed_ms.is_some());
    dart::keys::erase_vault(id.clone()).unwrap();
    assert!(dart::vaults().unwrap().iter().all(|vault| vault.id != id));
}
