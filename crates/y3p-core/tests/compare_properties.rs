//! Bringing back everything from another copy of a vault, and what a backup lacks, over random
//! histories of two devices.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

use proptest::collection::vec;
use proptest::prelude::*;
use y3p_core::cbor::Value;
use y3p_core::crypto::{HashSetting, VaultKey};
use y3p_core::test_tools::{take_shortcuts, test_snapshot};
use y3p_core::{
    Answers, ChangedSince, ClockReport, Credential, Difference, Edit, Entry, EntryId, EntryType,
    Env, Error, Field, HistoryField, ItemKey, Join, Lock, Locks, NewVault, Pick, RoundOutcome,
    Saved, Shared, StoredFile, Vault,
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const START: u64 = 1_798_761_600_000;

const PASSWORD: &str = "horse-battery";

/// A clock, and random bytes that never repeat.
struct Machine {
    now: u64,
    random: u64,
}

impl Env for Machine {
    fn now_ms(&self) -> u64 {
        self.now
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        for chunk in out.chunks_mut(8) {
            self.random += 1;
            // Spread over all bytes, because ids are compared by their first ones.
            let bytes = self
                .random
                .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                .to_be_bytes();
            chunk.clone_from_slice(&bytes[..chunk.len()]);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Edit(u8),
    Add,
    Trash,
    Restore,
    Erase,
    Clear,
    /// Merges what the other device has now.
    Merge,
    /// Goes on with the copy, and takes everything from it that is not here.
    BringBack,
}

/// Who does it, with which entry and value.
type Move = (bool, Step, usize, u8);

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        10 => (0..10_u8).prop_map(Step::Edit),
        1 => Just(Step::Add),
        3 => Just(Step::Trash),
        2 => Just(Step::Restore),
        3 => Just(Step::Erase),
        1 => Just(Step::Clear),
        4 => Just(Step::Merge),
        1 => Just(Step::BringBack),
    ]
}

fn moves() -> impl Strategy<Value = Vec<Move>> {
    vec((any::<bool>(), step(), 0..3_usize, 0..4_u8), 0..40)
}

/// One change, from few values, so that they are often the same on both devices.
fn edit(field: u8, value: u8) -> Edit {
    let text = ["", "a", "b", "c"][usize::from(value)].to_owned();
    let or_none = (value > 0).then(|| text.clone().into());
    match field {
        0 => Edit::Name(text.into()),
        1 => Edit::Account(or_none),
        2 => Edit::Icon(or_none),
        3 => Edit::IconHue((value > 0).then_some(value.into())),
        4 => Edit::Notes(text.into()),
        5 => Edit::AddWebsite {
            address: format!("https://{}.example", value % 2).into(),
            subdomains: value > 1,
        },
        6 => Edit::RemoveWebsite(format!("https://{}.example", value % 2).into()),
        _ => Edit::Password(text.into()),
    }
}

struct Device {
    vault: Vault,
    saved: Option<Saved>,
    env: Machine,
}

impl Device {
    /// Saves, and says that others get the file. Otherwise the device would take itself for a
    /// copy when it hears of that file.
    fn save(&mut self) -> Vec<u8> {
        let mut saved = self.vault.seal(&mut self.env, self.saved.as_ref()).unwrap();
        self.vault.confirm_saved(&saved).unwrap();
        saved.state = self.vault.export_started(&saved).unwrap();
        self.vault.confirm_saved(&saved).unwrap();
        self.saved.insert(saved).file.clone()
    }

    /// The same device, opened again from what it saved last.
    fn reopened(&self) -> Self {
        let key = VaultKey::from_bytes(self.vault.key().as_bytes()).unwrap();
        let place = (self.vault.id(), self.vault.device());
        let (saved, clock) = (self.saved.clone().unwrap(), ClockReport::default());
        let vault = Vault::unlock(&self.env, &saved, place, Credential::Key(&key), clock);
        Self {
            vault: vault.unwrap(),
            saved: Some(saved),
            env: Machine { ..self.env },
        }
    }

    fn merge(&mut self, other: &Vault, file: &[u8]) {
        let files = [StoredFile {
            device: other.device(),
            bytes: file,
        }];
        self.save();
        let round = self
            .vault
            .prepare_round(&mut self.env, &files, None, Answers::default());
        let mut round = round.unwrap();
        assert_eq!(*round.outcome(), RoundOutcome::Complete);
        self.vault
            .finish_round(&mut round, self.saved.as_ref())
            .unwrap();
    }

    fn bring_all_back(&mut self, file: &[u8]) {
        let copy = self.vault.open_copy(file).unwrap();
        let found = self.vault.compare(&copy, Locks::default()).unwrap();
        assert!(found.iter().all(|found| found.can_take));
        if !found.is_empty() {
            let pick = |id| Pick { id, fields: None };
            let picks: Vec<_> = found.iter().map(|found| pick(found.id)).collect();
            self.vault
                .bring_back(&mut self.env, &copy, &picks, Locks::default())
                .unwrap();
        }
        assert_eq!(self.vault.compare(&copy, Locks::default()).unwrap(), []);
    }

    fn lock_key(&self) -> Lock {
        let secret = &self.vault.secret();
        let credential = Credential::Password {
            password: PASSWORD,
            secret,
        };
        self.vault.open_lock(credential, None).unwrap()
    }

    /// Puts the extra lock on those of the live entries for which this is true. Gives them.
    fn lock(&mut self, is_chosen: [bool; 3]) -> Vec<EntryId> {
        let key = self.lock_key();
        self.env.now += 1;
        let list = self.vault.list().into_iter();
        let live = list.filter(|entry| entry.in_trash.is_none());
        let chosen = live.zip(is_chosen.into_iter().cycle());
        let ids: Vec<_> = chosen
            .filter_map(|(entry, is_chosen)| is_chosen.then_some(entry.id))
            .collect();
        for id in &ids {
            let entry = key.entry(*id);
            self.vault.lock_entry(&mut self.env, &entry).unwrap();
        }
        ids
    }

    fn act(&mut self, step: Step, number: usize, value: u8) {
        self.env.now += 1;
        let (vault, env) = (&mut self.vault, &mut self.env);
        let list = vault.list();
        let is_in_trash = matches!(step, Step::Restore | Step::Erase);
        let ids = list
            .iter()
            .filter(|entry| entry.in_trash.is_some() == is_in_trash);
        let ids: Vec<EntryId> = ids.map(|entry| entry.id).collect();
        let id = ids.get(number).copied();
        match (step, id) {
            (Step::Add, _) => {
                let edits = vec![edit(9, value)];
                vault.add_entry(env, EntryType::Password, edits).unwrap();
            }
            (Step::Edit(field), Some(id)) => {
                match vault.edit(env, id, vec![edit(field, value)]) {
                    // A website that is not there.
                    Ok(()) | Err(Error::NotFound) => {}
                    Err(error) => panic!("{error:?}"),
                }
            }
            (Step::Trash, Some(id)) => vault.trash(env, id).unwrap(),
            (Step::Restore, Some(id)) => vault.restore(env, id).unwrap(),
            (Step::Erase, Some(id)) => vault.erase(env, id).unwrap(),
            (Step::Clear, Some(id)) => {
                let field = HistoryField::Password;
                vault.clear_history(env, id, field).unwrap();
            }
            _ => {}
        }
    }
}

/// Two devices with the same two entries. The clock of the second one can be ahead.
fn two_devices(ahead_ms: u64) -> [Device; 2] {
    take_shortcuts();
    let mut env = Machine {
        now: START,
        random: 0,
    };
    let new = NewVault {
        password: PASSWORD,
        setting: HashSetting::LowMemory,
        vault_name: "Home",
        device_name: "A",
        kit: None,
    };
    let clock = ClockReport::default();
    let (mut vault, _) = Vault::create(&mut env, &new, clock).unwrap();
    for value in [1, 2] {
        let edits = vec![edit(0, value), edit(9, value)];
        vault
            .add_entry(&mut env, EntryType::Password, edits)
            .unwrap();
    }
    let mut first = Device {
        vault,
        saved: None,
        env,
    };
    let file = first.save();
    let key = VaultKey::from_bytes(first.vault.key().as_bytes()).unwrap();
    let mut env = Machine {
        now: START + ahead_ms,
        random: 1 << 32,
    };
    let join = Join {
        vault: first.vault.id(),
        device: None,
        files: &[StoredFile {
            device: first.vault.device(),
            bytes: &file,
        }],
        listed: None,
        credential: Credential::Key(&key),
        device_name: "B",
        pairing: None,
    };
    let second = Device {
        vault: Vault::join(&mut env, &join, clock).unwrap().vault,
        saved: None,
        env,
    };
    [first, second]
}

/// Every value of an entry that is in use and not empty, with its field and website.
fn values(entry: &Entry) -> Vec<(u64, Option<&ItemKey>, &Value)> {
    let mut all = vec![];
    for (number, field) in &entry.fields {
        match field {
            Field::Single(_, value) => all.push((*number, None, value)),
            Field::History(history) => {
                let current = history.current();
                all.extend(current.map(|(_, version)| (*number, None, &version.value)));
            }
            Field::Items(items) => {
                let items = items.iter();
                all.extend(items.map(|(key, (_, value))| (*number, Some(key), value)));
            }
            Field::Mark(_) => panic!("an entry has no marks"),
        }
    }
    all.retain(|(_, _, value)| **value != Value::Null && **value != Value::Text(String::new()));
    all
}

/// Whether each entry that is live in the copy is live here, with every value that the copy
/// has. If `is_whole`, also with nothing more, except for what cannot be written as empty.
fn assert_has(here: &Shared, there: &Shared, is_whole: bool) {
    for (id, theirs) in &there.entries {
        if theirs.in_trash() {
            continue;
        }
        let ours = &here.entries[id];
        assert!(!ours.in_trash(), "{id:?} is in the trash");
        let (ours, theirs) = (values(ours), values(theirs));
        for value in &theirs {
            assert!(ours.contains(value), "{id:?} lacks field {}", value.0);
        }
        for value in ours.iter().filter(|_| is_whole) {
            let stays = matches!(value.0, 1 | 5..=8);
            assert!(
                stays || theirs.contains(value),
                "{id:?} still has {}",
                value.0
            );
        }
    }
}

/// The values of all versions of a history.
fn versions(history: &Field) -> Vec<Value> {
    let versions = history.to_value().into_array().unwrap().pop();
    let versions = versions.unwrap().into_array().unwrap().into_iter();
    versions
        .map(|version| version.into_array().unwrap().swap_remove(1))
        .collect()
}

/// Every secret of the copy that nothing had replaced there is in some version here, also if the
/// copy has the entry in the trash.
fn assert_has_secrets(here: &Shared, there: &Shared) {
    for (id, theirs) in &there.entries {
        let ours = &here.entries[id];
        for (number, field) in &theirs.fields {
            let Field::History(history) = field else {
                continue;
            };
            let held = ours.fields.get(number).map(versions).unwrap_or_default();
            for (_, version) in history.unreplaced() {
                let is_empty = version.value == Value::Text(String::new());
                assert!(
                    is_empty || held.contains(&version.value),
                    "{id:?} lacks a secret"
                );
            }
        }
    }
}

/// Every value that nothing had replaced is still somewhere in its history.
fn assert_keeps(before: &Shared, after: &Shared) {
    for (id, entry) in &before.entries {
        for (number, field) in &entry.fields {
            let Field::History(old) = field else {
                continue;
            };
            let new = versions(&after.entries[id].fields[number]);
            for (_, version) in old.unreplaced() {
                assert!(new.contains(&version.value), "{id:?} lost a value");
            }
        }
    }
}

fn run(devices: &mut [Device; 2], moves: Vec<Move>) {
    for (is_second, step, number, value) in moves {
        let (me, other) = (usize::from(is_second), usize::from(!is_second));
        match step {
            Step::Merge | Step::BringBack => {
                let file = devices[other].save();
                let [first, second] = &mut *devices;
                let (me, other) = if is_second {
                    (second, first)
                } else {
                    (first, second)
                };
                if matches!(step, Step::Merge) {
                    me.merge(&other.vault, &file);
                } else {
                    me.bring_all_back(&file);
                }
            }
            _ => devices[me].act(step, number, value),
        }
    }
}

/// Whether this copy of an entry has every version of a secret that the other one has.
fn has_versions_of(there: &Entry, here: &Entry) -> bool {
    let mut fields = here.fields.iter();
    fields.all(|(number, field)| {
        let Field::History(_) = field else {
            return true;
        };
        let held = there.fields.get(number).map(versions).unwrap_or_default();
        let mut versions = versions(field).into_iter();
        versions.all(|version| held.contains(&version))
    })
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: if cfg!(target_arch = "wasm32") { 64 } else { 512 },
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// What came back is the same as in the copy, and stays so when the device that made the
    /// copy merges it, or is merged, or when a new one reads both.
    #[test]
    fn everything_comes_back_and_stays(moves in moves(), is_ahead: bool) {
        let mut devices = two_devices(if is_ahead { 40_000_000 } else { 0 });
        run(&mut devices, moves);
        let [mut here, mut other] = devices;
        let file = other.save();
        let there = test_snapshot(&other.vault).0;
        let before = test_snapshot(&here.vault).0;
        here.bring_all_back(&file);
        let after = test_snapshot(&here.vault).0;
        assert_has(&after, &there, true);
        assert_has_secrets(&after, &there);
        assert_keeps(&before, &after);

        let ours = here.save();
        let mut merging = here.reopened();
        merging.merge(&other.vault, &file);
        assert_has(&test_snapshot(&merging.vault).0, &there, false);
        let mut merged = other.reopened();
        merged.merge(&here.vault, &ours);
        assert_has(&test_snapshot(&merged.vault).0, &there, false);
        prop_assert!(test_snapshot(&merging.vault).0.entries == test_snapshot(&merged.vault).0.entries);
    }

    /// With the keys, a comparison finds the same as if nothing were locked. Everything comes back
    /// all the same, and what is locked on one side is so here afterwards, with all of its secrets.
    #[test]
    fn locks_change_no_comparison(
        moves in moves(),
        is_ahead: bool,
        ours: [bool; 3],
        theirs: [bool; 3],
    ) {
        let mut devices = two_devices(if is_ahead { 40_000_000 } else { 0 });
        run(&mut devices, moves);
        let [mut here, mut other] = devices;
        let file = other.save();
        let copy = here.vault.open_copy(&file).unwrap();
        let plain = here.vault.compare(&copy, Locks::default()).unwrap();

        let mut locked = other.lock(theirs);
        locked.extend(here.lock(ours));
        let copy = here.vault.open_copy(&other.save()).unwrap();
        let key = here.lock_key();
        let locks = Locks { here: Some(&key), there: Some(&key) };
        let found = here.vault.compare(&copy, locks).unwrap();
        let parts = |found: Vec<Difference>| -> Vec<_> {
            let found = found.into_iter();
            found.map(|found| (found.id, found.here, found.fields, found.can_take)).collect()
        };
        let picks: Vec<_> = found.iter().map(|found| Pick { id: found.id, fields: None }).collect();
        prop_assert_eq!(parts(found), parts(plain));

        if !picks.is_empty() {
            let result = here.vault.bring_back(&mut here.env, &copy, &picks, locks);
            prop_assert_eq!(result, Ok(()));
        }
        prop_assert_eq!(here.vault.compare(&copy, locks), Ok(vec![]));
        for entry in here.vault.list() {
            // What only the other device had locked is so here if it was brought back.
            let is_picked = picks.iter().any(|pick| pick.id == entry.id);
            if locked.contains(&entry.id) && is_picked {
                prop_assert!(entry.locked, "{:?} is not locked", entry.id);
            }
            prop_assert!(!entry.partly_locked, "{:?} is partly locked", entry.id);
        }
    }

    /// Nobody has a new secret because of the lock: the last backup lacks another change of each
    /// entry that was locked, and nothing if only its secrets were sealed.
    #[test]
    fn locking_is_no_new_secret_for_a_backup(moves in moves(), is_chosen: [bool; 3]) {
        let mut devices = two_devices(0);
        run(&mut devices, moves);
        let device = &mut devices[0];
        let file = device.save();
        let mark = device.vault.mark_of(&file).unwrap();
        let locked = device.lock(is_chosen);
        let expected = ChangedSince { important: vec![], others: locked.len() };
        prop_assert_eq!(device.vault.changed_since(&mark), Ok(expected));

        // Sealing the copy changes no stamp, so it has the same mark.
        let key = device.lock_key();
        let mut copy = file;
        for id in &locked {
            let entry = key.entry(*id);
            if let Some(sealed) = device.vault.seal_copy(&mut device.env, &[&entry], &copy).unwrap() {
                copy = sealed;
            }
        }
        prop_assert_eq!(device.vault.mark_of(&copy).unwrap(), mark);
    }

    /// Nothing that a live entry has now, and its backup has not, goes without a word.
    #[test]
    fn what_a_backup_lacks_is_named(before in moves(), after in moves(), is_ahead: bool) {
        let mut devices = two_devices(if is_ahead { 40_000_000 } else { 0 });
        run(&mut devices, before);
        let file = devices[0].save();
        let backup = test_snapshot(&devices[0].vault).0;
        let mark = devices[0].vault.mark_of(&file).unwrap();
        prop_assert_eq!(devices[0].vault.changed_since(&mark), Ok(ChangedSince::default()));
        run(&mut devices, after);

        let found = devices[0].vault.changed_since(&mark).unwrap();
        let mut others = 0;
        for (id, entry) in test_snapshot(&devices[0].vault).0.entries {
            let is_important = found.important.contains(&id);
            if entry.in_trash() {
                prop_assert!(!is_important);
                continue;
            }
            let there = backup.entries.get(&id).filter(|entry| !entry.in_trash());
            let has_secrets = there.is_some_and(|there| has_versions_of(there, &entry));
            prop_assert!(has_secrets || is_important, "{:?} lacks a secret", id);
            if !is_important && there.map(values) != Some(values(&entry)) {
                others += 1;
            }
        }
        prop_assert!(others <= found.others, "{} of {}", found.others, others);
    }
}
