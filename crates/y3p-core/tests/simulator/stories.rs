//! Short sequences that random runs seldom reach, with the same client and the same oracle.
//! What the oracle finds at the end counts too, not only what is asserted here.

use std::rc::Rc;

use y3p_core::cbor::{Value, encode};
use y3p_core::crypto::{SecretKey, VaultKey};
use y3p_core::test_tools::test_snapshot;
use y3p_core::{
    ClockCheck, Credential, DeviceId, Edit, EntryId, EntrySummary, Error, HistoryField, Locks,
    Pick, Report, Stamp,
};

use crate::client::{NOW, Sync};
use crate::oracle::versions;
use crate::profiles::{Action, DIRECTED, STORAGE};
use crate::user::run;
use crate::world::{At, Clock, DAY, Fate, HOUR, Random, Request, Tab, World};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const A: At = At { device: 0, tab: 0 };
const B: At = At { device: 1, tab: 0 };

/// A and B with one entry, that has the password "start". Nothing goes wrong by itself.
fn two_devices() -> (World, EntryId) {
    let mut world = World::new(&DIRECTED, 0);
    world.start();
    world.calm = true;
    let entry = world.add_password(A, "start");
    world.sync_now(A);
    world.sync_now(B);
    world.sync_now(A);
    (world, entry)
}

impl World {
    fn write_password(&mut self, at: At, entry: EntryId, password: &str) {
        self.open(at);
        self.write_edit(at, entry, Edit::Password(password.to_owned().into()));
        assert!(self.save(at));
    }

    fn sync_now(&mut self, at: At) {
        self.sync(at, NOW);
    }

    /// Uploads without reading the files of others.
    fn upload_only(&mut self, at: At) {
        let how = Sync {
            by_user: true,
            upload_only: true,
        };
        self.sync(at, how);
    }

    fn place(&mut self, at: At) -> DeviceId {
        self.disk(at).unwrap().place
    }

    /// The passwords of an entry, newest first.
    fn passwords(&mut self, at: At, entry: EntryId) -> Vec<String> {
        self.open(at);
        let versions = self.reveal(at, entry, HistoryField::Password).into_iter();
        versions.map(|version| version.value.to_string()).collect()
    }

    fn shown(&mut self, at: At, entry: EntryId) -> Option<EntrySummary> {
        self.open(at);
        let mut list = self.vault(at).list().into_iter();
        list.find(|shown| shown.id == entry)
    }

    fn clear(&mut self, at: At, entry: EntryId) {
        self.open(at);
        self.change(at, "clears the passwords".to_owned(), |vault, env| {
            vault.clear_history(env, entry, HistoryField::Password)
        });
        assert!(self.save(at));
    }

    /// While this runs, storage has only these files.
    fn with_only(&mut self, files: &[(DeviceId, Rc<[u8]>)], run: impl FnOnce(&mut Self)) {
        let all = std::mem::replace(&mut self.storage, files.iter().cloned().collect());
        run(self);
        let new = std::mem::replace(&mut self.storage, all);
        self.storage.extend(new);
    }

    fn stored(&self, place: DeviceId) -> (DeviceId, Rc<[u8]>) {
        (place, self.storage[&place].clone())
    }

    fn name_vault(&mut self, at: At, name: &str) {
        self.open(at);
        self.change(at, format!("names the vault {name}"), |vault, env| {
            vault.rename_vault(env, name)
        });
        assert!(self.save(at));
    }

    /// Later than every edit before.
    fn write_account(&mut self, at: At, entry: EntryId) {
        self.time += 1000;
        self.open(at);
        self.write_edit(at, entry, Edit::Account(Some("account".to_owned().into())));
        assert!(self.save(at));
    }

    /// Merges the file under this id and no other one, and erases the entry.
    fn erase_after_reading(&mut self, at: At, place: DeviceId, entry: EntryId) {
        let file = self.stored(place);
        self.with_only(&[file], |world| {
            world.sync_now(at);
            world.trash(at, entry);
            world.erase(at, entry);
            assert!(world.save(at));
        });
    }

    /// The device is started again with a clock that is off by this many days. Nobody can
    /// say any more that it jumped.
    fn restart(&mut self, at: At, days_off: i64) {
        self.devices[at.device].clock = Clock {
            off_by: days_off * DAY as i64,
            stopped: None,
        };
        *self.tab(at) = Tab::default();
        self.open(at);
    }

    /// Whether some device has this password, in any entry.
    fn is_anywhere(&mut self, password: &str) -> bool {
        let devices = (0..self.devices.len()).filter(|device| !self.devices[*device].gone);
        let devices: Vec<_> = devices.map(|device| At { device, tab: 0 }).collect();
        devices.into_iter().any(|at| {
            self.open(at);
            let list = self.vault(at).list().into_iter();
            let entries: Vec<_> = list.map(|entry| entry.id).collect();
            let mut entries = entries.into_iter();
            entries.any(|entry| {
                self.passwords(at, entry)
                    .iter()
                    .any(|held| held == password)
            })
        })
    }

    fn end(&mut self) {
        self.settle();
        self.check_end();
    }

    /// Ends with one loss, for exactly this reason.
    fn end_with(&mut self, loss: &str) {
        self.end();
        let counts = self.oracle.counts().iter();
        let losses = counts.filter(|(what, _)| what.starts_with("edit lost"));
        let losses: Vec<_> = losses.map(|(what, count)| (*what, *count)).collect();
        assert_eq!(losses, [(loss, 1)]);
    }
}

/// Two devices are offline, and each makes a passkey for the same account.
#[test]
fn both_passkeys_for_one_account_stay() {
    let (mut world, _) = two_devices();
    let made = [A, B].map(|at| {
        let made = world.add_passkey(at, "alex");
        assert!(world.save(at));
        made
    });
    for at in [A, B, A] {
        world.sync_now(at);
    }
    for at in [A, B] {
        for (entry, credential_id) in &made {
            let shown = world.shown(at, *entry).unwrap();
            let passkey = shown.site_passkey.unwrap();
            assert_eq!(passkey.credential_id, *credential_id);
            assert_eq!(
                (passkey.rp_id.as_str(), &passkey.user_handle[..]),
                ("login.example", &b"alex"[..])
            );
            assert!(shown.conflicts.is_empty());
        }
    }
    world.end();
}

/// D has the edit of the copy from B, and puts the entry in the trash. A sees only the file
/// of D: it finds the copy because D passes on what B knew.
#[test]
fn copy_is_found_through_a_third_device() {
    let (mut world, entry) = two_devices();
    let d = world.add_device("D".to_owned());
    world.join(d, None);
    world.sync_now(d);
    world.sync_now(A);
    let c = world.copy(A.device).unwrap();
    world.write_password(A, entry, "by a");
    world.write_password(c, entry, "by the copy");
    world.sync_now(c);
    world.sync_now(B);
    let of_b = world.place(B);
    let of_b = world.stored(of_b);
    world.with_only(&[of_b], |world| {
        world.sync_now(d);
        world.trash(d, entry);
        world.save(d);
        world.sync_now(d);
    });
    let of_d = world.place(d);
    let of_d = world.stored(of_d);
    let before = world.place(A);
    world.with_only(&[of_d], |world| world.sync_now(A));
    assert_ne!(world.place(A), before);
    world.end();
    assert!(world.passwords(B, entry).contains(&"by a".to_owned()));
}

/// The copy uploads 22 times before it sees a file of anybody else. The record that B has
/// lists none of these uploads.
#[test]
fn copy_is_found_after_many_uploads() {
    let (mut world, entry) = two_devices();
    let place = world.place(A);
    let old = world.stored(place);
    let c = world.copy(A.device).unwrap();
    world.write_password(A, entry, "by a");
    world.write_password(c, entry, "by the copy");
    world.sync_now(A);
    world.sync_now(B);
    world.write_password(B, entry, "by b");
    world.clear(B, entry);
    world.sync_now(B);
    world.with_only(&[old], |world| {
        for number in 0..22 {
            world.change(c, "names the vault".to_owned(), |vault, env| {
                vault.rename_vault(env, &format!("name {number}"))
            });
            world.sync_now(c);
        }
    });
    world.sync_now(c);
    assert_ne!(world.place(c), place);
    world.end();
    assert!(
        world
            .passwords(B, entry)
            .contains(&"by the copy".to_owned())
    );
}

/// Both copies write a password at the same time, and look at storage before the upload of
/// the other one is there. B merges the first one, replaces and clears it, then merges the
/// second one.
#[test]
fn two_copies_upload_at_the_same_time() {
    for a_is_first in [true, false] {
        let (mut world, entry) = two_devices();
        let c = world.copy(A.device).unwrap();
        world.write_password(A, entry, "by a");
        world.write_password(c, entry, "by the copy");
        let (first, second) = if a_is_first { (A, c) } else { (c, A) };
        world.next_fate = Some((Request::Upload, Fate::Late));
        world.sync_now(second);
        world.sync_now(first);
        world.sync_now(B);
        world.write_password(B, entry, "by b");
        world.clear(B, entry);
        world.sync_now(B);
        world.arrive_late();
        world.sync_now(B);
        world.clear(B, entry);
        world.sync_now(B);
        world.end();
    }
}

/// Both copies write the same password with the same stamp, and the copy replaces its own one.
/// The one of A is still there, because nobody replaced it. It can also be that of the copy,
/// as far as anybody can see, but that is no mistake and needs no reason.
#[test]
fn same_text_with_the_same_stamp_is_not_the_replaced_one() {
    let (mut world, entry) = two_devices();
    let c = world.copy(A.device).unwrap();
    for at in [c, A] {
        world.write_password(at, entry, "same");
    }
    world.time += 1000;
    world.write_password(c, entry, "newer");
    world.sync_now(A);
    world.sync_now(c);
    world.end();
    let mut counts = world.oracle.counts().keys();
    assert!(!counts.any(|what| what.contains("came back")));
    assert_eq!(
        world.passwords(B, entry),
        ["newer", "same", "same", "start"]
    );
    let list = world.vault(B).list();
    let conflicts = list.iter().find(|shown| shown.id == entry);
    assert_eq!(conflicts.unwrap().conflicts, [HistoryField::Password]);
}

/// The clear counts as an edit. Otherwise the cleared password would come back with the
/// entry.
#[test]
fn cleared_password_does_not_come_back_with_an_erased_entry() {
    let (mut world, entry) = two_devices();
    let d = world.add_device("D".to_owned());
    world.write_password(A, entry, "new");
    world.sync_now(A);
    world.sync_now(B);
    world.join(d, None);
    world.sync_now(d);

    world.clear(A, entry);
    world.trash(B, entry);
    world.erase(B, entry);
    world.save(B);
    world.write_edit(d, entry, Edit::Name("renamed".to_owned().into()));
    world.save(d);
    for at in [A, B, A] {
        world.sync_now(at);
    }
    world.end();
    assert_eq!(world.passwords(B, entry), ["new"]);
}

/// A clears the old password. B merges that, and erases the entry. D has received neither,
/// and renames the entry, so that comes back. The cleared list went away with the erased
/// entry, so the old password is back. This is a limit that section 11 of merging names,
/// and not a wish. Nobody was copied, restored or removed.
#[test]
fn cleared_password_comes_back_if_whoever_erased_it_knew_of_that() {
    let (mut world, entry) = two_devices();
    let d = world.add_device("D".to_owned());
    world.write_password(A, entry, "new");
    world.sync_now(A);
    world.join(d, None);
    world.sync_now(d);

    world.clear(A, entry);
    world.sync_now(A);
    world.sync_now(B);
    assert_eq!(world.passwords(B, entry), ["new"]);
    world.trash(B, entry);
    world.erase(B, entry);
    world.save(B);
    world.sync_now(B);
    world.write_edit(d, entry, Edit::Name("renamed".to_owned().into()));
    world.save(d);
    world.end();

    for at in [A, B, d] {
        assert_eq!(world.passwords(at, entry), ["new", "start"]);
    }
    let counts = world.oracle.counts().iter();
    let back = counts.filter(|(what, _)| what.contains("came back"));
    let back: Vec<_> = back.map(|(what, count)| (*what, *count)).collect();
    let why = "replaced or cleared version came back: with an entry that came back";
    assert_eq!(back, [(why, 1)]);
}

/// D never received the new password. B has seen it, and erases the entry. The copy of D comes
/// back because it renamed the entry, and there the old password is still the current
/// one: clearing does not remove it. Section 11 of merging names this too.
#[test]
fn replaced_password_is_current_again_if_the_copy_that_comes_back_never_had_the_new_one() {
    let (mut world, entry) = two_devices();
    let d = world.add_device("D".to_owned());
    world.join(d, None);
    world.sync_now(d);

    world.write_password(A, entry, "new");
    world.sync_now(A);
    world.sync_now(B);
    world.trash(B, entry);
    world.erase(B, entry);
    world.save(B);
    world.sync_now(B);
    world.write_edit(d, entry, Edit::Name("renamed".to_owned().into()));
    world.save(d);
    world.end();

    world.clear(A, entry);
    world.sync_now(A);
    world.sync_now(B);
    for at in [A, B] {
        assert_eq!(world.passwords(at, entry), ["start"]);
    }
}

/// A has put its password in the trash, and B its new name for the entry, but neither had seen
/// the edit of the other. C has both edits, and only the trash list of B. The one of A went
/// away when A erased the entry, so the one of C is visible. Section 11 of merging has this
/// example.
#[test]
fn entry_that_came_back_is_visible_without_the_trash_list_of_whoever_erased_it() {
    let (mut world, entry) = two_devices();
    let c = world.add_device("C".to_owned());
    world.join(c, None);
    world.write_password(A, entry, "by a");
    world.sync_now(A);
    world.sync_now(c);
    world.write_edit(B, entry, Edit::Name("by b".to_owned().into()));
    world.trash(B, entry);
    world.save(B);
    world.with_only(&[], |world| world.sync_now(B));
    let of_b = world.place(B);
    let of_b = world.stored(of_b);
    world.with_only(&[of_b], |world| world.sync_now(c));
    world.trash(A, entry);
    world.erase(A, entry);
    world.save(A);
    world.end();

    let shown = world.shown(A, entry).unwrap();
    assert_eq!((&**shown.name, shown.in_trash), ("by b", None));
    assert_eq!(world.passwords(A, entry), ["by a", "start"]);
    let why = "entry left the trash: with an entry that came back";
    assert_eq!(world.oracle.counts().get(why), Some(&1));
}

/// A and B have erased the entry, and neither had seen the edit of the other. Together they
/// had seen all that C put in the trash, so the trash list of C goes away with the entry. D
/// had both edits when it received only one of the erased lists. That does not cover its copy, but
/// both together do: the entry is gone everywhere, and nobody lost an edit unseen.
#[test]
fn entry_is_gone_if_two_erased_it_who_together_had_seen_all_of_it() {
    let (mut world, entry) = two_devices();
    let [c, d] = ["C", "D"].map(|name| world.add_device(name.to_owned()));
    let upload_alone = |world: &mut World, at| {
        world.save(at);
        world.with_only(&[], |world| world.sync_now(at));
        let place = world.place(at);
        world.stored(place)
    };
    world.join(c, None);
    world.join(d, None);
    world.write_password(A, entry, "by a");
    let of_a = upload_alone(&mut world, A);
    world.write_edit(B, entry, Edit::Name("by b".to_owned().into()));
    let of_b = upload_alone(&mut world, B);
    for at in [c, d] {
        world.with_only(&[of_a.clone(), of_b.clone()], |world| world.sync_now(at));
    }
    world.trash(c, entry);
    world.save(c);
    for at in [A, B] {
        world.trash(at, entry);
        world.erase(at, entry);
    }
    let of_a = upload_alone(&mut world, A);
    upload_alone(&mut world, B);
    world.with_only(&[of_a], |world| world.sync_now(d));
    world.end();

    for at in [A, B, c, d] {
        assert_eq!(world.shown(at, entry), None);
    }
}

/// A erases the entry with its password in it. It comes back with the new name of C, without that
/// password, and A puts it in the trash or erases it again. B has both edits in one entry. If A
/// erased it twice, both lists together cover that. If not, the trash list does not cover the
/// password, and the erased one not the name. Section 11 of merging has this example.
#[test]
fn entry_that_came_back_can_leave_the_trash_with_an_erased_edit() {
    for is_erased in [false, true] {
        let (mut world, entry) = two_devices();
        let c = world.add_device("C".to_owned());
        world.join(c, None);
        world.write_password(A, entry, "by a");
        world.sync_now(A);
        world.write_edit(c, entry, Edit::Name("by c".to_owned().into()));
        world.save(c);
        world.upload_only(c);
        world.sync_now(B);
        let of_c = world.place(c);
        world.trash(A, entry);
        world.erase(A, entry);
        world.save(A);
        let of_c = world.stored(of_c);
        world.with_only(&[of_c], |world| world.sync_now(A));
        assert_eq!(world.passwords(A, entry), ["start"]);
        world.trash(A, entry);
        if is_erased {
            world.erase(A, entry);
        }
        world.save(A);
        world.end();

        if is_erased {
            assert_eq!(world.shown(A, entry), None);
            continue;
        }
        let shown = world.shown(A, entry).unwrap();
        assert_eq!((&**shown.name, shown.in_trash), ("by c", None));
        assert_eq!(world.passwords(A, entry), ["by a", "start"]);
        let why = "entry left the trash: with an entry that came back";
        assert_eq!(world.oracle.counts().get(why), Some(&1));
    }
}

/// A and its copy edit at the same time, and use the same ticks. A takes a new id and erases the
/// entry. An edit of the copy brings that back, without the account that A wrote, and A puts it
/// in the trash or erases it again. The list of that covers the stamp that the account had at
/// first, but nobody has the account with that one. B has both edits in one entry. As in the story
/// before, it is there again if A only put it in the trash.
///
/// If the copy goes on, a later file of it has the account too, under the id that A had. That is
/// not the reason.
#[test]
fn removal_does_not_cover_what_a_copy_wrote_with_the_same_tick() {
    for (is_erased, is_lost) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut world, entry) = two_devices();
        let c = world.copy(A.device).unwrap();
        let old = world.place(A);
        for (at, edit) in [
            (A, Edit::Account(Some("by a".to_owned().into()))),
            (c, Edit::Password("by the copy".to_owned().into())),
        ] {
            world.open(at);
            world.write_edit(at, entry, edit);
            world.save(at);
        }
        world.sync_now(c);
        world.sync_now(A);
        assert_ne!(world.place(A), old);
        world.write_password(c, entry, "newer");
        world.upload_only(c);
        world.sync_now(B);
        if is_lost {
            world.lose(c.device);
        }
        world.trash(A, entry);
        world.erase(A, entry);
        world.save(A);
        let of_c = world.stored(old);
        world.with_only(&[of_c], |world| world.sync_now(A));
        world.trash(A, entry);
        if is_erased {
            world.erase(A, entry);
        }
        world.save(A);
        world.end();

        if is_erased {
            assert_eq!(world.shown(B, entry), None);
            continue;
        }
        let shown = world.shown(B, entry).unwrap();
        assert_eq!(shown.in_trash, None);
        assert_eq!(shown.account.as_ref().map(|text| &***text), Some("by a"));
        assert_eq!(world.passwords(B, entry), ["newer", "by the copy", "start"]);
        let why = "entry left the trash: with an entry that came back";
        assert_eq!(world.oracle.counts().get(why), Some(&1));
    }
}

/// D erases an entry with its own password in it. It comes back with the account that A wrote,
/// without that password. D edits that one again and puts it in the trash, so its trash list covers
/// the password too. C has both edits in one entry.
///
/// If D is a copy of B, the entry leaves the trash all the same. The split left the id
/// of B in it, with the last tick that both copies had in common, although B never edited
/// the entry. That stamp went away when D erased the entry. If D erases it again, both
/// lists together cover all of it.
#[test]
fn split_leaves_a_stamp_that_no_trash_list_covers() {
    for (is_copy, is_erased) in [(true, true), (true, false), (false, true), (false, false)] {
        let (mut world, entry) = two_devices();
        let c = world.add_device("C".to_owned());
        world.join(c, None);
        world.sync_now(c);
        world.sync_now(B);
        let d = if is_copy {
            world.copy(B.device).unwrap()
        } else {
            let d = world.add_device("D".to_owned());
            world.join(d, None);
            d
        };
        world.name_vault(B, "Home of B");
        world.sync_now(B);
        world.write_password(d, entry, "by d");
        world.sync_now(d);
        assert_ne!(world.place(d), world.place(B));
        world.sync_now(c);

        world.trash(d, entry);
        world.erase(d, entry);
        world.save(d);
        world.write_account(A, entry);
        world.upload_only(A);
        let of_a = world.place(A);
        let of_a = world.stored(of_a);
        world.with_only(&[of_a], |world| world.sync_now(d));
        assert_eq!(world.passwords(d, entry), ["start"]);
        world.write_edit(d, entry, Edit::Name("by d".to_owned().into()));
        world.trash(d, entry);
        if is_erased {
            world.erase(d, entry);
        }
        world.save(d);
        world.end();

        let shown = world.shown(A, entry);
        let counts = world.oracle.counts().keys();
        let why: Vec<_> = counts
            .copied()
            .filter(|what| what.contains("split left"))
            .collect();
        if is_copy && !is_erased {
            assert_eq!(shown.unwrap().in_trash, None);
            assert_eq!(world.passwords(A, entry), ["by d", "start"]);
            assert_eq!(why, ["entry left the trash: stamp that a split left"]);
        } else {
            assert!(shown.is_none_or(|shown| shown.in_trash.is_some()));

            assert_eq!(world.is_anywhere("by d"), !is_erased);
            assert!(why.is_empty(), "{why:?}");
        }
    }
}

/// The split of D leaves the old id with the last common tick only in entries that had a later tick
/// of it. If that stamp were also in another entry, which A has removed, that one would be there
/// again for no reason. The core does not do that, so the contents are forged here.
#[test]
fn stamp_that_a_split_left_explains_no_other_entry() {
    for is_erased in [false, true] {
        let (mut world, entry) = two_devices();
        let other = world.add_password(A, "other");
        for at in [A, B, A] {
            world.sync_now(at);
        }
        let d = world.copy(B.device).unwrap();
        world.name_vault(B, "Home of B");
        world.sync_now(B);
        world.write_password(d, entry, "by d");
        world.sync_now(d);
        assert_ne!(world.place(d), world.place(B));
        let mut forged_entry = test_snapshot(world.vault(A)).0.entries[&other].clone();
        world.trash(A, other);
        if is_erased {
            world.erase(A, other);
        }
        world.save(A);
        world.end();

        let rename = &world.oracle.renames[0];
        let left = Stamp {
            tick: rename.common,
            device: rename.old,
        };
        let mut forged = test_snapshot(world.vault(A));
        let entries = &mut forged.0.entries;
        assert!(entries[&entry].included.covers(&left));
        let problem = if is_erased {
            "came back after it was erased"
        } else {
            forged_entry = entries[&other].clone();
            "is not in the trash any more"
        };
        assert!(!forged_entry.included.covers(&left));
        forged_entry.included.add(&left);
        assert!(!forged_entry.in_trash());
        entries.insert(other, forged_entry);
        let problems = world.oracle.end(&forged).unwrap_err();
        assert_eq!(problems, format!("{other:?} {problem}"));
    }
}

/// V brings one of two entries back. If that also wrote a password into the other one, nobody
/// picked that. The core does not do it, so V writes it by hand here.
#[test]
fn entry_that_comes_back_changes_no_other_one() {
    let (mut world, entry) = two_devices();
    let other = world.add_password(A, "other");
    world.save(A);
    world.export(A);
    world.trash(A, other);
    world.erase(A, other);
    let before = test_snapshot(world.vault(A)).0;
    let file = world.backups[0].clone();
    let copy = world.vault(A).open_copy(&file).unwrap();
    let found = world.vault(A).compare(&copy, Locks::default()).unwrap();
    let picked = found.into_iter().map(|difference| {
        let pick = Pick {
            id: difference.id,
            fields: None,
        };
        (pick, difference)
    });
    let picked: Vec<_> = picked.collect();
    assert_eq!(picked.len(), 1);
    assert_eq!(picked[0].0.id, other);
    let edits = world.oracle.edits.len();
    world.bring_all_back(A, &file);
    let after = test_snapshot(world.vault(A)).0;
    assert!(after.entries.contains_key(&other));
    assert_eq!(after.entries[&entry], before.entries[&entry]);

    world.write_password(A, entry, "start");
    let forged = test_snapshot(world.vault(A)).0;
    let file = world.oracle.file(&file);
    let (there, knows) = (Rc::clone(&file.shared), file.knows.clone());
    let there = (&*there, Some(&knows));
    let result = world
        .oracle
        .brought_back(there, edits, (&before, &forged), &picked);
    let problem = format!("{entry:?} was not picked, but is changed");
    assert_eq!(result, Err(problem));
    world.save(A);
    world.end();
}

/// A brings an entry back that B had erased, erases it too, and brings it back once more. It is the
/// same entry on all devices, also if B gets it from a backup before A has synced.
#[test]
fn entry_that_came_back_twice_is_there_once() {
    let (mut world, entry) = two_devices();
    let c = world.add_device("C".to_owned());
    world.join(c, None);
    world.export(A);
    world.trash(B, entry);
    world.erase(B, entry);
    world.save(B);
    for at in [B, A, c] {
        world.sync_now(at);
    }
    let first = world.backups[0].clone();
    world.bring_all_back(A, &first);
    world.trash(A, entry);
    world.erase(A, entry);
    world.bring_all_back(A, &first);
    world.save(A);
    world.export(A);
    let second = world.backups[1].clone();
    world.bring_all_back(B, &second);
    world.save(B);
    world.sync_now(B);
    world.reports.clear();
    world.sync_now(c);
    let back = (c.device, Report::EntryCameBack(entry));
    assert_eq!(world.reports, [back].into());
    world.end();
    for at in [A, B, c] {
        assert_eq!(world.passwords(at, entry), ["start"; 2]);
    }
}

/// B was away for more uploads than A remembers. A knows none of the files that B has seen,
/// but that is no sign of a copy. One that is less far behind is still found.
#[test]
fn device_with_over_1000_uploads_is_no_copy() {
    let (mut world, entry) = two_devices();
    let place = world.place(A);
    let mut copy = None;
    for number in 0..1005 {
        if number == 1000 {
            copy = world.copy(A.device);
        }
        world.change(A, "names the vault".to_owned(), |vault, env| {
            vault.rename_vault(env, &format!("name {number}"))
        });
        world.time += 1000;
        world.upload_only(A);
    }
    world.time += HOUR;
    world.sync_now(A);
    assert_eq!(world.place(A), place);
    let c = copy.unwrap();
    world.write_password(c, entry, "by the copy");
    world.sync_now(c);
    assert_ne!(world.place(c), place);
    world.sync_now(B);
    world.sync_now(A);
    assert_eq!(world.place(A), place);
    assert!(
        world
            .passwords(A, entry)
            .contains(&"by the copy".to_owned())
    );
}

/// A saves an edit, but does not learn that it worked. A copy of A uploads exactly that
/// file. That is no reason for A to take a new id.
#[test]
fn copy_uploads_a_file_whose_save_got_no_reply() {
    let (mut world, entry) = two_devices();
    let place = world.place(A);
    world.next_fate = Some((Request::Save, Fate::ReplyLost));
    world.write_edit(A, entry, Edit::Password("new".to_owned().into()));
    assert!(!world.save(A));
    let c = world.copy(A.device).unwrap();
    world.sync_now(c);
    world.sync_now(B);
    world.trash(B, entry);
    world.save(B);
    world.sync_now(B);
    world.sync_now(A);
    assert_eq!(world.place(A), place);
    let mut list = world.vault(A).list().into_iter();
    let trashed = list.find(|shown| shown.id == entry).unwrap();
    assert!(trashed.in_trash.is_some());
}

/// B was not open for 29 days, and its clock is 200 days behind. The latest date that it
/// knows is 29 days old, so only the time of storage gives a right date to an entry that it
/// puts in the trash. Without that, the date is too early: a limit in section 11 of merging.
#[test]
fn clock_that_is_months_behind_needs_storage_time_for_the_trash_date() {
    for knows_time in [true, false] {
        let (mut world, entry) = two_devices();
        let start = world.time;
        world.devices[B.device].storage_time = knows_time;
        world.time += 29 * DAY;
        world.restart(B, -200);
        assert_eq!(world.vault(B).clock(), ClockCheck::Wrong);
        world.trash(B, entry);
        world.save(B);
        world.sync_now(B);
        let trashed = world.time;
        world.time += 60 * DAY;
        world.sync_now(A);
        let mut list = world.vault(A).list().into_iter();
        let found = list.find(|shown| shown.id == entry).unwrap();
        let date = found.in_trash.unwrap();
        if knows_time {
            assert_eq!(date, trashed);
        } else {
            assert!(date <= start, "{date}");
        }
        world.end();
    }
}

/// The steps of a failing seed say what storage did wrong, and what the round after that
/// reported, with the same names for the device ids.
#[test]
fn steps_say_what_storage_did_and_what_rounds_report() {
    for (is_lost, spoils, report) in [(true, "loses", "Missing"), (false, "damages", "Unreadable")]
    {
        let (mut world, _) = two_devices();
        let place = world.place(B);
        world.spoil_file(place, is_lost);
        world.sync_now(A);
        let name = world.oracle.name(place);
        let expected = [
            format!("storage {spoils} the file of {name}"),
            "A: tab 1 syncs".to_owned(),
            format!("A: the round reports {report}({name})"),
        ];
        assert_eq!(world.steps[world.steps.len() - 3..], expected);
        // B notices it, and uploads again.
        world.end();
    }
}

/// A file that storage has damaged for good can be damaged once more when it is read. The same
/// bit changed twice would be the whole file again, and no round could call that unreadable.
#[test]
fn file_that_is_damaged_twice_is_not_whole_again() {
    let (mut world, _) = two_devices();
    let place = world.place(B);
    let file = world.storage[&place].clone();
    let mut changed_bits = 0;
    for seed in 0..20 {
        world.random = Random(seed);
        let once = world.damage(&file);
        world.random = Random(seed);
        let twice = world.damage(&once);
        assert!(once != file && twice != file);
        changed_bits += u32::from(once.len() == file.len());
    }
    assert!(changed_bits > 0);
}

/// The same for answers that are wrong only once. This seed has all kinds of them.
#[test]
fn steps_say_what_storage_gave() {
    let world = run(&STORAGE, 0);
    let says = |start: &str| {
        let mut steps = world.steps.iter().filter_map(|step| step.split_once(": "));
        steps.any(|(_, step)| step.starts_with(start) && step.contains(" of id "))
    };
    assert!(says("storage gives file "));
    assert!(says("storage gives a damaged file"));
    assert!(says("storage does not list the file"));
    assert!(says("storage does not give the file"));
}

// The losses that section 11 of merging allows. These are limits, not wishes: a change of
// the rules may make them smaller. Each of them needs the explanation of the oracle that it
// names, so none of these is there without a reason.

/// A looks at storage. Then the copy uploads its own edit with the same stamp, and B merges
/// that and removes the device. Now the upload of A arrives. Its sequence is not greater
/// than the one in the mark, so everybody merges it, and the edit of A takes the place of
/// the other one. The copy cannot find that out any more, because it was removed. Only its old
/// vault still has the edit.
///
/// The only sign is that B has seen two files with the same sequence. If the copy has saved
/// once more, there is none.
#[test]
fn same_stamp_in_two_uploads_of_a_removed_device_loses_an_edit() {
    for has_same_sequence in [true, false] {
        let (mut world, entry) = two_devices();
        let c = world.copy(A.device).unwrap();
        world.write_password(A, entry, "written by a");
        world.write_password(c, entry, "by the copy");
        if !has_same_sequence {
            world.name_vault(c, "Copy");
        }
        world.next_fate = Some((Request::Upload, Fate::Late));
        world.sync_now(A);
        world.sync_now(c);
        world.sync_now(B);
        assert_eq!(world.passwords(B, entry), ["by the copy", "start"]);
        let place = world.place(A);
        world.remove(B, place);
        world.sync_now(B);
        assert!(world.reports.is_empty());

        world.arrive_late();
        world.end_with("edit lost: a copy never came back");
        for at in [A, B, c] {
            assert_eq!(world.passwords(at, entry), ["written by a", "start"]);
        }
        // A and C get it as new devices.
        let different = [A, B, c].map(|at| (at.device, Report::DifferentThanKnown(place)));
        let different = different.into_iter().filter(|_| has_same_sequence);
        let removed = [A, c].map(|at| (at.device, Report::RemovedHere));
        assert_eq!(world.reports, different.chain(removed).collect());
    }
}

/// Two copies upload in the same moment, and the file of the copy takes the place of the one
/// of A. B reads only that one, erases the entry and removes the device. The mark does not
/// say that B had not seen the file of A, not even if D has read it and B learns that before
/// it removes the device.
#[test]
fn upload_that_was_overwritten_unseen_loses_an_edit() {
    for b_learns_of_it in [false, true] {
        let (mut world, entry) = two_devices();
        let d = world.add_device("D".to_owned());
        world.join(d, None);
        let c = world.copy(A.device).unwrap();
        world.write_password(A, entry, "by a");
        world.write_account(c, entry);
        world.next_fate = Some((Request::Upload, Fate::Late));
        world.sync_now(c);
        world.sync_now(A);
        world.sync_now(d);
        assert_eq!(world.passwords(d, entry), ["by a", "start"]);
        world.arrive_late();
        let place = world.place(A);
        world.erase_after_reading(B, place, entry);
        if b_learns_of_it {
            world.sync_now(B);
        }
        world.remove(B, place);
        world.sync_now(B);
        world.end_with("edit lost: a copy never came back");
        assert!(!world.is_anywhere("by a"));
    }
}

/// A uploads its password, which D reads, and storage loses or damages that file before the
/// copy has read it. So the copy uploads its own one, and B erases what is in that and removes
/// the device.
#[test]
fn upload_that_storage_loses_unread_loses_an_edit() {
    for is_lost in [true, false] {
        let (mut world, entry) = two_devices();
        let d = world.add_device("D".to_owned());
        world.join(d, None);
        let c = world.copy(A.device).unwrap();
        world.write_password(A, entry, "by a");
        world.sync_now(A);
        // Otherwise the copy would learn of it from D.
        world.next_fate = Some((Request::Upload, Fate::Failed));
        world.sync_now(d);
        let place = world.place(A);
        world.spoil_file(place, is_lost);
        world.write_account(c, entry);
        world.sync_now(c);
        assert_eq!(world.place(c), place);
        world.erase_after_reading(B, place, entry);
        world.remove(B, place);
        world.sync_now(B);
        world.end_with("edit lost: a copy never came back");
        assert!(!world.is_anywhere("by a"));
    }
}

/// A makes a backup and is lost, before it learns of its copy. Then the backup is restored.
/// The other copy finds it and takes a new id, but nobody does that for the edit of A.
#[test]
fn backup_of_a_copied_device_that_is_gone_loses_an_edit() {
    let (mut world, entry) = two_devices();
    let c = world.copy(A.device).unwrap();
    world.write_password(A, entry, "by a");
    world.export(A);
    world.write_account(c, entry);
    world.sync_now(c);
    let place = world.place(c);
    world.erase_after_reading(B, place, entry);
    world.sync_now(B);
    world.lose(A.device);
    let n = world.add_device("N".to_owned());
    let backup = world.backups[0].clone();
    world.restore_backup(n, backup);
    assert_eq!(world.passwords(n, entry), ["by a", "start"]);
    world.end_with("edit lost: backup of a copied device that was removed or is gone");
    assert_ne!(world.place(c), place);
    assert!(!world.is_anywhere("by a"));
}

/// The same, but the copy only names the vault, and nobody erases anything. If the edit of A
/// were gone then, the harm above would be no reason.
#[test]
fn loss_needs_an_edit_that_hides_it() {
    let (mut world, entry) = two_devices();
    let c = world.copy(A.device).unwrap();
    world.write_password(A, entry, "by a");
    world.export(A);
    world.name_vault(c, "Copy");
    world.sync_now(c);
    world.sync_now(B);
    world.lose(A.device);
    let n = world.add_device("N".to_owned());
    let backup = world.backups[0].clone();
    world.restore_backup(n, backup);
    world.end();
    assert!(world.is_anywhere("by a"));

    let mut snapshot = test_snapshot(world.vault(B));
    assert_eq!(world.oracle.end(&snapshot), Ok(()));
    snapshot.0.entries.clear();
    let problems = world.oracle.end(&snapshot).unwrap_err();
    assert!(problems.contains("= by a,"));
}

/// D has the edit of A. B has read only the file of the copy, and erases the entry. A could
/// notice that its edit is hidden, but it is lost.
///
/// The copy did not see the file of A in storage: they upload in the same moment, or an older
/// upload of A arrives late and takes the place of the newer one.
#[test]
fn copy_that_never_comes_back_loses_an_edit() {
    for older_one_is_late in [false, true] {
        let (mut world, entry) = two_devices();
        let d = world.add_device("D".to_owned());
        world.join(d, None);
        if older_one_is_late {
            world.name_vault(A, "Late");
            world.next_fate = Some((Request::Upload, Fate::Late));
            world.sync_now(A);
        }
        let c = world.copy(A.device).unwrap();
        world.write_password(A, entry, "by a");
        world.write_account(c, entry);
        if !older_one_is_late {
            world.next_fate = Some((Request::Upload, Fate::Late));
            world.sync_now(c);
        }
        world.sync_now(A);
        world.sync_now(d);
        world.lose(A.device);
        world.arrive_late();
        if older_one_is_late {
            world.upload_only(c);
        }
        let place = world.place(c);
        world.erase_after_reading(B, place, entry);
        world.sync_now(B);
        assert_eq!(world.passwords(d, entry), ["by a", "start"]);
        world.end_with("edit lost: a copy never came back");
        assert!(!world.is_anywhere("by a"));
    }
}

/// A and its copy write a password with the same stamp. Before the one of the copy arrives, B
/// replaces the one of A, or A puts the entry in the trash, or one of them erases it. The copy has
/// noticed A and has given its password a new id, but it is lost before anybody gets that. So its
/// password counts as seen too: as replaced without a conflict, in the trash, or erased. If B erased
/// the entry, it comes back, because A still has it when it notices the copy. The next story has
/// more ways in which the password is gone.
#[test]
fn copy_that_is_lost_after_it_took_a_new_id_cannot_tell_anybody() {
    type Act = fn(&mut World, EntryId);
    let ways: [(bool, Act); 4] = [
        (true, |world, entry| world.write_password(B, entry, "by b")),
        (true, |world, entry| world.trash(A, entry)),
        (true, |world, entry| {
            world.trash(A, entry);
            world.erase(A, entry);
        }),
        (false, |world, entry| {
            world.trash(B, entry);
            world.erase(B, entry);
        }),
    ];
    for (way, (hides, act)) in ways.into_iter().enumerate() {
        for is_lost in [true, false] {
            let (mut world, entry) = two_devices();
            let c = world.copy(A.device).unwrap();
            let place = world.place(A);
            world.write_password(A, entry, "by a");
            world.write_password(c, entry, "by the copy");
            world.next_fate = Some((Request::Upload, Fate::Late));
            world.sync_now(c);
            world.sync_now(A);
            world.sync_now(B);
            act(&mut world, entry);
            world.sync_now(A);
            world.sync_now(B);
            world.next_fate = Some((Request::Upload, Fate::Failed));
            world.sync_now(c);
            assert_ne!(world.place(c), place);
            if is_lost {
                world.lose(c.device);
            }
            world.arrive_late();
            world.end();
            let why = "edit hidden: copy lost after it took a new id";
            let count = world.oracle.counts().get(why);
            assert_eq!(count, (is_lost && hides).then_some(&1), "{way}");
            let is_gone = is_lost && way == 2;
            assert_eq!(world.is_anywhere("by the copy"), !is_gone, "{way}");

            // A lost copy does not explain a missing value here.
            if is_lost && hides && !is_gone {
                let mut missing = test_snapshot(world.vault(B));
                missing.0.entries.remove(&entry);
                let problems = world.oracle.end(&missing).unwrap_err();
                assert!(problems.contains("= by the copy,"), "{way}");
            }
        }
    }
}

/// The same, but nothing is left of the password of the copy. Section 11 of merging names all three
/// ways as an accepted loss:
///
/// 0. Both passwords have the same stamp, and that of A is the greater value. Only one can stay.
/// 1. B replaces the password of A and clears the history.
/// 2. B erases the entry, and A is lost too, so nobody can notice the copy any more.
///
/// If the copy is not lost, its password is there.
#[test]
fn copy_that_is_lost_after_it_took_a_new_id_can_lose_a_password() {
    for way in 0..3 {
        for is_lost in [true, false] {
            let (mut world, entry) = two_devices();
            let d = world.add_device("D".to_owned());
            world.join(d, None);
            let c = world.copy(A.device).unwrap();
            let place = world.place(A);
            let (of_a, of_c) = if way == 0 {
                ("by a, longer", "by c")
            } else {
                ("by a", "by the copy")
            };
            let first = world.oracle.edits.len();
            world.write_password(A, entry, of_a);
            world.write_password(c, entry, of_c);
            let edits = &world.oracle.edits[first..];
            assert_eq!(edits[0].stamp, edits[1].stamp);
            world.next_fate = Some((Request::Upload, Fate::Late));
            world.sync_now(c);
            world.sync_now(A);
            world.sync_now(B);
            match way {
                0 => {}
                1 => {
                    world.write_password(B, entry, "by b");
                    world.clear(B, entry);
                }
                _ => {
                    world.trash(B, entry);
                    world.erase(B, entry);
                    world.save(B);
                    world.lose(A.device);
                }
            }
            world.sync_now(B);
            world.next_fate = Some((Request::Upload, Fate::Failed));
            world.sync_now(c);
            assert_ne!(world.place(c), place);
            assert!(world.is_anywhere(of_c));
            if is_lost {
                world.lose(c.device);
            }
            world.arrive_late();
            world.end();
            assert_eq!(world.is_anywhere(of_c), !is_lost, "{way}");
        }
    }
}

/// The copy is lost after it took a new id, but its password reached somebody with that id or
/// another new one: through a second copy, or in a backup that is restored. Then the conflict must
/// be shown, and the lost copy is no reason if it is not. It is still the reason if nobody who is
/// left got that: nobody uses the backup, the device that restored it is lost before it syncs, or
/// storage loses the upload of the copy before anybody reads it.
#[test]
fn lost_copy_explains_nothing_that_somebody_got_with_a_new_id() {
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Way {
        SecondCopy,
        RestoredBackup,
        UnusedBackup,
        RestoredAndLost,
        UnreadUpload,
    }
    for way in [
        Way::SecondCopy,
        Way::RestoredBackup,
        Way::UnusedBackup,
        Way::RestoredAndLost,
        Way::UnreadUpload,
    ] {
        let (mut world, entry) = two_devices();
        let c = world.copy(A.device).unwrap();
        world.write_password(A, entry, "by a");
        world.write_password(c, entry, "by the copy");
        if way == Way::SecondCopy {
            world.copy(c.device).unwrap();
        }
        world.next_fate = Some((Request::Upload, Fate::Late));
        world.sync_now(c);
        world.sync_now(A);
        world.sync_now(B);
        world.write_password(B, entry, "by b");
        world.sync_now(B);
        if way != Way::UnreadUpload {
            world.next_fate = Some((Request::Upload, Fate::Failed));
        }
        world.sync_now(c);
        match way {
            Way::SecondCopy => {}
            Way::UnreadUpload => {
                let place = world.place(c);
                world.spoil_file(place, true);
            }
            _ => {
                world.export(c);
            }
        }
        world.lose(c.device);
        world.arrive_late();
        world.sync_now(A);
        world.sync_now(B);
        // Here, nobody can know better yet.
        let hidden = test_snapshot(world.vault(B));
        if matches!(way, Way::RestoredBackup | Way::RestoredAndLost) {
            let n = world.add_device("N".to_owned());
            let backup = world.backups[0].clone();
            world.restore_backup(n, backup);
            if way == Way::RestoredAndLost {
                world.lose(n.device);
                assert!(world.devices[n.device].gone);
            }
        }
        world.end();

        let why = "edit hidden: copy lost after it took a new id";
        let is_hidden = !matches!(way, Way::SecondCopy | Way::RestoredBackup);
        assert_eq!(
            world.oracle.counts().contains_key(why),
            is_hidden,
            "{way:?}"
        );
        let versions = world.vault(B).reveal(entry, HistoryField::Password);
        let mut versions = versions.unwrap().into_iter();
        let is_shown =
            versions.any(|version| version.conflicting && version.value.as_str() == "by the copy");
        assert_eq!(is_shown, !is_hidden, "{way:?}");
        let result = world.oracle.end(&hidden);
        assert_eq!(result.is_ok(), is_hidden, "{way:?}: {result:?}");
        if let Err(problems) = result {
            assert!(problems.contains("= by the copy,"), "{problems}");
        }
    }
}

/// C and D are copies of A. B has read only the file of D, and erases the entry. A and C both
/// have the edit "by a", find each other and take new ids. The edit keeps the old one,
/// because both have it. Only later they read the file of D, which does not have it. That is
/// about an id that they do not have any more, so the edit stays hidden.
#[test]
fn third_copy_loses_an_edit() {
    let (mut world, entry) = two_devices();
    let place = world.place(A);
    let d = world.copy(A.device).unwrap();
    world.write_password(A, entry, "by a");
    world.write_account(d, entry);
    world.next_fate = Some((Request::Upload, Fate::Late));
    world.sync_now(d);
    world.sync_now(A);
    let both = world.stored(place);
    let c = world.copy(A.device).unwrap();
    world.arrive_late();
    world.erase_after_reading(B, place, entry);
    world.sync_now(B);

    // Each of the two uploads another file, and sees the one of the other.
    let [of_a, of_c] = [A, c].map(|at| {
        world.name_vault(at, "Copy");
        world.with_only(std::slice::from_ref(&both), |world| world.sync_now(at));
        world.stored(place)
    });
    for (at, other) in [(A, of_c), (c, of_a)] {
        world.with_only(&[other], |world| world.sync_now(at));
        assert_ne!(world.place(at), place);
        assert_eq!(world.passwords(at, entry), ["by a", "start"]);
    }
    // D has not seen their files yet.
    let of_b = world.place(B);
    let of_b = world.stored(of_b);
    world.with_only(&[of_b], |world| world.sync_now(d));
    for at in [A, c] {
        world.sync_now(at);
    }
    world.end_with("edit lost: three copies");
    assert!(!world.is_anywhere("by a"));
}

/// C is a copy of A. Its password comes to B from a backup, and stands there for all that this
/// device id wrote before it. So the earlier password of A, which nobody has seen, counts as
/// replaced: it is an earlier version, and no conflict is shown. Section 11 of merging names this.
///
/// If B does not use the backup, the same edits are a conflict.
#[test]
fn value_brought_back_from_a_copied_device_hides_a_conflict() {
    for is_brought in [false, true] {
        let (mut world, entry) = two_devices();
        let c = world.copy(A.device).unwrap();
        world.write_password(A, entry, "by a");
        world.time += 1000;
        world.write_password(c, entry, "by the copy");
        world.export(c);
        let backup = world.backups[0].clone();
        if is_brought {
            world.bring_all_back(B, &backup);
            assert!(world.save(B));
        }
        world.end();
        assert!(world.is_anywhere("by a"));
        let list = world.vault(B).list().into_iter();
        let conflicts: Vec<_> = list.flat_map(|entry| entry.conflicts).collect();
        assert_eq!(conflicts.is_empty(), is_brought, "{conflicts:?}");
        let what = "conflict not shown: value of a copied device came back";
        assert_eq!(world.oracle.counts().contains_key(what), is_brought);
    }
}

/// B changes a password and puts the entry in the trash. A brings the password back from a
/// backup of B, while the entry is live or in the trash there too. It stays when B syncs.
#[test]
fn secret_from_the_trash_of_a_copy_comes_back() {
    for is_trashed in [false, true] {
        let (mut world, entry) = two_devices();
        world.write_password(B, entry, "by b");
        world.trash(B, entry);
        world.export(B);
        if is_trashed {
            world.trash(A, entry);
        }
        world.time += 1000;
        let backup = world.backups[0].clone();
        world.bring_all_back(A, &backup);
        assert!(world.save(A));
        world.end();
        let list = world.vault(A).list();
        assert!(
            list.iter()
                .any(|now| now.id == entry && now.in_trash.is_none())
        );
        assert!(world.is_anywhere("by b"));
        let what = "secret from the trash of a copy brought back";
        assert!(world.oracle.counts().contains_key(what));
    }
}

/// While the vault moves, two copies of a device use two storages, and each writes a password.
/// Both uploads work, and neither copy finds the file of the other one before its own upload.
fn two_copies_on_two_storages() -> (World, EntryId, At) {
    let (mut world, entry) = two_devices();
    let c = world.copy(A.device).unwrap();
    world.begin_move(B);
    world.follow(c);
    let place = world.place(A);
    assert_eq!(world.place(c), place);
    world.write_password(A, entry, "by a");
    world.write_password(c, entry, "by the copy");
    world.sync_now(A);
    world.sync_now(c);
    assert_eq!((world.place(A), world.place(c)), (place, place));
    // B reads both files. They have the same stamp, and the greater value stays.
    world.sync_now(B);
    world.look_at_old(B);
    assert!(
        world
            .reports
            .contains(&(B.device, Report::DifferentThanKnown(place)))
    );
    assert_eq!(world.passwords(B, entry), ["by the copy", "start"]);
    (world, entry, c)
}

/// The copies find each other as soon as one of them follows, or reads what B knows.
#[test]
fn two_copies_on_two_storages_find_each_other() {
    let (mut world, entry, _) = two_copies_on_two_storages();
    world.end();
    assert!(world.passwords(B, entry).contains(&"by a".to_owned()));
}

/// If their id is removed before that, nobody is left who could tell the two edits apart. This
/// is the state of things and not what should be: section 11 of merging allows such a loss only
/// for two uploads at the same moment in one storage. So no profile has moves with copies that
/// are also removed or lost.
#[test]
fn two_copies_on_two_storages_are_removed() {
    let (mut world, entry, c) = two_copies_on_two_storages();
    let place = world.place(A);
    world.remove(B, place);
    world.sync_now(B);
    for at in [A, c] {
        world.follow(at);
        world.sync_now(at);
        assert!(world.vault(at).is_removed());
    }
    assert_eq!(world.passwords(A, entry), ["by a", "start"]);
    world.settle();
    assert!(world.is_anywhere("by the copy"));
    assert!(!world.is_anywhere("by a"));
}

/// A device uploads a password and is lost before anybody reads that. The others must get it from
/// storage, also from the old one while the vault moves. The oracle has to know this by itself:
/// the password is on no disk any more, and all others agree without it.
#[test]
fn upload_of_a_lost_device_is_merged() {
    for (is_moving, is_late) in [(false, false), (true, false), (false, true)] {
        let (mut world, entry) = two_devices();
        let c = world.add_device("C".to_owned());
        world.join(c, None);
        world.sync_now(c);
        if is_moving {
            world.begin_move(B);
            world.follow(c);
        }
        let number = world.oracle.edits.len();
        world.write_password(A, entry, "by a");
        if is_late {
            world.next_fate = Some((Request::Upload, Fate::Late));
        }
        world.sync_now(A);
        world.lose(A.device);
        if is_late {
            assert!(!world.oracle.kept.edits.contains(&number));
            world.arrive_late();
        }
        assert!(world.oracle.kept.edits.contains(&number));
        world.end();
        assert_eq!(world.passwords(B, entry), ["by a", "start"]);
    }
}

// The extra lock.

impl World {
    fn lock(&mut self, at: At, entry: EntryId) {
        self.time += 1000;
        self.open(at);
        self.lock_entry(at, entry);
        assert!(!self.vault(at).needs_saving() || self.save(at));
    }

    fn unlock(&mut self, at: At, entry: EntryId) {
        self.time += 1000;
        self.open(at);
        self.unlock_entry(at, entry);
        assert!(self.save(at));
    }

    fn write_later(&mut self, at: At, entry: EntryId, password: &str) {
        self.time += 1000;
        self.write_password(at, entry, password);
    }

    /// The passwords as they are in the file, newest first.
    fn raw_passwords(&mut self, at: At, entry: EntryId) -> Vec<Value> {
        self.open(at);
        let raw = self.look(at).0.0;
        let versions = versions(&raw.entries[&entry].fields[&7]).into_iter();
        versions.rev().map(|(_, value)| value).collect()
    }

    /// Whether an entry is locked, whether that is only partly so, and which passwords are sealed,
    /// newest first.
    fn lock_of(&mut self, at: At, entry: EntryId) -> (bool, bool, Vec<bool>) {
        let shown = self.shown(at, entry).unwrap();
        let passwords = self.raw_passwords(at, entry).into_iter();
        let sealed = passwords.map(|value| matches!(value, Value::Bytes(_)));
        (shown.locked, shown.partly_locked, sealed.collect())
    }

    fn exchange_now(&mut self, devices: &[At]) {
        for at in devices.iter().chain(devices) {
            self.sync_now(*at);
        }
    }
}

/// B writes a password before it hears that A has locked the entry. Nobody loses it, and it is
/// sealed as soon as the user locks the entry again.
#[test]
fn password_from_before_the_lock_arrived_is_sealed_later() {
    let (mut world, entry) = two_devices();
    world.lock(A, entry);
    world.write_later(B, entry, "by b");
    world.exchange_now(&[A, B]);
    for at in [A, B] {
        assert_eq!(world.lock_of(at, entry), (true, true, vec![false, true]));
        assert_eq!(world.passwords(at, entry), ["by b", "start"]);
    }
    world.lock(A, entry);
    world.end();
    for at in [A, B] {
        assert_eq!(world.lock_of(at, entry), (true, false, vec![true, true]));
        assert_eq!(world.passwords(at, entry), ["by b", "start"]);
    }
}

/// A takes the lock off while B, which has not heard of that, writes another password. That one is
/// sealed and in use, so the entry counts as locked. The user ends the conflict, and takes the
/// lock off once more.
#[test]
fn password_that_was_sealed_while_another_device_unlocked_stays_sealed() {
    let (mut world, entry) = two_devices();
    world.lock(A, entry);
    world.exchange_now(&[A, B]);
    world.unlock(A, entry);
    assert_eq!(world.lock_of(A, entry), (false, false, vec![false, true]));
    world.write_later(B, entry, "by b");
    world.exchange_now(&[A, B]);
    for at in [A, B] {
        let locks = (true, true, vec![true, false, true]);
        assert_eq!(world.lock_of(at, entry), locks);
        let conflicts = world.shown(at, entry).unwrap().conflicts;
        assert_eq!(conflicts, [HistoryField::Password]);
    }
    world.unlock(A, entry);
    world.end();
    let (is_locked, is_partly, sealed) = world.lock_of(B, entry);
    assert!(!is_locked && !is_partly && !sealed[0]);
    assert_eq!(world.passwords(B, entry)[0], "by b");
}

/// A takes the lock off, and B puts it on again after that, without having heard of it. The later
/// one wins, but what A has made plain is so until somebody locks the entry again.
#[test]
fn entry_that_was_unlocked_and_locked_at_the_same_time_is_partly_locked() {
    let (mut world, entry) = two_devices();
    world.lock(A, entry);
    world.exchange_now(&[A, B]);
    world.unlock(A, entry);
    world.unlock(B, entry);
    world.lock(B, entry);
    world.exchange_now(&[A, B]);
    assert_eq!(
        world.lock_of(A, entry),
        (true, true, vec![true, false, true])
    );
    world.lock(A, entry);
    world.end();
    assert_eq!(world.lock_of(B, entry), (true, false, vec![true; 3]));
    assert_eq!(world.passwords(B, entry), ["start"; 3]);
}

/// Both had written the same, and both lock the entry. They agree on the sealed values, and that
/// is no conflict.
#[test]
fn two_devices_lock_at_the_same_time() {
    let (mut world, entry) = two_devices();
    world.write_later(A, entry, "same");
    world.write_password(B, entry, "same");
    world.exchange_now(&[A, B]);
    world.lock(A, entry);
    world.lock(B, entry);
    assert_ne!(world.raw_passwords(A, entry), world.raw_passwords(B, entry));
    world.end();
    let passwords = world.raw_passwords(A, entry);
    assert_eq!(world.raw_passwords(B, entry), passwords);
    assert_eq!(passwords[0], passwords[1]);
    assert_eq!(world.lock_of(A, entry), (true, false, vec![true; 3]));
    assert_eq!(world.shown(A, entry).unwrap().conflicts, []);
}

/// A backup, an image of a disk and a copied device from before the lock still have the password
/// plain. None of them makes it plain for the others, and all of them learn that it is sealed.
#[test]
fn old_files_do_not_make_a_sealed_password_plain() {
    let (mut world, entry) = two_devices();
    world.export(A);
    let image = world.disk(B).unwrap().clone();
    let copy = world.copy(B.device).unwrap();
    world.lock(A, entry);
    world.exchange_now(&[A, B]);

    let backup = world.backups[0].clone();
    let restored = world.add_device("R".to_owned());
    world.restore_backup(restored, backup.clone());
    assert_eq!(world.lock_of(restored, entry), (false, false, vec![false]));
    world.go_back(B, image);
    assert_eq!(world.lock_of(B, entry), (false, false, vec![false]));
    let all = [restored, B, copy, A];
    world.exchange_now(&all);
    for at in all {
        assert_eq!(world.lock_of(at, entry), (true, false, vec![true]));
    }
    // Nothing in the backup is different.
    let edits = world.oracle.edits.len();
    world.bring_all_back(A, &backup);
    assert_eq!(world.oracle.edits.len(), edits);
    world.end();
    for at in all {
        assert!(world.lock_of(at, entry).0);
    }
}

/// Somebody with the vault key writes that the entry is not locked. What the user enters next
/// takes the place of a sealed value, so it is sealed all the same.
#[test]
fn forged_field_takes_no_lock_off() {
    let (mut world, entry) = two_devices();
    world.lock(A, entry);
    world.exchange_now(&[A, B]);
    world.time += 1000;
    world.forge_unlocked(B, entry);
    world.exchange_now(&[B, A]);
    assert_eq!(world.lock_of(A, entry), (true, false, vec![true]));
    world.write_later(A, entry, "new");
    world.end();
    for at in [A, B] {
        assert_eq!(world.lock_of(at, entry), (true, false, vec![true, true]));
        assert_eq!(world.passwords(at, entry), ["new", "start"]);
    }
}

/// Somebody with the vault key puts two guesses into the history, and one is right. After the
/// user has locked the entry again, nothing in the file says which one.
#[test]
fn right_guess_looks_like_a_wrong_one() {
    let (mut world, entry) = two_devices();
    world.lock(A, entry);
    world.exchange_now(&[A, B]);
    for guess in ["start", "wrong"] {
        world.time += 1000;
        world.forge_value(B, entry, 7, Value::Text(guess.to_owned()));
    }
    world.exchange_now(&[B, A]);
    let locks = (true, true, vec![false, false, true]);
    assert_eq!(world.lock_of(A, entry), locks);
    world.lock(A, entry);
    world.write_later(A, entry, "start");
    world.end();
    let mut passwords = world.raw_passwords(B, entry);
    let mut lengths = passwords.iter().map(|value| encode(value).unwrap().len());
    let first = lengths.next();
    assert!(lengths.all(|length| Some(length) == first));
    assert_eq!(passwords.len(), 4);
    passwords.sort_by_key(|value| encode(value).unwrap().to_vec());
    passwords.dedup();
    assert_eq!(passwords.len(), 4);
    assert_eq!(world.lock_of(B, entry), (true, false, vec![true; 4]));
    let shown = world.passwords(B, entry);
    assert_eq!(shown, ["start", "wrong", "start", "start"]);
}

/// A locks an entry and B erases it. C had heard of neither, and has changed its name: the entry
/// comes back as C has it, without the lock. Only what is in no vault any more was sealed.
#[test]
fn locked_entry_that_was_erased_comes_back_plain() {
    let (mut world, entry) = two_devices();
    let c = world.add_device("C".to_owned());
    world.join(c, None);
    world.exchange_now(&[c, A, B]);
    world.lock(A, entry);
    world.exchange_now(&[A, B]);
    world.time += 1000;
    world.trash(B, entry);
    world.erase(B, entry);
    assert!(world.save(B));
    world.exchange_now(&[B, A]);
    world.write_account(c, entry);
    world.end();
    for at in [A, B, c] {
        assert_eq!(world.lock_of(at, entry), (false, false, vec![false]));
    }
    let what = "value is plain again: with an entry that came back";
    assert!(world.oracle.counts().contains_key(what));
}

/// Two devices change the password at the same time, and one makes a new kit. The password that
/// wins, the kit, what opens an earlier file, and a passkey from before all give the lock key.
#[test]
fn every_credential_gives_the_lock_key() {
    let (mut world, entry) = two_devices();
    world.export(A);
    world.lock(A, entry);
    world.exchange_now(&[A, B]);
    let approval = world.approve(A, false);
    let mut env = world.machine(A.device);
    let (first, second) = ([1; 32], [2; 32]);
    let vault = world.vault(A);
    let sealed = vault.seal_for_passkey(&mut env, approval, &first, &second);
    let sealed = sealed.unwrap();

    for (at, action) in [
        (A, Action::NewPassword),
        (B, Action::NewPassword),
        (B, Action::NewKit),
    ] {
        world.time += 1000;
        world.perform(at, action);
        assert!(!world.vault(at).needs_saving() || world.save(at));
    }
    world.exchange_now(&[A, B]);

    let secret = SecretKey::from_bytes(world.secret.as_bytes()).unwrap();
    let passwords = world.oracle.passwords.clone();
    let old = world.backups[0].clone();
    let [first_one, of_a, of_b] = &passwords[..] else {
        panic!("{passwords:?}");
    };
    for (password, old, opens) in [
        (of_b, None, true),
        (of_a, None, false),
        (first_one, None, false),
        (first_one, Some(&*old), true),
        (of_b, Some(&*old), false),
    ] {
        let secret = &secret;
        let lock = world
            .vault(A)
            .open_lock(Credential::Password { password, secret }, old);
        assert_eq!(lock.is_ok(), opens, "{password}");
        assert!(lock.is_ok_and(|lock| world.oracle.keys.is(&lock)) == opens);
    }
    let key = VaultKey::from_bytes(world.key.as_bytes()).unwrap();
    let refused = world.vault(A).open_lock(Credential::Key(&key), None);
    assert_eq!(refused.err(), Some(Error::WrongCredential));
    let vault = world.vault(A);
    let lock = vault.open_lock_with_passkey(&second, &sealed.lock);
    assert!(world.oracle.keys.is(&lock.unwrap()));
    world.end();
}
