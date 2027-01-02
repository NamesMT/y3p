//! What the user hears before a new database is made, and the files that were put aside.

use super::*;
use crate::{DamagedVault, Fate, damaged_files, drop_damaged_file};

fn spoil(folder: &Folder, name: &str, id: VaultId) {
    let database = rusqlite::Connection::open(folder.0.join(name)).unwrap();
    database
        .execute("UPDATE vault SET file = x'00' WHERE id = ?", [id.0])
        .unwrap();
}

fn fates(folder: &Folder) -> Vec<DamagedVault> {
    let damage = Store::damage(&folder.file()).unwrap();
    assert!(damage.is_list_whole);
    damage.vaults
}

#[test]
fn says_what_each_vault_loses() {
    let (folder, mut client, whole) = device();
    let new = |client: &mut Client<System>| {
        let (vault, _) = Vault::create(&mut System, &NEW, ClockReport::default()).unwrap();
        client.keep(vault).unwrap()
    };
    let [same, older, gone] = [new(&mut client), new(&mut client), new(&mut client)];
    client.show_name(older, true).unwrap();
    assert_eq!(
        Store::damage(&folder.file()).err(),
        Some(Error::HasDatabase)
    );
    // The last change did not reach the second copy.
    let [copy, away] = ["vaults.db.copy", "away"].map(|name| folder.0.join(name));
    fs::rename(&copy, &away).unwrap();
    fs::create_dir(&copy).unwrap();
    add(&mut client, older, "last").unwrap();
    drop(client);
    fs::remove_dir(&copy).unwrap();
    fs::rename(&away, &copy).unwrap();
    for id in [same, older, gone] {
        spoil(&folder, "vaults.db", id);
    }
    let database = rusqlite::Connection::open(&copy).unwrap();
    database
        .execute("DELETE FROM vault WHERE id = ?", [gone.0])
        .unwrap();
    drop(database);

    for _ in 0..2 {
        let found = fates(&folder);
        let fate = |id| found.iter().find(|vault| vault.id == id).unwrap();
        assert!(matches!(fate(whole).fate, Fate::Kept { .. }));
        assert!(matches!(fate(same).fate, Fate::Kept { .. }));
        assert!(matches!(fate(older).fate, Fate::LacksLast { .. }));
        assert_eq!(fate(older).name.as_deref(), Some("Home"));
        assert_eq!(fate(gone).fate, Fate::Lost);
        assert_eq!(fate(gone).number, Some(4));
    }

    Store::set_aside(&folder.file()).unwrap();
    let client = Client::new(Store::create(&folder.file()).unwrap(), System);
    let left: Vec<_> = client.unsettled().unwrap();
    assert_eq!(left.len(), 3);
    assert!(left.iter().all(|left| left.vault != gone));
}

#[test]
fn says_that_it_does_not_know_all_vaults() {
    let (folder, client, id) = device();
    drop(client);
    forget_database(&folder);
    fs::write(folder.file(), b"no database at all").unwrap();
    for _ in 0..2 {
        let damage = Store::damage(&folder.file()).unwrap();
        assert!(!damage.is_list_whole);
        assert_eq!(damage.vaults[0].id, id);
        assert!(matches!(damage.vaults[0].fate, Fate::Kept { .. }));
        // The same for one that is gone
        forget_database(&folder);
    }
}

#[test]
fn a_damaged_file_stays_until_the_user_deletes_it() {
    let (folder, mut client, id) = device();
    for name in ["vaults.db.damaged-1", "vaults.db.damaged-3-wal"] {
        fs::write(folder.0.join(name), b"1234").unwrap();
    }
    fs::write(folder.0.join("vaults.db.copy.damaged-2"), b"12").unwrap();
    fs::write(folder.0.join("vaults.db.damaged-4-other"), b"12").unwrap();
    let all = damaged_files(&folder.file()).unwrap();
    let all: Vec<_> = { all.iter() }
        .map(|file| (file.is_copy, file.number, file.bytes))
        .collect();
    assert_eq!(all, [(false, 1, 4), (false, 3, 4), (true, 2, 2)]);

    drop_damaged_file(&folder.file(), false, 1).unwrap();
    change_password(&mut client, id);
    assert!(client.notes().old_access_left);
    // The next one takes no name of another.
    drop(client);
    fs::write(folder.file(), b"no database at all").unwrap();
    Store::set_aside(&folder.file()).unwrap();
    let all = damaged_files(&folder.file()).unwrap();
    let numbers: Vec<_> = all.iter().map(|file| file.number).collect();
    assert_eq!(numbers, [3, 4, 2]);
    for file in all {
        drop_damaged_file(&folder.file(), file.is_copy, file.number).unwrap();
    }
    assert!(damaged_files(&folder.file()).unwrap().is_empty());
}

/// Also if the app ends before they have read it
#[test]
fn notes_stay_until_they_were_read() {
    let (folder, client, _) = device();
    drop(client);
    fs::write(folder.0.join("vaults.db.copy"), b"").unwrap();
    drop(folder.open());
    for _ in 0..2 {
        assert!(folder.open().notes().second_copy_damaged);
    }
    folder.open().notes_read().unwrap();
    assert_eq!(folder.open().notes(), Notes::default());
}

#[test]
fn devices_that_came_back_are_named_until_it_was_read() {
    let (folder, mut client, id) = device();
    let backup = client.start_backup(id).unwrap().file().to_vec();
    let secret = client.read(id, |vault, _| Ok(vault.secret())).unwrap();
    client.remove_vault(id).unwrap();
    client.erase_vault(id).unwrap();
    let credential = Credential::Password {
        password: PASSWORD,
        secret: &secret,
    };
    let clock = ClockReport::default();
    let restored = Vault::restore_backup(&mut System, &backup, credential, "Tablet", clock);
    let Ok(Restored::New(mut new)) = restored else {
        panic!()
    };
    // As if the first one had been removed in the backup
    let devices = new.vault.devices();
    new.not_removed = { devices.iter() }
        .filter(|device| &**device.name == "Phone")
        .map(|device| device.id)
        .collect();
    client.keep_restored(*new).unwrap();
    assert_eq!(client.came_back(id).unwrap(), ["Phone"]);
    add(&mut client, id, "a").unwrap();
    let mut client = folder.open_with(id);
    assert_eq!(client.came_back(id).unwrap(), ["Phone"]);
    client.came_back_read(id).unwrap();
    assert!(client.came_back(id).unwrap().is_empty());
}
