use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use std::{env, fs};

use base64ct::{Base64, Encoding};
use serde_json::Value;
use y3p_core::crypto::HashSetting;
use y3p_core::test_tools::skip_argon2id;
use y3p_core::{
    AppCeremony, Ceremony, ClockReport, Credential, Edit, EntryId, EntryType, Env, HistoryField,
    Kit, KitKind, NewDevice, NewHeader, NewSitePasskey, NewVault, PrfInputs, Restored, Vault,
    VaultId, open_file, read_kit, seal_file,
};

mod access;
mod compare;
mod damage;

use crate::second::Alone;
use crate::{
    Before, Client, Error, Notes, OpenState, Store, System, Typed, Unsettled, app_request,
    browser_request,
};

pub(crate) const PASSWORD: &str = "invented words for a test";

/// A folder that is gone after the test.
pub(crate) struct Folder(pub PathBuf);

impl Folder {
    fn new() -> Self {
        let mut name = [0; 8];
        System.fill_random(&mut name).unwrap();
        let path = env::temp_dir().join(format!("y3p-client-{}", u64::from_le_bytes(name)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self) -> PathBuf {
        self.0.join("vaults.db")
    }

    pub(crate) fn open(&self) -> Client<System> {
        Client::new(Store::open(&self.file()).unwrap(), System)
    }

    /// Another process that has this vault open.
    pub(crate) fn open_with(&self, id: VaultId) -> Client<System> {
        let mut client = self.open();
        unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
        client
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) const NEW: NewVault<'_> = NewVault {
    password: PASSWORD,
    setting: HashSetting::LowMemory,
    vault_name: "Home",
    device_name: "Phone",
    kit: Some(KitKind::Normal),
};

pub(crate) fn unlock(
    client: &mut Client<System>,
    id: VaultId,
    typed: Typed<'_>,
) -> Result<(), Error> {
    let opened = client.closed(id)?.open(&mut System, typed)?;
    client.enter(opened)
}

/// A device with one vault, which is open.
pub(crate) fn device() -> (Folder, Client<System>, VaultId) {
    skip_argon2id(true);
    let folder = Folder::new();
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    let (vault, _) = Vault::create(&mut System, &NEW, ClockReport::default()).unwrap();
    let id = client.keep(vault).unwrap();
    (folder, client, id)
}

pub(crate) fn add(client: &mut Client<System>, id: VaultId, name: &str) -> Result<EntryId, Error> {
    client.change(id, None, |vault, env| {
        vault.add_entry(env, EntryType::Password, login(name, "one"))
    })
}

pub(crate) fn login(name: &str, password: &str) -> Vec<Edit> {
    vec![
        Edit::Name(name.to_owned().into()),
        Edit::Password(password.to_owned().into()),
    ]
}

#[test]
fn moving_keeps_the_original_until_the_destination_is_saved() {
    let (folder, mut client, from) = device();
    let entry = add(&mut client, from, "Forum").unwrap();
    let (target, _) = Vault::create(&mut System, &NEW, ClockReport::default()).unwrap();
    let to = client.keep(target).unwrap();
    assert!(client.move_entry(from, entry, from).is_err());
    client.lock(to);
    assert_eq!(client.move_entry(from, entry, to), Err(Error::NotOpen));
    assert_eq!(names(&mut client, from), ["Forum"]);
    unlock(&mut client, to, Typed::Password(PASSWORD)).unwrap();
    assert_eq!(client.move_entry(from, entry, to), Ok((true, false)));
    let trashed = || {
        folder
            .open_with(from)
            .read(from, |vault, _| Ok(vault.list()[0].in_trash.is_some()))
            .unwrap()
    };
    assert!(trashed());
    assert_eq!(names(&mut folder.open_with(to), to), ["Forum"]);
    client
        .change(from, None, |vault, env| vault.restore(env, entry))
        .unwrap();
    assert!(!trashed());
}

pub(crate) fn names(client: &mut Client<System>, id: VaultId) -> Vec<String> {
    let mut names = client
        .read(id, |vault, _| Ok(vault.list()))
        .unwrap()
        .iter()
        .map(|entry| entry.name.to_string())
        .collect::<Vec<_>>();
    names.sort();
    names
}

fn password(client: &mut Client<System>, id: VaultId, entry: EntryId) -> String {
    client
        .read(id, |vault, _| {
            let versions = vault.reveal(entry, HistoryField::Password)?;
            let open = versions.iter().find(|version| version.current).unwrap();
            Ok(open.value.to_string())
        })
        .unwrap()
}

/// All of it with what each release of the extension wrote.
#[test]
fn restores_what_was_released_and_changes_it() {
    let released = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/extension/test/released");
    let mut count = 0;
    for file in fs::read_dir(released).unwrap() {
        let file = fs::read(file.unwrap().path()).unwrap();
        let all: Value = serde_json::from_slice(&file).unwrap();
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        for vault in all["vaults"].as_array().unwrap() {
            count += 1;
            let typed = text(&all["password"]);
            let kit = read_kit(&text(&vault["kit"]["code"])).unwrap();
            let credential = match &kit {
                Kit::Normal(code) => Credential::Recovery(code),
                Kit::Strict(secret) => Credential::Password {
                    password: &typed,
                    secret,
                },
            };
            let backup = Base64::decode_vec(&text(&vault["backup"])).unwrap();

            let folder = Folder::new();
            let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
            let restore = || {
                let clock = ClockReport::default();
                match Vault::restore_backup(&mut System, &backup, credential, "Phone", clock) {
                    Ok(Restored::New(new)) => new.vault,
                    other => panic!("{other:?}"),
                }
            };
            let id = client.keep(restore()).unwrap();
            assert_eq!(client.keep(restore()), Err(Error::HasVault(id)));

            let mut client = folder.open();
            assert_eq!(client.vaults(), Ok(vec![id]));
            assert_eq!(
                client.read(id, |vault, _| Ok(vault.list())),
                Err(Error::NotOpen)
            );
            assert_eq!(
                unlock(&mut client, id, Typed::Password("another one")),
                Err(Error::Core(y3p_core::Error::WrongCredential))
            );
            unlock(&mut client, id, Typed::Password(&typed)).unwrap();
            let entries = client.read(id, |vault, _| Ok(vault.list())).unwrap();
            let expected = vault["entries"]["entries"].as_array().unwrap();
            let visible = entries.iter().filter(|entry| entry.in_trash.is_none());
            for entry in expected {
                let name = text(&entry["name"]);
                assert!(entries.iter().any(|found| *found.name == name), "{name}");
            }
            let with_code = visible
                .clone()
                .find(|entry| entry.has_code && !entry.locked)
                .unwrap();
            let code = client.read(id, |vault, env| vault.code(env, with_code.id));
            assert!(
                code.unwrap()
                    .code
                    .bytes()
                    .all(|digit| digit.is_ascii_digit())
            );

            let entry = add(&mut client, id, "Added on the phone").unwrap();
            drop(client);
            let mut client = folder.open();
            unlock(
                &mut client,
                id,
                match &kit {
                    Kit::Normal(code) => Typed::Kit(code),
                    Kit::Strict(_) => Typed::Password(&typed),
                },
            )
            .unwrap();
            assert_eq!(password(&mut client, id, entry), "one");
            assert_eq!(names(&mut client, id).len(), entries.len() + 1);
        }
    }
    assert!(count >= 4);
}

#[test]
fn a_draft_goes_with_the_change_that_saves_it() {
    let (folder, mut client, id) = device();
    let entry = add(&mut client, id, "Shop").unwrap();
    let draft = client.add_draft(id, b"typed").unwrap();
    client.save_draft(id, draft, b"typed more").unwrap();
    drop(client);

    // The process died before anything was saved.
    let mut client = folder.open();
    unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
    let drafts = client.drafts(id).unwrap();
    assert_eq!(drafts.len(), 1);
    assert_eq!(**drafts[0].contents.as_ref().unwrap(), b"typed more"[..]);
    let refused = client.change(id, Some(draft), |_, _| {
        Err::<(), _>(y3p_core::Error::InvalidValue)
    });
    assert_eq!(refused, Err(Error::Core(y3p_core::Error::InvalidValue)));
    assert_eq!(client.drafts(id).unwrap().len(), 1);

    let save = |client: &mut Client<System>| {
        client.change(id, Some(draft), |vault, env| {
            vault.edit(env, entry, login("Shop", "two"))
        })
    };
    save(&mut client).unwrap();
    drop(client);

    // It died after that, before the app heard of it.
    let mut client = folder.open();
    unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
    assert!(client.drafts(id).unwrap().is_empty());
    assert_eq!(save(&mut client), Err(Error::NoDraft));
    // One that comes late does not offer the form again.
    let late = client.save_draft(id, draft, b"typed more");
    assert_eq!(late, Err(Error::NoDraft));
    assert!(client.drafts(id).unwrap().is_empty());
    assert_eq!(password(&mut client, id, entry), "two");
    let versions = client.read(id, |vault, _| vault.reveal(entry, HistoryField::Password));
    assert_eq!(versions.unwrap().len(), 2);
}

#[test]
fn a_draft_that_cannot_be_read_stays() {
    let (_folder, mut client, id) = device();
    let draft = client.add_draft(id, b"typed").unwrap();
    client
        .store
        .connection
        .execute("UPDATE draft SET sealed = x'00'", [])
        .unwrap();
    assert!(client.drafts(id).unwrap()[0].contents.is_none());
    client.lock(id);
    assert_eq!(client.drop_draft(id, draft), Err(Error::NotOpen));
    unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
    client.drop_draft(id, draft).unwrap();
    assert_eq!(client.drop_draft(id, draft), Err(Error::NoDraft));
}

#[test]
fn two_processes_lose_nothing_of_each_other() {
    let (folder, mut one, id) = device();
    let mut two = folder.open();
    unlock(&mut two, id, Typed::Password(PASSWORD)).unwrap();
    for name in ["a", "b", "c"] {
        add(&mut one, id, name).unwrap();
        add(&mut two, id, &name.to_uppercase()).unwrap();
    }
    for client in [&mut one, &mut two] {
        assert_eq!(names(client, id), ["A", "B", "C", "a", "b", "c"]);
    }
    one.lock(id);
    assert_eq!(add(&mut one, id, "d"), Err(Error::NotOpen));
    assert!(two.is_open(id));
}

#[test]
fn a_vault_that_was_locked_meanwhile_stays_locked() {
    let (folder, mut client, id) = device();
    let typed = Typed::Password(PASSWORD);
    let opened = client.closed(id).unwrap().open(&mut System, typed).unwrap();
    client.lock_all();
    assert_eq!(client.enter(opened), Err(Error::NotOpen));
    assert!(!client.is_open(id));
    // Another client has locked nothing, but this is not from there.
    let opened = client.closed(id).unwrap().open(&mut System, typed).unwrap();
    assert_eq!(folder.open().enter(opened), Err(Error::NotOpen));
    unlock(&mut client, id, typed).unwrap();
    assert!(client.is_open(id));
}

#[test]
fn a_change_waits_for_another_process() {
    let (folder, mut one, id) = device();
    let mut two = folder.open();
    unlock(&mut two, id, Typed::Password(PASSWORD)).unwrap();
    two.store
        .connection
        .busy_timeout(std::time::Duration::ZERO)
        .unwrap();
    let inside = one.change(id, None, |vault, env| {
        assert_eq!(add(&mut two, id, "b"), Err(Error::Busy));
        assert_eq!(names(&mut two, id), [""; 0]);
        vault.add_entry(env, EntryType::Password, login("a", "one"))
    });
    inside.unwrap();
    add(&mut two, id, "b").unwrap();
    assert_eq!(names(&mut one, id), ["a", "b"]);
}

#[test]
fn a_change_that_fails_leaves_nothing() {
    let (folder, mut client, id) = device();
    add(&mut client, id, "a").unwrap();
    let failed = client.change(id, None, |vault, env| {
        vault.add_entry(env, EntryType::Password, login("b", "one"))?;
        Err::<(), _>(y3p_core::Error::NotFound)
    });
    assert_eq!(failed, Err(Error::Core(y3p_core::Error::NotFound)));
    assert_eq!(names(&mut client, id), ["a"]);

    // No space is left.
    let draft = client.add_draft(id, b"typed").unwrap();
    let pages: i64 = client
        .store
        .connection
        .query_row("PRAGMA page_count", [], |row| row.get(0))
        .unwrap();
    let limit = |client: &Client<System>, pages: i64| {
        let set = client.store.connection.query_row(
            &format!("PRAGMA max_page_count = {pages}"),
            [],
            |row| row.get::<_, i64>(0),
        );
        set.unwrap();
    };
    limit(&client, pages);
    let long = client.change(id, Some(draft), |vault, env| {
        let notes = Edit::Notes("x".repeat(60_000).into());
        vault.add_entry(
            env,
            EntryType::Password,
            [login("b", "one"), vec![notes]].concat(),
        )
    });
    assert_eq!(long.err(), Some(Error::Full));
    assert_eq!(names(&mut client, id), ["a"]);
    assert_eq!(client.drafts(id).unwrap().len(), 1);
    limit(&client, 1 << 30);
    add(&mut client, id, "c").unwrap();

    let mut client = folder.open();
    unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
    assert_eq!(names(&mut client, id), ["a", "c"]);
}

#[test]
fn a_vault_of_a_later_version_only_opens_to_read() {
    let (_folder, mut client, id) = device();
    add(&mut client, id, "a").unwrap();
    let later = client
        .read(id, |vault, _| Ok(Vault::key(vault).as_bytes().to_vec()))
        .map(|key| y3p_core::crypto::VaultKey::from_bytes(&key).unwrap())
        .unwrap();
    let change = client.store.change().unwrap();
    let mut saved = change.read(id).unwrap().saved;
    let (header, body) = open_file(&saved.file, &later, None).unwrap();
    let header = NewHeader {
        min_reader: 2,
        vault: header.vault,
        device: header.device,
        sequence: header.sequence,
        slots: header.slots,
    };
    saved.file = seal_file(&mut System, &header, &later, &body).unwrap();
    change.save(id, &saved, 0).unwrap();
    change.commit().unwrap();

    let read_only = Err(Error::Core(y3p_core::Error::ReadOnly));
    for _ in 0..2 {
        assert_eq!(names(&mut client, id), ["a"]);
        assert_eq!(add(&mut client, id, "b"), read_only);
    }
    client.lock_all();
    unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
    assert_eq!(names(&mut client, id), ["a"]);
    assert!(client.store.read(id).unwrap().saved.file == saved.file);
}

#[test]
fn a_damaged_or_missing_database_never_becomes_an_empty_one() {
    let (folder, client, id) = device();
    let file = folder.file();
    let error = |made: Result<Store, Error>| made.err();
    assert_eq!(error(Store::create(&file)), Some(Error::HasDatabase));
    client
        .store
        .connection
        .pragma_update(None, "user_version", 2)
        .unwrap();
    drop(client);
    assert_eq!(error(Store::open(&file)), Some(Error::NewerDatabase));

    for bytes in [
        &b""[..],
        b"something else that is long enough to be read as a header of it",
    ] {
        fs::write(&file, bytes).unwrap();
        assert_eq!(error(Store::open(&file)), Some(Error::DamagedDatabase));
        assert_eq!(error(Store::create(&file)), Some(Error::HasDatabase));
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }
    fs::remove_file(&file).unwrap();
    assert_eq!(error(Store::open(&file)), Some(Error::LostDatabase));
    assert_eq!(
        error(Store::open(&folder.0.join("other.db"))),
        Some(Error::NoDatabase)
    );
    fs::write(folder.0.join("vaults.db-wal"), b"the last changes").unwrap();
    assert_eq!(error(Store::create(&file)), Some(Error::HasDatabase));
    fs::remove_file(folder.0.join("vaults.db-wal")).unwrap();
    // Left by a first start that did not get to its end
    fs::write(folder.0.join("vaults.db.new"), b"half").unwrap();
    let client = Client::new(Store::create(&file).unwrap(), System);
    assert!(client.store.read(id).is_err());
    assert_eq!(client.vaults(), Ok(vec![]));
}

/// The kit is given only once the vault is saved: before that it opens nothing.
#[test]
fn nothing_is_made_without_random_bytes() {
    struct Broken(Rc<Cell<u32>>);
    impl Env for Broken {
        fn now_ms(&self) -> u64 {
            1_800_000_000_000
        }
        fn fill_random(&mut self, out: &mut [u8]) -> Result<(), y3p_core::Error> {
            let left = self.0.get().checked_sub(1);
            self.0.set(left.ok_or(y3p_core::Error::RandomFailed)?);
            System.fill_random(out)
        }
    }
    let create = |client: &mut Client<Broken>, left: &Rc<Cell<u32>>| {
        let env = &mut Broken(Rc::clone(left));
        let (vault, _) = Vault::create(env, &NEW, ClockReport::default())?;
        client.keep(vault)
    };
    skip_argon2id(true);
    let folder = Folder::new();
    let left = Rc::new(Cell::new(0));
    let store = Store::create(&folder.file()).unwrap();
    let mut client = Client::new(store, Broken(Rc::clone(&left)));
    let mut tries = 0;
    while create(&mut client, &left).is_err() {
        assert_eq!(client.vaults(), Ok(vec![]));
        tries += 1;
        left.set(tries);
    }
    assert!(tries > 3);
    assert_eq!(client.vaults().unwrap().len(), 1);
}

#[test]
fn a_commit_that_fails_leaves_nothing() {
    let (_folder, mut client, id) = device();
    let draft = client.add_draft(id, b"typed").unwrap();
    let hook = |client: &mut Client<System>, fails: bool| {
        client
            .store
            .connection
            .commit_hook(Some(move || fails))
            .unwrap();
    };
    hook(&mut client, true);
    let save = |client: &mut Client<System>| {
        client.change(id, Some(draft), |vault, env| {
            vault.add_entry(env, EntryType::Password, login("a", "one"))
        })
    };
    assert_eq!(save(&mut client), Err(Error::Unavailable));
    assert_eq!(names(&mut client, id), [""; 0]);
    assert_eq!(client.drafts(id).unwrap().len(), 1);
    hook(&mut client, false);
    save(&mut client).unwrap();
    assert_eq!(names(&mut client, id), ["a"]);
    assert!(client.drafts(id).unwrap().is_empty());
}

/// Two starts of an app at the same time, for example
#[test]
fn only_one_process_makes_the_database() {
    for _ in 0..20 {
        let folder = Folder::new();
        let file = folder.file();
        let made = std::thread::scope(|scope| {
            let starts: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| Store::create(&file)))
                .collect();
            starts
                .into_iter()
                .map(|start| start.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(made.iter().filter(|made| made.is_ok()).count(), 1);
        for made in made {
            assert!(matches!(made, Ok(_) | Err(Error::HasDatabase)));
        }
    }
}

#[test]
fn finds_a_database_whose_name_was_lost() {
    let (folder, client, id) = device();
    drop(client);
    fs::rename(folder.file(), folder.0.join("vaults.db.new")).unwrap();
    let client = Client::new(Store::create(&folder.file()).unwrap(), System);
    assert_eq!(client.vaults(), Ok(vec![id]));
}

#[test]
fn says_when_the_inside_is_damaged() {
    let (folder, client, id) = device();
    drop(client);
    let mut bytes = fs::read(folder.file()).unwrap();
    // All but the first page
    bytes[4096..].fill(0xa5);
    fs::write(folder.file(), bytes).unwrap();
    assert_eq!(
        Store::open(&folder.file()).err(),
        Some(Error::DamagedDatabase)
    );

    // The second copy has it, and the app asks before it goes on.
    Store::set_aside(&folder.file()).unwrap();
    assert!(fs::exists(folder.0.join("vaults.db.damaged-1")).unwrap());
    assert_eq!(Store::open(&folder.file()).err(), Some(Error::LostDatabase));
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    take_lost(&mut client, id);
    assert_eq!(
        Store::set_aside(&folder.file()).err(),
        Some(Error::HasDatabase)
    );
}

fn open_copy(found: &Unsettled, password: &str) -> Result<NewDevice, Error> {
    let both = found.open(&mut System, Typed::Password(password))?;
    Ok(both.copy.unwrap().new)
}

fn take_notes(client: &mut Client<System>) -> Notes {
    let notes = client.notes();
    client.notes_read().unwrap();
    notes
}

/// Takes the only vault from the second copy.
fn take_lost(client: &mut Client<System>, id: VaultId) {
    let found = client.unsettled().unwrap();
    let [found] = &found[..] else { panic!() };
    assert_eq!(found.vault, id);
    assert!(found.here.is_none());
    let wrong = open_copy(found, "another one");
    assert_eq!(
        wrong.err(),
        Some(Error::Core(y3p_core::Error::WrongCredential))
    );
    let new = open_copy(found, PASSWORD).unwrap();
    assert_eq!(client.keep_restored(new), Ok(id));
    assert_eq!(take_notes(client), Notes::default());
    assert!(client.unsettled().unwrap().is_empty());
    // It is the same state.
    assert!(client.copies(id).unwrap().is_empty());
}

fn forget_database(folder: &Folder) {
    for end in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(folder.0.join(format!("vaults.db{end}")));
    }
}

#[test]
fn a_lost_vault_comes_from_the_second_copy_as_a_new_device() {
    let (folder, mut client, id) = device();
    add(&mut client, id, "a").unwrap();
    assert_eq!(take_notes(&mut client), Notes::default());
    let device = client.store.read(id).unwrap().device;
    drop(client);
    forget_database(&folder);

    // Whoever goes on without it does not lose it: it is offered again after the next start.
    let client = Client::new(Store::create(&folder.file()).unwrap(), System);
    drop(client);
    let mut client = folder.open();
    take_lost(&mut client, id);
    assert_eq!(names(&mut client, id), ["a"]);
    assert!(client.store.read(id).unwrap().device != device);
    add(&mut client, id, "b").unwrap();
    drop(client);

    // The second copy follows the new one.
    forget_database(&folder);
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    take_lost(&mut client, id);
    assert_eq!(names(&mut client, id), ["a", "b"]);
}

#[test]
fn a_backup_in_place_of_a_lost_vault_leaves_what_was_newer() {
    let (folder, mut client, id) = device();
    let backup = client.start_backup(id).unwrap().file().to_vec();
    add(&mut client, id, "a").unwrap();
    drop(client);
    forget_database(&folder);
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    let lost = client.unsettled().unwrap().remove(0);
    let secret = open_copy(&lost, PASSWORD).unwrap().secret;
    let credential = Credential::Password {
        password: PASSWORD,
        secret: &secret,
    };
    let clock = ClockReport::default();
    let restored = Vault::restore_backup(&mut System, &backup, credential, "Phone", clock);
    let Ok(Restored::New(new)) = restored else {
        panic!()
    };
    client.keep(new.vault).unwrap();
    assert_eq!(names(&mut client, id), [""; 0]);
    assert_eq!(names_in_copies(&mut client, id), [vec!["a".to_owned()]]);
    assert!(client.copies(id).unwrap()[0].before == Some(Before::Damage));
}

/// What the earlier copies have, from the oldest to the newest.
pub(crate) fn names_in_copies(client: &mut Client<System>, id: VaultId) -> Vec<Vec<String>> {
    let copies = client.copies(id).unwrap();
    let files: Vec<_> = copies
        .iter()
        .map(|copy| client.copy(id, copy.id).unwrap())
        .collect();
    client
        .read(id, |vault, _| {
            let names = |file: &Vec<u8>| {
                let list = vault.open_copy(file)?.list();
                Ok(list.iter().map(|entry| entry.name.to_string()).collect())
            };
            files.iter().map(names).collect()
        })
        .unwrap()
}

/// Puts an older database back: a disk that lost its last writes, or a person who did it.
fn go_back(folder: &Folder, old: &[u8]) {
    forget_database(folder);
    fs::write(folder.file(), old).unwrap();
}

fn saved_now(folder: &Folder, client: &Client<System>) -> Vec<u8> {
    client
        .store
        .connection
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    fs::read(folder.file()).unwrap()
}

#[test]
fn a_database_that_went_back_asks_which_state_to_take() {
    for takes_newer in [true, false] {
        let (folder, mut client, id) = device();
        add(&mut client, id, "old").unwrap();
        let backup = client.start_backup(id).unwrap();
        client.finish_backup(id, &backup, backup.file()).unwrap();
        let kit = client.read(id, |vault, _| Ok(vault.kit())).unwrap();
        client.confirm_kit(id, &kit.unwrap().id).unwrap();
        let draft = client.add_draft(id, b"typed").unwrap();
        let old = saved_now(&folder, &client);
        add(&mut client, id, "new").unwrap();
        change_password(&mut client, id);
        drop(client);
        go_back(&folder, &old);

        // A start without the second copy forgets nothing, however much is saved.
        let copy = folder.0.join("vaults.db.copy");
        let away = folder.0.join("away");
        fs::rename(&copy, &away).unwrap();
        fs::create_dir(&copy).unwrap();
        let mut client = folder.open();
        assert!(client.unsettled().is_err());
        unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
        for number in 0..5 {
            add(&mut client, id, &number.to_string()).unwrap();
        }
        drop(client);
        fs::remove_dir(&copy).unwrap();
        fs::rename(&away, &copy).unwrap();

        let mut client = folder.open();
        assert!(take_notes(&mut client).second_copy_failed);
        let device = client.store.read(id).unwrap().device;
        let typed = [PASSWORD, OTHER].map(Typed::Password);
        assert_eq!(unlock(&mut client, id, typed[1]), Err(Error::TwoStates));
        let found = client.unsettled().unwrap().remove(0);
        // The password of either state opens both.
        let typed_now = typed[usize::from(takes_newer)];
        let both = found.open(&mut System, typed_now).unwrap();
        let (here, copy) = (both.here.unwrap(), both.copy.unwrap());
        let only = |state: &OpenState| {
            let mut names: Vec<_> = state
                .only_here
                .iter()
                .map(|name| name.to_string())
                .collect();
            names.sort();
            names
        };
        assert_eq!(only(&here), ["0", "1", "2", "3", "4"]);
        assert_eq!(only(&copy), ["new"]);
        let new = if takes_newer { copy } else { here }.new;
        let name = new
            .vault
            .devices()
            .iter()
            .any(|device| device.name.is_empty());
        assert!(!name);
        client.keep(new.vault).unwrap();

        let mut all = [vec!["new", "old"], vec!["0", "1", "2", "3", "4", "old"]];
        if !takes_newer {
            all.reverse();
        }
        assert_eq!(names(&mut client, id), all[0]);
        let mut other = names_in_copies(&mut client, id).pop().unwrap();
        other.sort();
        assert_eq!(other, all[1]);
        let last = client.copies(id).unwrap().pop().unwrap();
        assert_eq!(last.before, Some(Before::Damage));
        assert!(client.store.read(id).unwrap().device != device);
        // The backup can lack what this device did after the state.
        assert_eq!(client.backup(id).unwrap().unwrap().missing, None);
        let drafts = client.drafts(id).unwrap();
        assert_eq!(drafts[0].id, draft);
        assert_eq!(&**drafts[0].contents.as_ref().unwrap(), b"typed");
        // What was not taken opens as the vault does now.
        for copy in client.copies(id).unwrap() {
            let file = client.copy(id, copy.id).unwrap();
            let secret = client.read(id, |vault, _| Ok(vault.secret())).unwrap();
            let password = if takes_newer { OTHER } else { PASSWORD };
            let credential = Credential::Password {
                password,
                secret: &secret,
            };
            assert!(open_file_with(&file, credential));
        }
        assert!(!take_notes(&mut client).second_copy_failed);
        drop(client);
        // It is asked once.
        let mut client = folder.open();
        assert!(client.unsettled().unwrap().is_empty());
        unlock(&mut client, id, typed[usize::from(takes_newer)]).unwrap();
    }
}

/// Most of a vault is in pages that SQLite does not read at the start.
#[test]
fn a_vault_damaged_inside_comes_from_the_second_copy_and_others_too() {
    let (folder, mut client, id) = device();
    add(&mut client, id, &"long ".repeat(200)).unwrap();
    for number in 0..40 {
        add(
            &mut client,
            id,
            &format!("{number} {}", "long ".repeat(200)),
        )
        .unwrap();
    }
    let (vault, _) = Vault::create(&mut System, &NEW, ClockReport::default()).unwrap();
    let other = client.keep(vault).unwrap();
    let whole = saved_now(&folder, &client);
    let file = client.store.read(id).unwrap().saved.file;
    drop(client);
    let pages = whole.chunks(4096).count();
    let mut found = 0;
    for page in 1..pages {
        let old = &whole[page * 4096..][..4096];
        // One in the middle of this file, and its last one
        if !file
            .windows(64)
            .step_by(64)
            .any(|part| old[100..].starts_with(part))
            && page % 5 != 0
        {
            continue;
        }
        forget_database(&folder);
        let mut bytes = whole.clone();
        bytes[page * 4096 + 2000..][..8].fill(0xa5);
        fs::write(folder.file(), bytes).unwrap();
        // A free page, for example, harms nobody.
        if Store::open(&folder.file()).is_ok() {
            continue;
        }
        found += 1;
        Store::set_aside(&folder.file()).unwrap();
        let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
        let lost = client.unsettled().unwrap();
        assert_eq!(lost.len(), 2);
        for lost in &lost {
            let new = open_copy(lost, PASSWORD).unwrap();
            client.keep(new.vault).unwrap();
        }
        assert_eq!(names(&mut client, id).len(), 41);
        assert!(client.is_open(other));
        drop(client);
        if found == 4 {
            return;
        }
        // For the next page, both know the states of before.
        fs::remove_file(folder.0.join("vaults.db.copy")).unwrap();
        forget_database(&folder);
        fs::write(folder.file(), &whole).unwrap();
        drop(folder.open());
    }
    panic!("{found} of {pages}");
}

/// Each save reads the earlier copies too, so this must not go unnoticed.
#[test]
fn damage_outside_of_the_vaults_is_found() {
    let (folder, mut client, id) = device();
    for number in 0..20 {
        add(
            &mut client,
            id,
            &format!("{number} {}", "long ".repeat(200)),
        )
        .unwrap();
    }
    let whole = saved_now(&folder, &client);
    let copies = client.copies(id).unwrap();
    let file = client.copy(id, copies.last().unwrap().id).unwrap();
    drop(client);
    let part = &file[file.len().div_euclid(2)..][..64];
    let at = whole.windows(64).position(|bytes| bytes == part).unwrap();
    forget_database(&folder);
    let mut bytes = whole;
    // The number of the next page
    bytes[at - at % 4096..][..4].fill(0xa5);
    fs::write(folder.file(), bytes).unwrap();
    assert_eq!(
        Store::open(&folder.file()).err(),
        Some(Error::DamagedDatabase)
    );
}

#[test]
fn a_damaged_row_of_the_second_copy_stops_nobody() {
    let (folder, mut client, id) = device();
    let backup = client.start_backup(id).unwrap().file().to_vec();
    let (vault, _) = Vault::create(&mut System, &NEW, ClockReport::default()).unwrap();
    let other = client.keep(vault).unwrap();
    let secret = client.read(id, |vault, _| Ok(vault.secret())).unwrap();
    drop(client);
    forget_database(&folder);
    let copy = rusqlite::Connection::open(folder.0.join("vaults.db.copy")).unwrap();
    copy.execute("UPDATE vault SET file = x'00' WHERE id = ?", [id.0])
        .unwrap();
    drop(copy);
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    assert!(take_notes(&mut client).second_copy_damaged);
    let lost = client.unsettled().unwrap();
    assert_eq!(lost.len(), 1);
    assert_eq!(lost[0].vault, other);
    let credential = Credential::Password {
        password: PASSWORD,
        secret: &secret,
    };
    let clock = ClockReport::default();
    let restored = Vault::restore_backup(&mut System, &backup, credential, "Phone", clock);
    let Ok(Restored::New(new)) = restored else {
        panic!()
    };
    assert_eq!(client.keep(new.vault), Ok(id));
}

#[test]
fn many_starts_at_once_all_have_the_second_copy() {
    let (folder, client, _) = device();
    drop(client);
    for _ in 0..20 {
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    let store = Store::open(&folder.file()).unwrap();
                    assert!(store.second().is_ok());
                    assert!(store.behind.is_empty());
                });
            }
        });
    }
}

#[test]
fn a_second_copy_that_fails_does_not_stop_a_save() {
    let (folder, mut client, id) = device();
    // Something else has its name.
    let copy = folder.0.join("vaults.db.copy");
    let away = folder.0.join("away");
    fs::rename(&copy, &away).unwrap();
    fs::create_dir(&copy).unwrap();
    add(&mut client, id, "a").unwrap();
    assert!(take_notes(&mut client).second_copy_failed);
    assert!(client.unsettled().is_err());
    fs::remove_dir(&copy).unwrap();
    fs::rename(&away, &copy).unwrap();
    // The next save has it again.
    add(&mut client, id, "b").unwrap();
    assert!(!take_notes(&mut client).second_copy_failed);
    drop(client);

    // Damage from the first page on, behind it, and only in the vault
    for from in [0, 4096, 20480] {
        let mut bytes = fs::read(&copy).unwrap();
        bytes[from..].fill(0xa5);
        fs::write(&copy, bytes).unwrap();
        let mut client = folder.open();
        let notes = take_notes(&mut client);
        assert!(!notes.second_copy_failed);
        // Nobody knows what was in it, unless its list can be read.
        assert_eq!(notes.second_copy_damaged, from < 20480);
    }
    for number in 1..=3 {
        let aside = folder.0.join(format!("vaults.db.copy.damaged-{number}"));
        assert!(fs::exists(aside).unwrap());
    }
    forget_database(&folder);
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    take_lost(&mut client, id);
    assert_eq!(names(&mut client, id), ["a", "b"]);
}

pub(crate) const OTHER: &str = "other invented words for a test";

pub(crate) fn change_password(client: &mut Client<System>, id: VaultId) {
    change_password_from(client, id, PASSWORD, OTHER);
}

fn change_password_from(client: &mut Client<System>, id: VaultId, from: &str, to: &str) {
    let asked = client.ask(id).unwrap();
    let approval = asked.approve(Typed::Password(from)).unwrap();
    let changed = asked.change_password(&mut System, approval, to).unwrap();
    client.take_password(changed).unwrap();
}

#[test]
fn an_old_password_opens_nothing_on_this_device() {
    let (folder, mut client, id) = device();
    add(&mut client, id, "a").unwrap();
    add(&mut client, id, "b").unwrap();
    client
        .store
        .connection
        .execute("UPDATE copy SET file = x'00' WHERE id = 1", [])
        .unwrap();
    // The last bytes of the slots
    let old_slot = client.store.read(id).unwrap().saved.file[101 - 32 + 64..][..32].to_vec();
    change_password(&mut client, id);
    let notes = Notes {
        deleted_copies: 1,
        ..Notes::default()
    };
    assert_eq!(take_notes(&mut client), notes);
    assert_eq!(take_notes(&mut client), Notes::default());

    // Also in nothing that the system keeps beside the files
    for file in fs::read_dir(&folder.0).unwrap() {
        let bytes = fs::read(file.unwrap().path()).unwrap();
        assert!(!bytes.windows(32).any(|part| part == old_slot));
    }
    let second = client.store.second().unwrap().read(id);
    let second = second.unwrap().unwrap();
    let mut files = vec![second.file];
    for copy in client.copies(id).unwrap() {
        files.push(client.copy(id, copy.id).unwrap());
    }
    assert!(files.len() > 2);
    for file in files {
        let open = |password| {
            let secret = &second.secret;
            let credential = Credential::Password { password, secret };
            open_file_with(&file, credential)
        };
        assert!(!open(PASSWORD));
        assert!(open(OTHER));
    }
    // A damaged file that was put aside still has it.
    fs::write(folder.0.join("vaults.db.damaged-1"), b"").unwrap();
    client
        .change(id, None, |vault, env| {
            let credential = Credential::Password {
                password: OTHER,
                secret: &second.secret,
            };
            let approval = vault.approve(credential, None)?;
            vault.change_password(env, approval, PASSWORD, HashSetting::LowMemory)
        })
        .unwrap();
    assert!(take_notes(&mut client).old_access_left);
}

/// A new password is often the first thing after one that was forgotten.
#[test]
fn a_new_password_before_it_is_saved_reaches_the_lost_state_too() {
    let (folder, mut client, id) = device();
    let entry = add(&mut client, id, "a").unwrap();
    drop(client);
    forget_database(&folder);
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    let new = open_copy(&client.unsettled().unwrap()[0], PASSWORD).unwrap();
    let (mut vault, secret) = (new.vault, new.secret);
    let with = |password| Credential::Password {
        password,
        secret: &secret,
    };
    let approval = vault.approve(with(PASSWORD), None).unwrap();
    vault
        .change_password(&mut System, approval, OTHER, HashSetting::LowMemory)
        .unwrap();
    vault.edit(&System, entry, login("b", "two")).unwrap();
    client.keep(vault).unwrap();
    let copies = client.copies(id).unwrap();
    assert_eq!(copies.len(), 1);
    let file = client.copy(id, copies[0].id).unwrap();
    assert!(!open_file_with(&file, with(PASSWORD)));
    assert!(open_file_with(&file, with(OTHER)));
}

fn open_file_with(file: &[u8], credential: Credential<'_>) -> bool {
    let clock = ClockReport::default();
    Vault::restore_backup(&mut System, file, credential, "Phone", clock).is_ok()
}

#[test]
fn a_backup_counts_once_it_was_read_back_and_the_kit_is_there() {
    let (_folder, mut client, id) = device();
    let kit = client.read(id, |vault, _| Ok(vault.kit())).unwrap();
    let kit = kit.unwrap().id;
    let first = add(&mut client, id, "a").unwrap();
    let new = client.start_backup(id).unwrap();
    assert_eq!(
        client.finish_backup(id, &new, &new.file()[1..]),
        Err(Error::NoBackup)
    );
    assert_eq!(client.backup(id), Ok(None));
    client.finish_backup(id, &new, new.file()).unwrap();
    assert_eq!(client.backup(id), Ok(None));
    assert_eq!(client.confirm_kit(id, "0000"), Err(Error::OtherKit));
    client.confirm_kit(id, &kit).unwrap();
    assert_eq!(client.has_kit(id), Ok(true));

    let missing = |client: &mut Client<System>| {
        let backup = client.backup(id).unwrap().unwrap();
        backup.missing.map(|missing| missing.important)
    };
    assert_eq!(missing(&mut client), Some(vec![]));
    let second = add(&mut client, id, "b").unwrap();
    assert_eq!(missing(&mut client), Some(vec![second]));
    assert_ne!(first, second);

    // A later one began before the end of this one, and can be written over it.
    let one = client.start_backup(id).unwrap();
    let later = client.start_backup(id).unwrap();
    client.finish_backup(id, &one, one.file()).unwrap();
    assert_eq!(missing(&mut client), None);
    client.finish_backup(id, &later, later.file()).unwrap();
    assert_eq!(missing(&mut client), Some(vec![]));

    // One that was begun can be written over the last one.
    let new = client.start_backup(id).unwrap();
    assert_eq!(missing(&mut client), None);
    // The normal kit opens it, whatever the password is.
    change_password(&mut client, id);
    client.finish_backup(id, &new, new.file()).unwrap();
    assert_eq!(missing(&mut client), Some(vec![]));

    let new = client.start_backup(id).unwrap();
    let kit = new_kit(&mut client, id, KitKind::Strict);
    assert_eq!(
        client.finish_backup(id, &new, new.file()),
        Err(Error::NoBackup)
    );
    assert_eq!(client.has_kit(id), Ok(false));
    client.confirm_kit(id, &kit).unwrap();
    assert_eq!(client.backup(id), Ok(None));
}

#[test]
fn a_locked_vault_knows_whether_the_user_has_the_kit_of_its_backup() {
    let (_folder, mut client, id) = device();
    change_password(&mut client, id);
    let has_kit = |client: &Client<System>| place(client, id).backup.unwrap().has_kit;
    let back_up = |client: &mut Client<System>| {
        let new = client.start_backup(id).unwrap();
        client.finish_backup(id, &new, new.file()).unwrap();
    };
    let first = client.read(id, |vault, _| Ok(vault.kit())).unwrap();
    back_up(&mut client);
    assert!(!has_kit(&client));
    client.confirm_kit(id, &first.unwrap().id).unwrap();
    assert!(has_kit(&client));

    // Another kit does not take the first one away from the user, but it opens another file.
    let second = new_kit(&mut client, id, KitKind::Normal);
    assert!(has_kit(&client));
    back_up(&mut client);
    assert!(!has_kit(&client));
    client.confirm_kit(id, &second).unwrap();
    assert!(has_kit(&client));
    let third = new_kit(&mut client, id, KitKind::Normal);
    client.confirm_kit(id, &third).unwrap();
    assert!(!has_kit(&client));
}

/// Gives its id.
fn new_kit(client: &mut Client<System>, id: VaultId, kind: KitKind) -> String {
    let secret = client.read(id, |vault, _| Ok(vault.secret())).unwrap();
    client
        .change(id, None, |vault, env| {
            let credential = Credential::Password {
                password: OTHER,
                secret: &secret,
            };
            let approval = vault.approve(credential, None)?;
            vault.new_kit(env, approval, kind)
        })
        .unwrap();
    let kit = client.read(id, |vault, _| Ok(vault.kit())).unwrap();
    kit.unwrap().id.to_string()
}

#[test]
fn a_strict_kit_opens_only_a_backup_with_the_password_of_now() {
    skip_argon2id(true);
    let folder = Folder::new();
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    let strict = NewVault {
        kit: Some(KitKind::Strict),
        ..NEW
    };
    let (vault, _) = Vault::create(&mut System, &strict, ClockReport::default()).unwrap();
    let kit = vault.kit().unwrap().id;
    let id = client.keep(vault).unwrap();
    client.confirm_kit(id, &kit).unwrap();
    let new = client.start_backup(id).unwrap();
    client.finish_backup(id, &new, new.file()).unwrap();
    assert!(client.backup(id).unwrap().is_some());
    change_password(&mut client, id);
    assert_eq!(client.has_kit(id), Ok(true));
    assert_eq!(client.backup(id), Ok(None));
    assert_eq!(
        client.finish_backup(id, &new, new.file()),
        Err(Error::NoBackup)
    );
}

#[test]
fn a_new_kit_needs_the_password() {
    let (_folder, mut client, id) = device();
    let asked = client.ask(id).unwrap();
    let wrong = asked.approve(Typed::Password("another one"));
    assert_eq!(
        wrong.err(),
        Some(Error::Core(y3p_core::Error::WrongCredential))
    );
    let approval = asked.approve(Typed::Password(PASSWORD)).unwrap();
    // Somebody saves while the user types.
    add(&mut client, id, "Meanwhile").unwrap();
    let kit = client
        .change(id, None, |vault, env| {
            vault.new_kit(env, approval, KitKind::Normal)
        })
        .unwrap();
    client.confirm_kit(id, &kit.id).unwrap();
    assert_eq!(client.has_kit(id), Ok(true));
    client.lock(id);
    assert_eq!(client.ask(id).err(), Some(Error::NotOpen));
    let Kit::Normal(code) = &kit.kit else {
        panic!("a normal one")
    };
    unlock(&mut client, id, Typed::Kit(code)).unwrap();
    assert_eq!(names(&mut client, id), ["Meanwhile"]);
}

/// A vault whose database went back to an older state, with an entry that the second copy lacks.
/// The second copy has another entry, and the password `OTHER`.
pub(crate) fn two_states(new: &NewVault<'_>) -> (Folder, VaultId, Vec<u8>) {
    skip_argon2id(true);
    let folder = Folder::new();
    let mut client = Client::new(Store::create(&folder.file()).unwrap(), System);
    let (vault, _) = Vault::create(&mut System, new, ClockReport::default()).unwrap();
    let id = client.keep(vault).unwrap();
    let kit = client.read(id, |vault, _| Ok(vault.kit())).unwrap();
    client.confirm_kit(id, &kit.unwrap().id).unwrap();
    let backup = client.start_backup(id).unwrap();
    client.finish_backup(id, &backup, backup.file()).unwrap();
    add(&mut client, id, "only here").unwrap();
    let old = saved_now(&folder, &client);
    let slot = client.store.read(id).unwrap().saved.file[101 - 32 + 64..][..32].to_vec();
    add(&mut client, id, "only there").unwrap();
    change_password(&mut client, id);
    drop(client);
    go_back(&folder, &old);
    (folder, id, slot)
}

pub(crate) fn take_copy(client: &mut Client<System>) -> Result<VaultId, Error> {
    let new = open_copy(&client.unsettled()?[0], OTHER)?;
    client.keep_restored(new)
}

/// Also in the list of what the second copy can have: then nobody knows which state is newer.
#[test]
fn a_damaged_database_with_another_state_leaves_both() {
    for table in ["sent", "copy", "draft"] {
        let (folder, id, _) = two_states(&NEW);
        let database = rusqlite::Connection::open(folder.file()).unwrap();
        let page: u32 = database
            .query_row(
                "SELECT rootpage FROM sqlite_schema WHERE name = ?",
                [table],
                |row| row.get(0),
            )
            .unwrap();
        database
            .execute_batch("PRAGMA journal_mode = DELETE")
            .unwrap();
        drop(database);
        let mut bytes = fs::read(folder.file()).unwrap();
        bytes[usize::try_from(page - 1).unwrap() * 4096..][..4096].fill(0xa5);
        fs::write(folder.file(), bytes).unwrap();
        for _ in 0..2 {
            let opened = Store::open(&folder.file()).err();
            assert_eq!(opened, Some(Error::DamagedDatabase));
        }
        Store::set_aside(&folder.file()).unwrap();
        assert!(!fs::exists(folder.0.join("vaults.db.copy.damaged-1")).unwrap());

        drop(Store::create(&folder.file()).unwrap());
        let mut client = folder.open();
        assert!(client.unsettled().unwrap()[0].here.is_some());
        take_copy(&mut client).unwrap();
        assert_eq!(names(&mut client, id), ["only here", "only there"]);
        drop(client);
        let second = folder.open().store.second().unwrap();
        assert!(second.others(id).unwrap().is_empty());
    }
}

#[test]
fn each_file_has_what_is_damaged_in_the_other() {
    let (folder, mut client, id) = device();
    add(&mut client, id, "a").unwrap();
    let (vault, _) = Vault::create(&mut System, &NEW, ClockReport::default()).unwrap();
    let other = client.keep(vault).unwrap();
    drop(client);
    for (name, vault) in [("vaults.db", id), ("vaults.db.copy", other)] {
        rusqlite::Connection::open(folder.0.join(name))
            .unwrap()
            .execute("UPDATE vault SET file = x'00' WHERE id = ?", [vault.0])
            .unwrap();
    }
    let opened = Store::open(&folder.file()).err();
    assert_eq!(opened, Some(Error::DamagedDatabase));
    Store::set_aside(&folder.file()).unwrap();
    let client = Client::new(Store::create(&folder.file()).unwrap(), System);
    let mut found: Vec<_> = client.unsettled().unwrap();
    found.sort_by_key(|lost| lost.vault != id);
    let found: Vec<_> = found.iter().map(|lost| lost.vault).collect();
    assert_eq!(found, [id, other]);
}

#[test]
fn a_damaged_second_copy_is_replaced_once_by_many() {
    let (folder, mut client, id) = device();
    let (vault, _) = Vault::create(&mut System, &NEW, ClockReport::default()).unwrap();
    let other = client.keep(vault).unwrap();
    drop(client);
    forget_database(&folder);
    drop(Store::create(&folder.file()).unwrap());
    let copy = folder.0.join("vaults.db.copy");
    rusqlite::Connection::open(&copy)
        .unwrap()
        .execute("UPDATE vault SET file = x'00' WHERE id = ?", [other.0])
        .unwrap();
    let bytes = fs::read(&copy).unwrap();
    for number in 1..=10 {
        fs::write(&copy, &bytes).unwrap();
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    start.wait();
                    drop(Store::open(&folder.file()).unwrap());
                });
            }
        });
        let lost = folder.open().unsettled().unwrap();
        assert_eq!(lost.len(), 1);
        assert_eq!(lost[0].vault, id);
        let aside = |number| folder.0.join(format!("vaults.db.copy.damaged-{number}"));
        assert!(fs::exists(aside(number)).unwrap());
        assert!(!fs::exists(aside(number + 1)).unwrap());
    }
}

#[test]
fn nobody_uses_the_second_copy_while_it_is_replaced() {
    let (folder, client, _) = device();
    drop(client);
    let alone = Alone::wait(&folder.file()).unwrap();
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| drop(folder.open()));
        std::thread::sleep(Duration::from_millis(300));
        assert!(!waiting.is_finished());
        drop(alone);
    });
}

#[test]
fn the_old_password_of_a_state_that_was_not_taken_is_gone_or_named() {
    for has_aside in [false, true] {
        let (folder, _, slot) = two_states(&NEW);
        if has_aside {
            fs::write(folder.0.join("vaults.db.damaged-1-wal"), &slot).unwrap();
        }
        let mut client = folder.open();
        take_copy(&mut client).unwrap();
        assert_eq!(take_notes(&mut client).old_access_left, has_aside);
        let has_slot = fs::read_dir(&folder.0).unwrap().any(|file| {
            let bytes = fs::read(file.unwrap().path()).unwrap();
            bytes.windows(32).any(|part| part == slot)
        });
        assert_eq!(has_slot, has_aside);
    }
}

#[test]
fn an_empty_file_is_a_damaged_second_copy() {
    let (folder, client, _) = device();
    drop(client);
    fs::write(folder.0.join("vaults.db.copy"), b"").unwrap();
    assert!(take_notes(&mut folder.open()).second_copy_damaged);
    assert!(fs::exists(folder.0.join("vaults.db.copy.damaged-1")).unwrap());
    assert!(!take_notes(&mut folder.open()).second_copy_damaged);
}

#[test]
fn a_strict_backup_with_another_password_does_not_count() {
    let new = NewVault {
        kit: Some(KitKind::Strict),
        ..NEW
    };
    let (folder, id, _) = two_states(&new);
    let mut client = folder.open();
    take_copy(&mut client).unwrap();
    assert_eq!(client.has_kit(id), Ok(true));
    assert_eq!(client.backup(id), Ok(None));
}

#[test]
fn a_second_copy_that_comes_back_asks_at_once() {
    let (folder, id, _) = two_states(&NEW);
    let [copy, away] = ["vaults.db.copy", "away"].map(|name| folder.0.join(name));
    fs::rename(&copy, &away).unwrap();
    fs::create_dir(&copy).unwrap();
    let mut client = folder.open();
    unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
    fs::remove_dir(&copy).unwrap();
    fs::rename(&away, &copy).unwrap();
    // It is saved, and nothing more is before the user has chosen.
    add(&mut client, id, "last").unwrap();
    assert!(!client.is_open(id));
    let typed = Typed::Password(PASSWORD);
    assert_eq!(unlock(&mut client, id, typed), Err(Error::TwoStates));
    take_copy(&mut client).unwrap();
    assert_eq!(names(&mut client, id), ["only here", "only there"]);
    let other = names_in_copies(&mut client, id).pop().unwrap();
    assert!(other.contains(&"last".to_owned()));
}

#[test]
fn only_one_process_chooses() {
    for _ in 0..10 {
        let (folder, id, _) = two_states(&NEW);
        let start = std::sync::Barrier::new(2);
        let take = || {
            skip_argon2id(true);
            let mut client = folder.open();
            let new = open_copy(&client.unsettled().unwrap()[0], OTHER).unwrap();
            start.wait();
            client.keep(new.vault)
        };
        let kept = std::thread::scope(|scope| {
            [scope.spawn(take), scope.spawn(take)].map(|thread| thread.join().unwrap())
        });
        assert!(kept.contains(&Ok(id)));
        assert!(kept.contains(&Err(Error::HasVault(id))));
    }
}

#[test]
fn what_is_left_of_a_database_keeps_its_name() {
    let (folder, client, _) = device();
    drop(client);
    for number in 1..=2 {
        forget_database(&folder);
        fs::write(folder.0.join("vaults.db-wal"), [number]).unwrap();
        Store::set_aside(&folder.file()).unwrap();
        drop(Store::create(&folder.file()).unwrap());
    }
    for number in 1..=2 {
        let aside = folder.0.join(format!("vaults.db.damaged-{number}-wal"));
        assert_eq!(fs::read(aside).unwrap(), [number]);
    }
    assert!(!folder.open().store.wipe());
}

fn place(client: &Client<System>, id: VaultId) -> crate::VaultPlace {
    let places = client.places().unwrap();
    places.into_iter().find(|place| place.id == id).unwrap()
}

#[test]
fn a_new_password_is_saved_unless_something_else_was_since() {
    let (folder, mut client, id) = device();
    let change = |client: &Client<System>| {
        let asked = client.ask(id).unwrap();
        let approval = asked.approve(Typed::Password(PASSWORD)).unwrap();
        asked.change_password(&mut System, approval, "another one for the test")
    };
    let changed = change(&client).unwrap();
    add(&mut folder.open_with(id), id, "meanwhile").unwrap();
    assert_eq!(client.take_password(changed), Err(Error::SavedSince));
    let changed = change(&client).unwrap();
    client.take_password(changed).unwrap();
    assert_eq!(names(&mut client, id), ["meanwhile"]);

    let mut client = folder.open();
    let wrong = unlock(&mut client, id, Typed::Password(PASSWORD));
    assert_eq!(wrong, Err(y3p_core::Error::WrongCredential.into()));
    unlock(&mut client, id, Typed::Password("another one for the test")).unwrap();
}

#[test]
fn a_fingerprint_opens_the_vault_until_there_is_a_new_password() {
    let (folder, mut client, id) = device();
    let new = |client: &mut Client<System>, password| {
        let asked = client.ask(id).unwrap();
        asked.new_fingerprint(&mut System, password).unwrap()
    };
    let first = new(&mut client, PASSWORD);
    client.keep_fingerprint(id, &first, b"sealed").unwrap();
    assert!(place(&client, id).has_fingerprint);

    let mut client = folder.open();
    assert_eq!(client.fingerprint(id), Ok(Some(b"sealed".to_vec())));
    let other = crate::FingerSecret::new([1; 64]);
    let wrong = Err(y3p_core::Error::WrongCredential.into());
    assert_eq!(client.open_with_fingerprint(id, &other), wrong);
    client.open_with_fingerprint(id, first.secret()).unwrap();
    let lock = client.lock_with_fingerprint(id, first.secret());
    assert!(lock.is_ok());

    let late = new(&mut client, PASSWORD);
    let asked = client.ask(id).unwrap();
    change_password(&mut client, id);
    assert_eq!(client.keep_fingerprint(id, &late, b"late"), wrong);
    // Also if the keys are made only after that.
    let later = asked.new_fingerprint(&mut System, PASSWORD).unwrap();
    assert_eq!(client.keep_fingerprint(id, &later, b"later"), wrong);
    assert!(!place(&client, id).has_fingerprint);
    client.lock(id);
    assert_eq!(client.open_with_fingerprint(id, first.secret()), wrong);
}

#[test]
fn a_removed_vault_can_come_back_until_it_is_erased() {
    let (folder, mut client, id) = device();
    add(&mut client, id, "one").unwrap();
    let Ok(Restored::New(backup)) = Vault::restore_backup(
        &mut System,
        client.start_backup(id).unwrap().file(),
        Credential::Password {
            password: PASSWORD,
            secret: &client.read(id, |vault, _| Ok(vault.secret())).unwrap(),
        },
        "Phone",
        ClockReport::default(),
    ) else {
        panic!();
    };
    client.show_name(id, true).unwrap();
    let before = place(&client, id);
    assert_eq!((before.number, before.name.as_deref()), (1, Some("Home")));
    assert_eq!(client.erase_vault(id), Err(Error::NoVault));

    client.remove_vault(id).unwrap();
    assert!(!client.is_open(id));
    assert_eq!(client.vaults(), Ok(vec![]));
    let closed = client.closed(id).map(drop);
    assert_eq!(closed, Err(Error::Removed));
    client.put_back_vault(id).unwrap();
    unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
    let revision = client.store.revision(id).unwrap();

    client.remove_vault(id).unwrap();
    client.erase_vault(id).unwrap();
    assert!(client.places().unwrap().is_empty());
    let mut client = folder.open();
    assert!(client.unsettled().unwrap().is_empty());
    assert!(take_notes(&mut client) == Notes::default());

    // The same vault again: whoever still has it open from before sees that it is another save.
    assert_eq!(client.keep(backup.vault), Ok(id));
    assert!(client.store.revision(id).unwrap() > revision);
    assert_eq!(place(&client, id).number, 2);
}

#[test]
fn a_removed_vault_changes_nowhere() {
    let (folder, mut client, id) = device();
    let mut other = folder.open_with(id);
    other.remove_vault(id).unwrap();
    let read = client.read(id, |vault, _| Ok(vault.name()));
    assert_eq!(read.err(), Some(Error::Removed));
    assert_eq!(add(&mut client, id, "late").err(), Some(Error::Removed));
    let backup = client.start_backup(id).err();
    assert_eq!(backup, Some(Error::Removed));

    other.put_back_vault(id).unwrap();
    add(&mut client, id, "again").unwrap();
    other.remove_vault(id).unwrap();
    other.erase_vault(id).unwrap();
    assert_eq!(add(&mut client, id, "late").err(), Some(Error::NoVault));
}

#[test]
fn a_vault_that_cannot_be_removed_stays_open() {
    let (_folder, mut client, id) = device();
    let refuse = "CREATE TEMP TRIGGER refuse BEFORE UPDATE OF removed_at ON vault
        BEGIN SELECT raise(ABORT, 'on purpose'); END";
    client.store.connection.execute_batch(refuse).unwrap();
    assert!(client.remove_vault(id).is_err());
    assert!(client.is_open(id));
}

#[test]
fn the_shown_name_is_always_the_one_of_now() {
    let (folder, mut client, id) = device();
    let rename = |client: &mut Client<System>, name: &str| {
        client
            .change(id, None, |vault, env| vault.rename_vault(env, name))
            .unwrap();
        place(client, id).name
    };
    assert_eq!(rename(&mut client, "Work"), None);
    client.show_name(id, true).unwrap();
    assert_eq!(place(&client, id).name.as_deref(), Some("Work"));
    let mut other = folder.open_with(id);
    assert_eq!(rename(&mut other, "Office").as_deref(), Some("Office"));
    client.show_name(id, false).unwrap();
    assert_eq!(rename(&mut client, "Home"), None);
}

#[test]
fn remembers_what_belongs_to_this_device() {
    let (folder, mut client, id) = device();
    for value in [Some("fr"), None, Some("de")] {
        let value = value.map(str::to_owned);
        client.save_settings(&[("language", value)]).unwrap();
    }
    for _ in 0..3 {
        client.count_try(id, false).unwrap();
    }
    client.password_typed(id).unwrap();
    let mut client = folder.open();
    assert_eq!(client.settings().unwrap()["language"], "de");
    assert_eq!(place(&client, id).tries, 3);
    assert!(place(&client, id).typed_at_ms > 0);
    client.count_try(id, true).unwrap();
    assert_eq!(place(&client, id).tries, 0);
}

#[test]
fn a_browser_and_a_linked_app_share_a_saved_passkey() {
    let (folder, mut client, id) = device();
    let page = Ceremony {
        rp_id: "example.com",
        origin: "https://login.example.com/",
        top_origin: None,
        challenge: b"register",
        open_vault_verifies: true,
        backed_up: false,
        prf: Some(PrfInputs {
            first: b"one",
            second: None,
        }),
    };
    let hash = &[7; 32];
    for supplied in [None, Some(hash)] {
        let other = Ceremony {
            rp_id: "github.io",
            origin: "https://alex.github.io/",
            ..page
        };
        assert!(browser_request(other, supplied).is_none());
    }
    let (entry, made) = client
        .change(id, None, |vault, env| {
            let request = browser_request(page, Some(hash)).unwrap();
            let user = NewSitePasskey {
                user_handle: b"1",
                user_name: "alex",
                display_name: "Alex",
            };
            vault.create_site_passkey(env, vec![], request, &user, None)
        })
        .unwrap();
    assert!(made.client_data.is_empty());
    assert!(made.prf.is_some());
    drop(client);
    let mut client = folder.open();
    unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
    let app = AppCeremony {
        rp_id: page.rp_id,
        challenge: b"sign in",
        certificate: &[2; 32],
        open_vault_verifies: true,
        backed_up: false,
        prf: page.prf,
    };
    let links = serde_json::json!([{
        "relation": ["delegate_permission/common.get_login_creds"],
        "target": {
            "namespace": "android_app",
            "package_name": "com.example",
            "sha256_cert_fingerprints": [("01:".repeat(31) + "01")],
        },
    }])
    .to_string();
    let request =
        |package: &str, history: &[[u8; 32]]| app_request(app, package, history, links.as_bytes());
    let history = &[[1; 32], [2; 32]];
    assert!(request("com.other", history).is_none());
    assert!(request("com.example", &[[1; 32]]).is_none());
    assert!(request("com.example", &[[2; 32]]).is_none());
    let mut sign = |asked| {
        client
            .read(id, |vault, _| {
                vault.sign_in(&mut System, entry, asked, None)
            })
            .unwrap()
    };
    let signed = sign(request("com.example", history).unwrap());
    assert_eq!(signed.credential_id, made.credential_id);
    assert_eq!(signed.user_handle, b"1");
    assert_eq!(signed.prf, made.prf);
    let data: Value = serde_json::from_slice(&signed.client_data).unwrap();
    assert_eq!(
        data["origin"],
        "android:apk-key-hash:AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI"
    );
    let page = Ceremony {
        challenge: b"sign in",
        ..page
    };
    let frame = Ceremony {
        top_origin: Some("https://shop.example.com/"),
        ..page
    };
    assert!(browser_request(frame, Some(hash)).is_none());
    let signed = sign(browser_request(frame, None).unwrap());
    let data: Value = serde_json::from_slice(&signed.client_data).unwrap();
    assert_eq!(data["origin"], "https://login.example.com");
    assert_eq!(data["topOrigin"], "https://shop.example.com");
    assert_eq!(signed.prf, made.prf);
    let signed = sign(browser_request(page, Some(hash)).unwrap());
    assert!(signed.client_data.is_empty());
    assert_eq!(signed.prf, made.prf);
}
