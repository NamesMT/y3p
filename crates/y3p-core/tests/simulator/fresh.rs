//! Fresh keys (section 14 of merging). Devices that did not finish their syncs stop using the
//! old vault. One of them copies everything into a new one, with the ids kept. The others join
//! that one, and bring back what only their old vault has, while all go on with it.

use std::rc::Rc;

use y3p_core::cbor::Value;
use y3p_core::test_tools::test_snapshot;
use y3p_core::{Credential, Shared, Vault};

use crate::client::NOW;
use crate::oracle::{place, unreplaced, versions};
use crate::profiles::{FRESH_KEYS, OLD_VAULT};
use crate::user::FIELDS;
use crate::world::{At, Disk, World};

/// The vault that a device had before, which it only reads now.
pub struct OldVault {
    vault: Vault,
    pub shared: Rc<Shared>,
    /// The number of the device in the new world.
    device: usize,
    /// Everything that is only in it was brought back.
    is_done: bool,
}

pub fn run(seed: u64) -> World {
    let mut old = World::new(&OLD_VAULT, seed);
    old.start();
    for _ in 0..OLD_VAULT.steps {
        old.act();
    }
    let mut world = old.start_fresh();
    for _ in 0..FRESH_KEYS.steps {
        world.act();
    }
    world.calm = true;
    world.bring_the_rest();
    world.settle();
    world.check_end();
    world.check_old_vaults();
    world
}

impl World {
    /// Every device that is left opens what it has saved. The first one that was not removed
    /// makes the new vault.
    fn start_fresh(&mut self) -> World {
        let mut vaults = vec![];
        for device in 0..self.devices.len() {
            let at = At { device, tab: 0 };
            let Some(Disk { saved, place }) = self.disk(at).cloned() else {
                continue;
            };
            if self.devices[device].gone {
                continue;
            }
            let (env, report) = (self.machine(device), self.clock_report(at));
            let place = (self.vault, place);
            let vault = Vault::unlock(&env, &saved, place, Credential::Key(&self.key), report);
            vaults.push(vault.unwrap());
        }
        let first = vaults.iter().position(|vault| !vault.is_removed());
        vaults.swap(0, first.unwrap_or(0));

        // Never the same random ids as in the old one.
        let mut world = World::second(&FRESH_KEYS, self.random.next());
        world.seed = self.seed;
        world.time = self.time;
        world.calm = true;
        let first = At { device: 0, tab: 0 };
        world.open(first);
        let from = world.oracle.edits.len();
        let source = &vaults[0];
        let copied = world.change(first, "copies the old vault".to_owned(), |vault, env| {
            source.copy_to(env, vault, None, true, true)
        });
        assert_eq!(copied.refused, []);
        let after = test_snapshot(world.vault(first)).0;
        let tab = &mut world.devices[0].tabs[0];
        world.oracle.copied(&mut tab.knows, from, &after);
        world.save(first);
        world.sync(first, NOW);
        for (number, vault) in vaults.into_iter().enumerate() {
            let at = if number == 0 {
                first
            } else {
                let new = world.add_device(world.new_name());
                world.join(new, None);
                world.sync(new, NOW);
                new
            };
            world.old_ones.push(OldVault {
                shared: Rc::new(test_snapshot(&vault).0),
                vault,
                device: at.device,
                is_done: number == 0,
            });
        }
        world.calm = false;
        world
    }

    /// The user compares with the old vault of this device, and takes some or all of it.
    pub fn bring_from_old(&mut self, at: At, is_all: bool) {
        let mine = |old: &OldVault| old.device == at.device;
        let Some(number) = self.old_ones.iter().position(mine) else {
            return;
        };
        let old = &self.old_ones[number];
        let (copy, shared) = (old.vault.as_copy(), Rc::clone(&old.shared));
        self.say(at.device, "compares with its old vault");
        if is_all {
            let before = test_snapshot(self.vault(at)).0;
            self.bring_back_from(at, (&copy, &shared, None), World::pick_all);
            let after = test_snapshot(self.vault(at)).0;
            let missing = self.missing_from(&[before, after], &shared);
            self.must(missing);
            // A tab that closes now would lose it all, and the user would look again.
            self.save(at);
            self.old_ones[number].is_done = true;
            self.oracle
                .count("everything brought back from an old vault");
        } else {
            self.bring_back_from(at, (&copy, &shared, None), World::pick_some);
        }
    }

    /// Whoever has not brought back everything does it now.
    fn bring_the_rest(&mut self) {
        for number in 0..self.old_ones.len() {
            let old = &self.old_ones[number];
            let at = At {
                device: old.device,
                tab: 0,
            };
            if !old.is_done {
                self.open(at);
                self.bring_from_old(at, true);
                self.save(at);
            }
        }
    }

    /// Whether this vault has every secret of the old one that was in use there or shown as
    /// changed on two devices. One that was here is not brought back: what is written may then
    /// clear it, as the oldest version.
    fn missing_from(&self, here: &[Shared; 2], old: &Shared) -> Result<(), String> {
        for (id, entry) in &old.entries {
            let ours = here.iter().filter_map(|here| here.entries.get(id));
            let ours: Vec<_> = ours.collect();
            for (_, field, _) in FIELDS {
                let held = ours.iter().filter_map(|entry| entry.fields.get(&field));
                let held: Vec<Value> = held.flat_map(versions).map(|(_, value)| value).collect();
                for value in values_in_use(entry.fields.get(&field)) {
                    if !held.contains(&value) {
                        let places = [&here[1], old].map(|vault| place(vault, id));
                        return Err(format!(
                            "{value:?} of {id:?} was not brought back: {places:?}"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Each of these secrets came into the new vault. What happened to it there is for the
    /// oracle to say.
    fn check_old_vaults(&mut self) {
        for old in &self.old_ones {
            for (id, entry) in &old.shared.entries {
                for (_, field, _) in FIELDS {
                    for value in values_in_use(entry.fields.get(&field)) {
                        assert!(
                            self.oracle.was_written(*id, field, &value),
                            "{value:?} of {id:?} is only in the old vault: {}",
                            place(&old.shared, id)
                        );
                    }
                }
            }
        }
    }
}

/// The current value of a history, and those that nothing has replaced. No empty ones.
fn values_in_use(history: Option<&y3p_core::Field>) -> Vec<Value> {
    let Some(history) = history else {
        return vec![];
    };
    let mut values: Vec<_> = versions(history).pop().into_iter().collect();
    values.extend(unreplaced(history));
    let values = values.into_iter().map(|(_, value)| value);
    values
        .filter(|value| *value != Value::Text(String::new()))
        .collect()
}
