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
    autofill_subdomains_save_and_passkeys();
    recovery_after_damage(&folder);
    sync_and_fresh_copy();
    security_regressions();
    state::stop();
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
    dart::keys::confirm_kit(id.clone(), kit.id.clone()).unwrap();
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
    dart::finish_backup(id.clone(), file.clone()).unwrap();
    assert!(safety().backup_ms.is_some());
    let lacks = safety().lacks.unwrap();
    assert_eq!((lacks.entries, lacks.others), (0, 0));
    use dart::safety::{self as recovery, BackupPlace, FieldKind, Pick};
    assert!(matches!(
        recovery::backup_of(file.clone()).unwrap().place,
        BackupPlace::Here
    ));
    let mut rename = now().unwrap();
    rename.values.name = "Renamed".to_owned();
    rename.values.secret = Some("three".to_owned());
    save(&keep(None, rename)).unwrap();
    assert_eq!(safety().lacks.unwrap().names, ["Renamed"]);
    let compared = recovery::compare_backup(id.clone(), file, None).unwrap();
    let fields = &compared.differences[0].fields;
    let field = fields
        .iter()
        .position(|field| field.field == FieldKind::Password)
        .unwrap();
    let field = i64::try_from(field).unwrap();
    assert_eq!(
        recovery::reveal_difference(entry.clone(), field, true)
            .unwrap()
            .text,
        "two"
    );
    let picks = || {
        vec![Pick {
            entry: entry.clone(),
            fields: Some(vec![field]),
        }]
    };
    recovery::bring_back(picks()).unwrap();
    assert_eq!(now().unwrap().values.name, "Renamed");
    assert_eq!(
        kotlin::secret(&id, &entry, kotlin::Secret::Password).unwrap(),
        "two"
    );
    assert_eq!(recovery::bring_back(picks()), Err(Problem::Changed));
    recovery::close_comparison();
    assert_eq!(recovery::bring_back(picks()), Err(Problem::NotOpen));
    let next = dart::keys::make_kit(id.clone(), password.clone(), false).unwrap();
    assert_eq!(safety().old_kit.unwrap().id, kit.id);
    assert!(!safety().has_kit);
    recovery::confirm_access(id.clone(), Some(next.code), String::new()).unwrap();
    assert!(safety().old_kit.is_none());
    assert!(safety().has_kit);
    dart::entries::trash_entry(id.clone(), entry.clone()).unwrap();
    assert!(entries()[0].in_trash);
    assert_eq!(now().err(), Some(Problem::NotFound));
    dart::entries::put_back_entry(id.clone(), entry.clone()).unwrap();
    assert!(!entries()[0].in_trash);
    dart::entries::trash_entry(id.clone(), entry.clone()).unwrap();
    dart::entries::erase_entry(id.clone(), entry.clone()).unwrap();
    assert!(entries().is_empty());

    use dart::transfer::{ExportKind, begin_transfer, prepare_export, review_import, save_import};
    // A single scan has a draft before the page receives its id.
    let scan = begin_transfer(id.clone(), false).unwrap();
    let one = y3p_import::Answer::of_text(b"otpauth://totp/Forum?secret=GEZDGNBV").write();
    assert_eq!(
        kotlin::take_answer(scan, "links", one.to_vec(), false, false, false).unwrap(),
        "Form"
    );
    let draft = review_import(scan).unwrap().draft.unwrap();
    dart::transfer::end_transfer(scan).unwrap();
    let saved = dart::entries::draft_form(id.clone(), draft.clone()).unwrap();
    assert_eq!(saved.form.values.secret.as_deref(), Some("GEZDGNBV"));
    dart::entries::drop_draft(id.clone(), draft).unwrap();

    let token = begin_transfer(id.clone(), false).unwrap();
    let links = b"otpauth://totp/One?secret=GEZDGNBV\notpauth://totp/Two?secret=GEZDGNBW";
    let answer = y3p_import::Answer::of_text(links).write();
    assert_eq!(
        kotlin::take_answer(token, "links", answer.to_vec(), false, false, false).unwrap(),
        "List"
    );
    let review = review_import(token).unwrap();
    assert_eq!(review.rows.len(), 2);
    assert_eq!(save_import(token, vec![1]).unwrap(), 1);
    assert_eq!(entries()[0].name, "Two");
    let export = begin_transfer(id.clone(), false).unwrap();
    assert_eq!(review_import(token).err(), Some(Problem::NotOpen));
    let summary = prepare_export(export, password.clone(), ExportKind::Links).unwrap();
    assert_eq!(summary.codes, 1);
    let bytes = kotlin::take_plain(export).unwrap();
    assert!(std::str::from_utf8(&bytes).unwrap().contains("Two"));
    assert_eq!(kotlin::take_plain(export), Err(Problem::NotFound));
    prepare_export(export, password, ExportKind::Json).unwrap();
    dart::lock();
    assert_eq!(kotlin::take_plain(export), Err(Problem::NotOpen));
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

fn recovery_after_damage(folder: &std::path::Path) {
    use dart::safety as recovery;

    let password = "invented words for recovery".to_owned();
    let id = dart::keys::create("Spare".into(), "Phone".into(), password.clone()).unwrap();
    state::stop();
    fs::write(folder.join("vaults.db"), b"damaged").unwrap();
    dart::start(folder.to_str().unwrap().to_owned()).unwrap();
    assert_eq!(dart::vaults().err(), Some(Problem::DamagedDatabase));
    let report = recovery::damage().unwrap();
    assert!(!report.is_list_whole);
    assert!(report.vaults.iter().any(|found| found.saved_ms.is_some()));
    recovery::replace_database().unwrap();
    assert_eq!(recovery::replace_database(), Err(Problem::HasDatabase));
    assert!(!recovery::damaged_files().unwrap().is_empty());
    let here = || {
        dart::vaults()
            .unwrap()
            .into_iter()
            .find(|found| found.id == id)
            .unwrap()
    };
    assert!(here().two.is_some());
    let open = || recovery::open_states(id.clone(), None, password.clone()).unwrap();
    open();
    assert!(
        recovery::states(id.clone())
            .unwrap()
            .unwrap()
            .copy
            .is_some()
    );
    dart::lock();
    assert!(recovery::states(id.clone()).unwrap().is_none());
    assert_eq!(
        recovery::take_state(id.clone(), true),
        Err(Problem::NotOpen)
    );
    open();
    recovery::take_state(id.clone(), true).unwrap();
    assert!(here().is_open);
    assert!(here().two.is_none());

    // The database goes back, but the second copy has an extra entry.
    state::stop();
    let path = folder.join("vaults.db");
    let earlier = fs::read(&path).unwrap();
    let start = || dart::start(folder.to_str().unwrap().to_owned()).unwrap();
    start();
    dart::keys::unlock(id.clone(), password.clone()).unwrap();
    let mut form = dart::entries::new_form(dart::entries::Kind::Password).unwrap();
    form.values.name = "Travel".to_owned();
    form.values.secret = Some("sample".to_owned());
    let draft = dart::entries::keep_form(id.clone(), None, form).unwrap();
    dart::entries::save_form(id.clone(), draft, None).unwrap();
    state::stop();
    fs::write(path, earlier).unwrap();
    start();
    assert!(here().two.unwrap().here_ms.is_some());
    open();
    let both = recovery::states(id.clone()).unwrap().unwrap();
    assert_eq!(both.here.unwrap().passwords, 0);
    assert_eq!(both.copy.unwrap().only_here, ["Travel"]);
    recovery::take_state(id.clone(), false).unwrap();
    assert!(dart::entries::entries(id.clone()).unwrap().is_empty());
    let copies = recovery::earlier_copies(id.clone()).unwrap();
    assert!(
        copies
            .iter()
            .any(|copy| matches!(copy.before, Some(recovery::CopyReason::Damage)))
    );
}

fn autofill_subdomains_save_and_passkeys() {
    use base64ct::Base64UrlUnpadded;
    use serde_json::json;

    dart::lock();
    let pw = dart::keys::random_words(5).unwrap();
    let v1 = dart::keys::create("Alpha".to_owned(), "Phone".to_owned(), pw.clone()).unwrap();

    // 1. Subdomain matching with Public Suffix List
    assert!(dart::entries::can_cover_subdomains(
        "https://example.com".to_owned()
    ));
    assert!(!dart::entries::can_cover_subdomains(
        "https://github.io".to_owned()
    ));
    assert_eq!(
        dart::entries::website_address("Example.com/login".to_owned()).as_deref(),
        Some("https://example.com")
    );
    let mut form = dart::entries::new_form(dart::entries::Kind::Password).unwrap();
    form.values.name = "Example".to_owned();
    form.values.account = "alex".to_owned();
    form.values.secret = Some("first-pw".to_owned());
    form.values.websites = vec![
        dart::entries::Website {
            address: "https://example.com".to_owned(),
            subdomains: true,
        },
        dart::entries::Website {
            address: "https://github.io".to_owned(),
            subdomains: true,
        },
    ];
    let draft = dart::entries::keep_form(v1.clone(), None, form).unwrap();
    dart::entries::save_form(v1.clone(), draft, None).unwrap();
    assert_eq!(
        kotlin::logins("https://login.example.com").unwrap().len(),
        1
    );
    assert!(kotlin::logins("https://evil.github.io").unwrap().is_empty());

    // 2. Save-login flow (AlreadySaved, direct save when 1 vault open, update, Ask when 2 open or locked)
    assert!(matches!(
        kotlin::prepare_save_login(
            "https://example.com",
            Some("alex".to_owned()),
            "first-pw".to_owned()
        )
        .unwrap(),
        kotlin::SavePlan::AlreadySaved
    ));
    assert!(matches!(
        kotlin::prepare_save_login(
            "https://new.example",
            Some("sam".to_owned()),
            "saved-direct".to_owned()
        )
        .unwrap(),
        kotlin::SavePlan::Saved
    ));
    assert_eq!(kotlin::logins("https://new.example").unwrap().len(), 1);
    // Update existing account password asks for confirmation before overwriting
    let kotlin::SavePlan::Ask { token: update_tok } = kotlin::prepare_save_login(
        "https://example.com",
        Some(" ALEX ".to_owned()),
        "second-pw".to_owned(),
    )
    .unwrap() else {
        panic!("expected Ask before updating existing login");
    };
    let preview = kotlin::preview_save_login(update_tok, Some(v1.clone())).unwrap();
    assert!(preview.is_update);
    assert_eq!(preview.entry_name.as_deref(), Some("Example"));
    kotlin::commit_save_login(update_tok, &v1).unwrap();
    let ex_entry = kotlin::logins("https://example.com")
        .unwrap()
        .remove(0)
        .entry;
    assert_eq!(
        kotlin::secret(&v1, &ex_entry, kotlin::Secret::Password).unwrap(),
        "second-pw"
    );

    // Cancel path + locked path
    dart::lock();
    let kotlin::SavePlan::Ask { token: cancel_tok } = kotlin::prepare_save_login(
        "https://cancel.example",
        Some("u".to_owned()),
        "pw".to_owned(),
    )
    .unwrap() else {
        panic!("expected Ask while locked");
    };
    assert_eq!(
        kotlin::preview_save_login(cancel_tok, None).unwrap().origin,
        "https://cancel.example"
    );
    kotlin::cancel_save_login(cancel_tok);
    assert_eq!(
        kotlin::preview_save_login(cancel_tok, None).err(),
        Some(Problem::NotFound)
    );

    // Ask while locked -> unlock -> commit
    let kotlin::SavePlan::Ask { token: save_tok } = kotlin::prepare_save_login(
        "https://after-lock.example",
        Some("u".to_owned()),
        "after-pw".to_owned(),
    )
    .unwrap() else {
        panic!("expected Ask while locked");
    };
    dart::keys::unlock(v1.clone(), pw.clone()).unwrap();
    kotlin::commit_save_login(save_tok, &v1).unwrap();
    assert_eq!(
        kotlin::logins("https://after-lock.example").unwrap().len(),
        1
    );

    // Ask while locked -> unlock -> commit is a no-op if already saved
    dart::lock();
    let kotlin::SavePlan::Ask { token: dup_tok } = kotlin::prepare_save_login(
        "https://after-lock.example",
        Some("u".to_owned()),
        "after-pw".to_owned(),
    )
    .unwrap() else {
        panic!("expected Ask while locked for duplicate login");
    };
    dart::keys::unlock(v1.clone(), pw.clone()).unwrap();
    kotlin::commit_save_login(dup_tok, &v1).unwrap();
    assert_eq!(
        kotlin::logins("https://after-lock.example").unwrap().len(),
        1
    );
    assert_eq!(
        kotlin::preview_save_login(dup_tok, None).err(),
        Some(Problem::NotFound)
    );

    // Two open vaults -> Ask -> commit to v2
    let v2 = dart::keys::create("Beta".to_owned(), "Phone".to_owned(), pw.clone()).unwrap();
    let kotlin::SavePlan::Ask { token: two_tok } = kotlin::prepare_save_login(
        "https://two.example",
        Some("u2".to_owned()),
        "pw2".to_owned(),
    )
    .unwrap() else {
        panic!("expected Ask with two writable open vaults");
    };
    assert_eq!(
        kotlin::preview_save_login(two_tok, Some(v2.clone()))
            .unwrap()
            .account
            .as_deref(),
        Some("u2")
    );
    kotlin::commit_save_login(two_tok, &v2).unwrap();
    assert!(
        kotlin::logins("https://two.example")
            .unwrap()
            .iter()
            .all(|login| login.vault == v2)
    );

    // 3. Credential Manager passkeys (browser with hash, browser without hash, native app DAL, PRF, exclude, extra lock)
    let b64 = |bytes: &[u8]| Base64UrlUnpadded::encode_string(bytes);
    let create_req = json!({
        "challenge": b64(b"create-challenge"),
        "rp": { "id": "example.com", "name": "Example" },
        "user": { "id": b64(b"user-1"), "name": "alex", "displayName": "Alex" },
        "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
        "extensions": {
            "credProps": true,
            "prf": { "eval": { "first": b64(b"prf-1") } }
        }
    })
    .to_string();
    let browser_hash = kotlin::PasskeyCaller::Browser {
        origin: "https://login.example.com/".to_owned(),
        client_data_hash: Some(vec![7u8; 32]),
    };
    let created: Value = serde_json::from_str(
        &kotlin::create_passkey(&v1, &create_req, browser_hash, None, None, None).unwrap(),
    )
    .unwrap();
    assert_eq!(created["response"]["clientDataJSON"], "");
    assert_eq!(created["clientExtensionResults"]["credProps"]["rk"], true);
    assert!(
        created["clientExtensionResults"]["prf"]["results"]["first"]
            .as_str()
            .is_some()
    );
    let cred_id = created["id"].as_str().unwrap().to_owned();

    // Preview detects existing account & excludeCredentials
    let no_prf_req = json!({
        "challenge": b64(b"create-no-prf"),
        "rp": { "id": "noprof.example", "name": "NoPrf" },
        "user": { "id": b64(b"user-2"), "name": "sam", "displayName": "Sam" },
        "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
    })
    .to_string();
    let no_prf_created: Value = serde_json::from_str(
        &kotlin::create_passkey(
            &v1,
            &no_prf_req,
            kotlin::PasskeyCaller::Browser {
                origin: "https://noprof.example/".to_owned(),
                client_data_hash: None,
            },
            None,
            None,
            None,
        )
        .unwrap(),
    )
    .unwrap();
    assert!(
        no_prf_created["clientExtensionResults"]
            .get("prf")
            .is_none()
    );

    let excl_req = json!({
        "challenge": b64(b"create-2"),
        "rp": { "id": "example.com", "name": "Example" },
        "user": { "id": b64(b"user-1"), "name": "alex", "displayName": "Alex" },
        "excludeCredentials": [{ "type": "public-key", "id": cred_id }],
    })
    .to_string();
    let preview =
        kotlin::preview_create_passkey(&v1, &excl_req, Some("https://example.com/".to_owned()))
            .unwrap();
    assert!(preview.already_excluded);
    assert!(preview.existing_name.is_some());
    assert_eq!(
        kotlin::create_passkey(
            &v1,
            &excl_req,
            kotlin::PasskeyCaller::Browser {
                origin: "https://example.com/".to_owned(),
                client_data_hash: None,
            },
            None,
            None,
            None,
        )
        .err(),
        Some(Problem::AlreadyExists)
    );

    // Get with allowCredentials & sign in from linked native app
    let get_req = json!({
        "challenge": b64(b"get-challenge"),
        "rpId": "example.com",
        "allowCredentials": [{ "type": "public-key", "id": cred_id }],
        "extensions": { "prf": { "eval": { "first": b64(b"prf-1") } } }
    })
    .to_string();
    let found = kotlin::passkeys_for_get(&get_req, None).unwrap();
    assert_eq!(found.len(), 1);
    let pk_entry = found[0].entry.clone();
    assert_eq!(
        dart::entries::entries(v1.clone())
            .unwrap()
            .iter()
            .find(|item| item.id == pk_entry)
            .unwrap()
            .site_passkey
            .as_ref()
            .unwrap()
            .rp_id,
        "example.com"
    );

    let bad_allow_req = json!({
        "challenge": b64(b"get-bad-allow"),
        "rpId": "example.com",
        "allowCredentials": [{ "type": "public-key", "id": b64(b"other-cred-id") }],
    })
    .to_string();
    assert_eq!(
        kotlin::sign_in_passkey(
            &v1,
            &pk_entry,
            &bad_allow_req,
            kotlin::PasskeyCaller::Browser {
                origin: "https://login.example.com/".to_owned(),
                client_data_hash: None,
            },
            None,
            None,
            None,
        )
        .err(),
        Some(Problem::NotFound)
    );

    let cert = vec![2u8; 32];
    let bad_links = json!([]).to_string().into_bytes();
    assert_eq!(
        kotlin::sign_in_passkey(
            &v1,
            &pk_entry,
            &get_req,
            kotlin::PasskeyCaller::App {
                package: "com.example.app".to_owned(),
                certificate: cert.clone(),
                certificates: vec![cert.clone()],
                asset_links: bad_links,
            },
            None,
            None,
            None,
        )
        .err(),
        Some(Problem::InvalidValue)
    );
    let good_links = json!([{
        "relation": ["delegate_permission/common.get_login_creds"],
        "target": {
            "namespace": "android_app",
            "package_name": "com.example.app",
            "sha256_cert_fingerprints": ["02:".repeat(31) + "02"],
        },
    }])
    .to_string()
    .into_bytes();
    let signed: Value = serde_json::from_str(
        &kotlin::sign_in_passkey(
            &v1,
            &pk_entry,
            &get_req,
            kotlin::PasskeyCaller::App {
                package: "com.example.app".to_owned(),
                certificate: cert.clone(),
                certificates: vec![cert],
                asset_links: good_links,
            },
            None,
            None,
            None,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(signed["id"], cred_id);
    assert_eq!(
        signed["clientExtensionResults"]["prf"]["results"]["first"],
        created["clientExtensionResults"]["prf"]["results"]["first"]
    );

    // Extra lock on passkey entry denies signing without key, succeeds with password
    let lock_key = state::entry_key(
        state::vault_id(&v1).unwrap(),
        state::entry_id(&pk_entry).unwrap(),
        &pw,
    )
    .unwrap();
    state::change(state::vault_id(&v1).unwrap(), None, |vault, env| {
        vault.lock_entry(env, &lock_key)
    })
    .unwrap();
    let browser_no_hash = || kotlin::PasskeyCaller::Browser {
        origin: "https://login.example.com/".to_owned(),
        client_data_hash: None,
    };
    assert_eq!(
        kotlin::sign_in_passkey(
            &v1,
            &pk_entry,
            &get_req,
            browser_no_hash(),
            None,
            None,
            None
        )
        .err(),
        Some(Problem::Locked)
    );
    let signed_locked = kotlin::sign_in_passkey(
        &v1,
        &pk_entry,
        &get_req,
        browser_no_hash(),
        Some(pw.clone()),
        None,
        None,
    )
    .unwrap();
    let signed_locked: Value = serde_json::from_str(&signed_locked).unwrap();
    assert_eq!(signed_locked["id"], cred_id);
    assert!(
        signed_locked["response"]["clientDataJSON"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );
}

fn sync_and_fresh_copy() {
    use std::io::Read;
    use std::time::Duration;
    use y3p_server::{App as Served, Limits, Store as ServerStore, serve};
    use y3p_sync::{Http, NoAnswer, Request, Stop};

    struct TestHttp;
    impl Http for TestHttp {
        fn send(&self, request: &Request<'_>, stop: &Stop) -> Result<y3p_sync::Answer, NoAnswer> {
            if stop.is_stopped() {
                return Err(NoAnswer::Stopped);
            }
            let config = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .max_redirects(0)
                .max_redirects_will_error(false)
                .max_idle_connections(0)
                .timeout_global(Some(Duration::from_secs(30)));
            let agent = config.build().new_agent();
            let mut req = ureq::http::Request::builder()
                .method(request.method)
                .uri(request.url);
            for (name, value) in &request.headers {
                req = req.header(*name, value.as_str());
            }
            let answered = if request.body.is_empty() && request.method == "GET" {
                agent.run(req.body(()).unwrap())
            } else {
                agent.run(req.body(request.body).unwrap())
            };
            let answer = answered.map_err(|error| match error {
                ureq::Error::Timeout(_) => NoAnswer::Slow,
                _ => NoAnswer::Offline,
            })?;
            let (parts, body) = answer.into_parts();
            let headers = parts
                .headers
                .iter()
                .map(|(name, value)| {
                    (
                        name.to_string(),
                        String::from_utf8_lossy(value.as_bytes()).into_owned(),
                    )
                })
                .collect();
            let mut bytes = Vec::new();
            let limit = u64::try_from(request.most).unwrap_or(u64::MAX);
            body.into_reader()
                .take(limit)
                .read_to_end(&mut bytes)
                .map_err(|_| NoAnswer::Offline)?;
            if stop.is_stopped() {
                return Err(NoAnswer::Stopped);
            }
            Ok(y3p_sync::Answer {
                status: parts.status.as_u16(),
                headers,
                body: bytes,
            })
        }
    }

    struct ResetHttp;
    impl Drop for ResetHttp {
        fn drop(&mut self) {
            crate::sync::set_test_http(None);
        }
    }

    crate::sync::set_test_http(Some(Arc::new(TestHttp)));
    let _reset = ResetHttp;

    let server_dir = env::temp_dir().join(format!("y3p-ffi-srv-{}", process::id()));
    let _ = fs::remove_dir_all(&server_dir);
    fs::create_dir(&server_dir).unwrap();
    struct RemoveDir(std::path::PathBuf);
    impl Drop for RemoveDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _rm = RemoveDir(server_dir.clone());

    let limits = Limits {
        requests: 100_000,
        joins: 100_000,
        strangers: 100_000,
        ..Limits::default()
    };
    let mut srv_store = ServerStore::open(
        &server_dir.join("y3p.sqlite"),
        Arc::new(y3p_server::System),
        limits,
    )
    .map_err(|_| "server store failed")
    .unwrap();
    let invite = srv_store.invite().map_err(|_| "invite failed").unwrap().0;
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (address, handle) = rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        let app = Arc::new(Served::new(srv_store, vec![]));
        let task = tokio::spawn(serve(listener, app, std::future::pending()));
        (addr, task)
    });
    struct AbortTask(tokio::task::JoinHandle<()>);
    impl Drop for AbortTask {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let _abort = AbortTask(handle);

    let folder = env::temp_dir().join(format!("y3p-ffi-sync-{}", process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir(&folder).unwrap();
    let _rm_db = RemoveDir(folder.clone());
    state::stop();
    dart::start(folder.to_str().unwrap().to_owned()).unwrap();

    let pw = "a long invented sync password".to_owned();
    let v1 = dart::keys::create("SyncTest".to_owned(), "Laptop".to_owned(), pw.clone()).unwrap();
    let mut form = dart::entries::new_form(dart::entries::Kind::Password).unwrap();
    form.values.name = "Synced Site".to_owned();
    form.values.secret = Some("old-secret".to_owned());
    let draft = dart::entries::keep_form(v1.clone(), None, form).unwrap();
    dart::entries::save_form(v1.clone(), draft, None).unwrap();

    assert!(dart::sync::sync_view(v1.clone()).unwrap().is_none());
    assert!(dart::sync::is_valid_sync_address(address.clone()));
    assert!(
        dart::sync::s3_setting_problem(dart::sync::S3Config {
            address: "http://not-valid".to_owned(),
            region: String::new(),
            bucket: String::new(),
            folder: String::new(),
            key_id: String::new(),
            secret: String::new(),
            path_style: false,
        })
        .is_some()
    );

    let pw_auth = |password: &str| dart::sync::SyncAuth {
        password: password.to_owned(),
        kit: None,
    };
    let connected = dart::sync::connect_sync(
        v1.clone(),
        dart::sync::SyncPlaceInput {
            kind: dart::sync::SyncPlaceKind::Server,
            address: Some(address.clone()),
            invite: Some(invite),
            other_vault: None,
            s3: None,
        },
        pw_auth(&pw),
    )
    .unwrap();
    assert_eq!(connected.kind, dart::sync::SyncOutcomeKind::Synced);

    dart::sync::rename_this_device(v1.clone(), "Pixel".to_owned()).unwrap();
    let synced = dart::sync::sync_now(v1.clone()).unwrap();
    assert_eq!(synced.kind, dart::sync::SyncOutcomeKind::Synced);
    let view = dart::sync::sync_view(v1.clone()).unwrap().unwrap();
    assert_eq!(view.kind, dart::sync::SyncStorageKind::Server);
    assert_eq!(view.this_device_name, "Pixel");

    let devices = dart::sync::sync_devices(v1.clone())
        .unwrap()
        .devices
        .expect("expected device list");
    assert_eq!(devices.len(), 1);
    assert!(devices[0].is_this);

    let pairing = dart::sync::make_pairing_code(v1.clone(), pw_auth(&pw))
        .unwrap()
        .code
        .expect("expected pairing code");

    // Lock clears pending join handles cleanly.
    let preview_dropped = dart::sync::start_join(dart::sync::JoinInput {
        kind: dart::sync::JoinKind::Pairing,
        code: Some(pairing.code.clone()),
        password: Some(pairing.password.clone()),
        address: None,
        s3: None,
    })
    .unwrap();
    dart::lock();
    assert_eq!(
        dart::sync::finish_join(preview_dropped.token, pw_auth(&pw), "Phone".to_owned()).err(),
        Some(Problem::NotFound)
    );

    // Erase local vault, then rejoin from server using pairing code.
    dart::keys::remove_vault(v1.clone()).unwrap();
    dart::keys::erase_vault(v1.clone()).unwrap();
    let preview = dart::sync::start_join(dart::sync::JoinInput {
        kind: dart::sync::JoinKind::Pairing,
        code: Some(pairing.code),
        password: Some(pairing.password),
        address: None,
        s3: None,
    })
    .unwrap();
    assert_eq!(preview.kind, dart::sync::SyncStorageKind::Server);
    let joined = dart::sync::finish_join(preview.token, pw_auth(&pw), "Phone".to_owned()).unwrap();
    let entries = dart::entries::entries(joined.clone()).unwrap();
    assert_eq!(entries.len(), 1);
    let synced_entry_id = entries[0].id.clone();

    // Add a second unlocked entry, lock the first entry, then copy to fresh vault.
    let mut second = dart::entries::new_form(dart::entries::Kind::Password).unwrap();
    second.values.name = "Plain Site".to_owned();
    second.values.secret = Some("plain-old".to_owned());
    let d2 = dart::entries::keep_form(joined.clone(), None, second).unwrap();
    dart::entries::save_form(joined.clone(), d2, None).unwrap();
    let plain_entry_id = dart::entries::entries(joined.clone())
        .unwrap()
        .into_iter()
        .find(|item| item.name == "Plain Site")
        .unwrap()
        .id;

    let entry_key = state::entry_key(
        state::vault_id(&joined).unwrap(),
        state::entry_id(&synced_entry_id).unwrap(),
        &pw,
    )
    .unwrap();
    state::change(state::vault_id(&joined).unwrap(), None, |vault, env| {
        vault.lock_entry(env, &entry_key)
    })
    .unwrap();

    // Missing old password fails with Locked.
    let new_pw = "a brand new fresh vault password".to_owned();
    assert_eq!(
        dart::fresh::copy_to_fresh_vault(
            joined.clone(),
            "Fresh".to_owned(),
            "Phone".to_owned(),
            None,
            new_pw.clone(),
        )
        .err(),
        Some(Problem::Locked)
    );
    let copied = dart::fresh::copy_to_fresh_vault(
        joined.clone(),
        "Fresh".to_owned(),
        "Phone".to_owned(),
        Some(pw),
        new_pw,
    )
    .unwrap();
    assert_eq!(copied.copied, 2);
    assert_eq!(copied.refused, 0);

    let guide = dart::fresh::fresh_guide(copied.new_vault.clone())
        .unwrap()
        .unwrap();
    assert_eq!(guide.total_count, 2);
    assert_eq!(guide.done_count, 0);
    assert_eq!(
        guide.from_storage,
        Some(dart::sync::SyncStorageKind::Server)
    );

    dart::fresh::tick_fresh(copied.new_vault.clone(), synced_entry_id.clone(), true).unwrap();
    assert_eq!(
        dart::fresh::fresh_guide(copied.new_vault.clone())
            .unwrap()
            .unwrap()
            .done_count,
        1
    );
    dart::fresh::tick_fresh(copied.new_vault.clone(), synced_entry_id, false).unwrap();

    // Updating a non-passkey entry's secret auto-ticks it in the fresh guide.
    let mut edit = dart::entries::entry_form(copied.new_vault.clone(), plain_entry_id).unwrap();
    edit.values.secret = Some("plain-new".to_owned());
    let ed = dart::entries::keep_form(copied.new_vault.clone(), None, edit).unwrap();
    dart::entries::save_form(copied.new_vault.clone(), ed, None).unwrap();
    assert_eq!(
        dart::fresh::fresh_guide(copied.new_vault.clone())
            .unwrap()
            .unwrap()
            .done_count,
        1
    );

    dart::fresh::end_fresh(copied.new_vault.clone()).unwrap();
    assert!(
        dart::fresh::fresh_guide(copied.new_vault.clone())
            .unwrap()
            .is_none()
    );
    dart::sync::disconnect_sync(joined).unwrap();
}

fn security_regressions() {
    use base64ct::{Base64UrlUnpadded, Encoding};
    use std::io::Read;
    use std::sync::Arc;
    use std::time::Duration;
    use y3p_server::{App as Served, Limits, Store as ServerStore, serve};
    use y3p_sync::{Http, NoAnswer, Request, Stop};

    struct RemoveDir(std::path::PathBuf);
    impl Drop for RemoveDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    // Spin up a local y3p-server for M5 (synced is_backed_up) and #4 (connect_again wrong pairing pw).
    let srv_dir = env::temp_dir().join(format!("y3p-ffi-regsrv-{}", process::id()));
    let _ = fs::remove_dir_all(&srv_dir);
    fs::create_dir(&srv_dir).unwrap();
    let _rm_srv = RemoveDir(srv_dir.clone());
    let limits = Limits {
        requests: 100_000,
        joins: 100_000,
        strangers: 100_000,
        ..Limits::default()
    };
    let mut srv_store = ServerStore::open(
        &srv_dir.join("y3p.sqlite"),
        Arc::new(y3p_server::System),
        limits,
    )
    .map_err(|_| "server store failed")
    .unwrap();
    let invite = srv_store.invite().map_err(|_| "invite failed").unwrap().0;
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (address, handle) = rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        let app = Arc::new(Served::new(srv_store, vec![]));
        let task = tokio::spawn(serve(listener, app, std::future::pending()));
        (addr, task)
    });
    struct AbortTask(tokio::task::JoinHandle<()>);
    impl Drop for AbortTask {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let _abort = AbortTask(handle);

    let folder = env::temp_dir().join(format!("y3p-ffi-reg-{}", process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir(&folder).unwrap();
    let _rm_db = RemoveDir(folder.clone());
    state::stop();
    dart::start(folder.to_str().unwrap().to_owned()).unwrap();

    struct RegHttp;
    impl Http for RegHttp {
        fn send(&self, request: &Request<'_>, stop: &Stop) -> Result<y3p_sync::Answer, NoAnswer> {
            if stop.is_stopped() {
                return Err(NoAnswer::Stopped);
            }
            let config = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .max_redirects(0)
                .max_redirects_will_error(false)
                .max_idle_connections(0)
                .timeout_global(Some(Duration::from_secs(30)));
            let agent = config.build().new_agent();
            let mut req = ureq::http::Request::builder()
                .method(request.method)
                .uri(request.url);
            for (name, value) in &request.headers {
                req = req.header(*name, value.as_str());
            }
            let answered = if request.body.is_empty() && request.method == "GET" {
                agent.run(req.body(()).unwrap())
            } else {
                agent.run(req.body(request.body).unwrap())
            };
            let answer = answered.map_err(|error| match error {
                ureq::Error::Timeout(_) => NoAnswer::Slow,
                _ => NoAnswer::Offline,
            })?;
            let (parts, body) = answer.into_parts();
            let headers = parts
                .headers
                .iter()
                .map(|(name, value)| {
                    (
                        name.to_string(),
                        String::from_utf8_lossy(value.as_bytes()).into_owned(),
                    )
                })
                .collect();
            let mut bytes = Vec::new();
            let limit = u64::try_from(request.most).unwrap_or(u64::MAX);
            body.into_reader()
                .take(limit)
                .read_to_end(&mut bytes)
                .map_err(|_| NoAnswer::Offline)?;
            if stop.is_stopped() {
                return Err(NoAnswer::Stopped);
            }
            Ok(y3p_sync::Answer {
                status: parts.status.as_u16(),
                headers,
                body: bytes,
            })
        }
    }
    struct ResetHttp;
    impl Drop for ResetHttp {
        fn drop(&mut self) {
            crate::sync::set_test_http(None);
        }
    }
    crate::sync::set_test_http(Some(Arc::new(RegHttp)));
    let _reset = ResetHttp;

    let pw = "a very strong regression password".to_owned();
    let v1 = dart::keys::create("VaultA".to_owned(), "Phone".to_owned(), pw.clone()).unwrap();
    let v1_id = state::vault_id(&v1).unwrap();
    let kit1 = dart::keys::make_kit(v1.clone(), pw.clone(), false).unwrap();
    dart::keys::confirm_kit(v1.clone(), kit1.id).unwrap();

    // extra-locked entry must NOT be duplicated as an unlocked entry on save.
    let mut locked_form = dart::entries::new_form(dart::entries::Kind::Password).unwrap();
    locked_form.values.name = "Bank".to_owned();
    locked_form.values.account = "alex".to_owned();
    locked_form.values.secret = Some("bank-secret".to_owned());
    locked_form.values.websites = vec![dart::entries::Website {
        address: "https://bank.example".to_owned(),
        subdomains: false,
    }];
    let ld = dart::entries::keep_form(v1.clone(), None, locked_form).unwrap();
    dart::entries::save_form(v1.clone(), ld, None).unwrap();
    let bank_id = dart::entries::entries(v1.clone()).unwrap()[0].id.clone();
    let bank_key = state::entry_key(v1_id, state::entry_id(&bank_id).unwrap(), &pw).unwrap();
    state::change(v1_id, None, |vault, env| vault.lock_entry(env, &bank_key)).unwrap();
    assert!(matches!(
        kotlin::prepare_save_login(
            "https://bank.example",
            Some("alex".to_owned()),
            "bank-secret".to_owned()
        )
        .unwrap(),
        kotlin::SavePlan::AlreadySaved
    ));
    assert_eq!(dart::entries::entries(v1.clone()).unwrap().len(), 1);

    // password-only change (account: None) on a site with 1 unlocked entry asks & updates.
    let mut shop_form = dart::entries::new_form(dart::entries::Kind::Password).unwrap();
    shop_form.values.name = "Shop".to_owned();
    shop_form.values.account = "alex".to_owned();
    shop_form.values.secret = Some("old-pw".to_owned());
    shop_form.values.websites = vec![dart::entries::Website {
        address: "https://shop.example".to_owned(),
        subdomains: false,
    }];
    let sd = dart::entries::keep_form(v1.clone(), None, shop_form).unwrap();
    dart::entries::save_form(v1.clone(), sd, None).unwrap();
    let plan =
        kotlin::prepare_save_login("https://shop.example", None, "new-pw".to_owned()).unwrap();
    let kotlin::SavePlan::Ask { token } = plan else {
        panic!("expected Ask for password-only update");
    };
    let preview = kotlin::preview_save_login(token, Some(v1.clone())).unwrap();
    assert!(preview.is_update);
    assert_eq!(preview.entry_name.as_deref(), Some("Shop"));
    kotlin::commit_save_login(token, &v1).unwrap();
    let shop_entries: Vec<_> = dart::entries::entries(v1.clone())
        .unwrap()
        .into_iter()
        .filter(|e| e.name == "Shop")
        .collect();
    assert_eq!(shop_entries.len(), 1);
    assert_eq!(
        dart::entries::entry_secret(
            v1.clone(),
            shop_entries[0].id.clone(),
            dart::entries::FormField::Secret
        )
        .unwrap(),
        "new-pw"
    );

    // PendingSave captured while open is dropped on lock(); captured while locked survives lock().
    let open_plan = kotlin::prepare_save_login(
        "https://open.example",
        Some("alex".to_owned()),
        "open-pw".to_owned(),
    )
    .unwrap();
    assert!(matches!(open_plan, kotlin::SavePlan::Saved));
    let v2 = dart::keys::create("VaultB".to_owned(), "Phone".to_owned(), pw.clone()).unwrap();
    let kotlin::SavePlan::Ask { token: open_token } = kotlin::prepare_save_login(
        "https://askopen.example",
        Some("alex".to_owned()),
        "pw".to_owned(),
    )
    .unwrap() else {
        panic!("expected Ask with two open vaults");
    };
    kotlin::lock();
    assert_eq!(
        kotlin::preview_save_login(open_token, None).err(),
        Some(Problem::NotFound)
    );
    let kotlin::SavePlan::Ask {
        token: locked_token,
    } = kotlin::prepare_save_login(
        "https://locked.example",
        Some("alex".to_owned()),
        "pw".to_owned(),
    )
    .unwrap()
    else {
        panic!("expected Ask while locked");
    };
    kotlin::lock();
    assert_eq!(
        kotlin::preview_save_login(locked_token, None)
            .unwrap()
            .origin,
        "https://locked.example"
    );
    kotlin::cancel_save_login(locked_token);

    // Re-open both vaults for M6 (cross-vault excludeCredentials).
    dart::keys::unlock(v1.clone(), pw.clone()).unwrap();
    dart::keys::unlock(v2.clone(), pw.clone()).unwrap();
    let create_req = format!(
        r#"{{"rp":{{"id":"pk.example","name":"PK"}},"user":{{"id":"{}","name":"alex","displayName":"Alex"}},"challenge":"{}","pubKeyCredParams":[{{"type":"public-key","alg":-7}}]}}"#,
        Base64UrlUnpadded::encode_string(b"user-1"),
        Base64UrlUnpadded::encode_string(&[1u8; 32]),
    );
    let created_json = kotlin::create_passkey(
        &v1,
        &create_req,
        kotlin::PasskeyCaller::Browser {
            origin: "https://pk.example".to_owned(),
            client_data_hash: None,
        },
        None,
        None,
        None,
    )
    .unwrap();
    let created: serde_json::Value = serde_json::from_str(&created_json).unwrap();
    let cred_id = created["id"].as_str().unwrap();
    let excluded_req = format!(
        r#"{{"rp":{{"id":"pk.example","name":"PK"}},"user":{{"id":"{}","name":"alex","displayName":"Alex"}},"challenge":"{}","pubKeyCredParams":[{{"type":"public-key","alg":-7}}],"excludeCredentials":[{{"type":"public-key","id":"{}"}}]}}"#,
        Base64UrlUnpadded::encode_string(b"user-1"),
        Base64UrlUnpadded::encode_string(&[2u8; 32]),
        cred_id,
    );
    assert!(
        kotlin::preview_create_passkey(&v2, &excluded_req, Some("https://pk.example".to_owned()),)
            .unwrap()
            .already_excluded
    );
    assert_eq!(
        kotlin::create_passkey(
            &v2,
            &excluded_req,
            kotlin::PasskeyCaller::Browser {
                origin: "https://pk.example".to_owned(),
                client_data_hash: None,
            },
            None,
            None,
            None,
        )
        .err(),
        Some(Problem::AlreadyExists)
    );

    // is_backed_up is true right after sync read-back with confirmed kit, and false after new local edit.
    let pw_auth = |password: &str| dart::sync::SyncAuth {
        password: password.to_owned(),
        kit: None,
    };
    dart::sync::connect_sync(
        v1.clone(),
        dart::sync::SyncPlaceInput {
            kind: dart::sync::SyncPlaceKind::Server,
            address: Some(address.clone()),
            invite: Some(invite),
            other_vault: None,
            s3: None,
        },
        pw_auth(&pw),
    )
    .unwrap();
    assert!(state::is_backed_up(v1_id));
    let mut extra = dart::entries::new_form(dart::entries::Kind::Password).unwrap();
    extra.values.name = "AfterSync".to_owned();
    extra.values.secret = Some("s".to_owned());
    let ed = dart::entries::keep_form(v1.clone(), None, extra).unwrap();
    dart::entries::save_form(v1.clone(), ed, None).unwrap();
    assert!(!state::is_backed_up(v1_id));
    // One round can finish after uploading. The next reads the new file back.
    dart::sync::sync_now(v1.clone()).unwrap();
    dart::sync::sync_now(v1.clone()).unwrap();
    assert!(state::is_backed_up(v1_id));

    // connect_again with valid vault password + wrong pairing password returns Code, not WrongCredential.
    let pairing = dart::sync::make_pairing_code(v1.clone(), pw_auth(&pw))
        .unwrap()
        .code
        .unwrap();
    // A malformed password fails the typing check before authentication.
    let other = dart::sync::make_pairing_code(v1.clone(), pw_auth(&pw))
        .unwrap()
        .code
        .unwrap();
    assert_ne!(pairing.password, other.password);
    let v3 = dart::keys::create("VaultC".to_owned(), "Phone".to_owned(), pw.clone()).unwrap();
    assert_eq!(
        dart::sync::connect_again(
            v3.clone(),
            dart::sync::JoinInput {
                kind: dart::sync::JoinKind::Pairing,
                code: Some(pairing.code),
                password: Some(other.password),
                address: None,
                s3: None,
            },
            pw_auth(&pw),
        )
        .err(),
        Some(Problem::Code)
    );
    assert_eq!(dart::keys::wait_ms(v3.clone()).unwrap(), 0);

    // unlocked entry with sealed earlier version still requires old_password for fresh copy.
    state::change(v1_id, None, |vault, env| vault.unlock_entry(env, &bank_key)).unwrap();
    let bank_now = dart::entries::entries(v1.clone())
        .unwrap()
        .into_iter()
        .find(|e| e.id == bank_id)
        .unwrap();
    assert!(!bank_now.is_locked);
    assert_eq!(
        dart::fresh::copy_to_fresh_vault(
            v1.clone(),
            "FreshReg".to_owned(),
            "Phone".to_owned(),
            None,
            "brand new reg password".to_owned(),
        )
        .err(),
        Some(Problem::Locked)
    );
    let copied = dart::fresh::copy_to_fresh_vault(
        v1.clone(),
        "FreshReg".to_owned(),
        "Phone".to_owned(),
        Some(pw),
        "brand new reg password".to_owned(),
    )
    .unwrap();

    // permanently erasing old vault marks from_is_removed == true in fresh_guide.
    dart::sync::disconnect_sync(v1.clone()).unwrap();
    dart::keys::remove_vault(v1.clone()).unwrap();
    dart::keys::erase_vault(v1).unwrap();
    let guide = dart::fresh::fresh_guide(copied.new_vault).unwrap().unwrap();
    assert!(guide.from_is_removed);
    assert!(!guide.from_is_open);
}
