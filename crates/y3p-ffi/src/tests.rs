use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs, process, thread};

use base64ct::{Base64, Encoding};
use serde_json::Value;

use crate::{Problem, dart, kotlin};

struct Count(AtomicU32);

impl kotlin::Watcher for Count {
    fn changed(&self) {
        // It may ask at once.
        kotlin::is_open();
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// One test, because the state is that of the process.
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
    let changes = Arc::new(Count(AtomicU32::new(0)));
    let changed = || changes.0.swap(0, Ordering::SeqCst);

    assert_eq!(dart::vaults().err(), Some(Problem::NoDatabase));
    kotlin::start(&path()).unwrap();
    kotlin::watch(changes.clone());
    dart::start(path()).unwrap();
    assert!(dart::vaults().unwrap().is_empty());
    assert!(!kotlin::is_open());

    let id = restore().unwrap();
    assert_eq!(changed(), 1);
    assert_eq!(restore(), Err(Problem::HasVault));
    let logins = kotlin::logins("https://forum.example").unwrap();
    let login = logins.first().unwrap();
    for other in ["http://forum.example", "https://a.forum.example", ""] {
        assert!(kotlin::logins(other).unwrap().is_empty());
    }
    assert!(
        !kotlin::password(&login.vault, &login.entry)
            .unwrap()
            .is_empty()
    );
    let entries = dart::entries(id.clone()).unwrap();
    let with_code = entries
        .iter()
        .find(|entry| entry.has_code && !entry.is_locked && !entry.in_trash)
        .unwrap();
    let code = dart::code(id.clone(), with_code.id.clone()).unwrap();
    assert!(code.digits.bytes().all(|digit| digit.is_ascii_digit()));

    dart::lock();
    assert_eq!(changed(), 1);
    assert!(kotlin::logins("https://forum.example").unwrap().is_empty());
    assert_eq!(
        kotlin::password(&login.vault, &login.entry),
        Err(Problem::NotOpen)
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
        kotlin::lock();
        thread::yield_now();
    }
    assert_eq!(unlocking.join().unwrap(), Err(Problem::NotOpen));
    changed();

    dart::unlock(id.clone(), password.clone()).unwrap();
    assert_eq!(changed(), 1);
    assert!(kotlin::is_open());
    kotlin::lock();
    assert_eq!(dart::entries(id).err(), Some(Problem::NotOpen));
    fs::remove_dir_all(&folder).unwrap();
}
