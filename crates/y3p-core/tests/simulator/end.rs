//! What must be true when all devices have exchanged their files, and which of the harms in
//! section 11 of merging ("What remains") explains each exception.

use std::collections::{BTreeMap, BTreeSet};

use y3p_core::cbor::{Value, encode};
use y3p_core::crypto::RecoveryCode;
use y3p_core::test_tools::test_snapshot;
use y3p_core::{
    ClockReport, Credential, Entry, EntryId, Field, HistoryField, Shared, Stamp, UploadMark,
    UploadNeed, Vault,
};

use crate::client::NOW;
use crate::oracle::{
    Edit, File, How, Oracle, Removal, Snapshot, Spot, Tag, unreplaced, values, versions,
};
use crate::user::{FIELDS, PASSKEY, PASSKEY_INFO};
use crate::world::{At, Disk, World};

const IN_TRASH: &str = "is in the trash, but nobody who put it there had seen it";
/// It is still in the history, but not as a conflict.
const GONE: &str = "is gone";
const REPLACED: &str = "is shown as replaced";

impl World {
    pub fn check_end(&mut self) {
        let mut first: Option<Snapshot> = None;
        let mut places = BTreeSet::new();
        for device in 0..self.devices.len() {
            let at = At { device, tab: 0 };
            self.finds_its_upload(at);
            let Some(disk) = self
                .disk(at)
                .filter(|_| !self.devices[device].gone)
                .cloned()
            else {
                continue;
            };
            self.oracle.ends_with(&disk.saved.file);
            // Only what is saved counts.
            for tab in &mut self.devices[device].tabs {
                tab.vault = None;
            }
            self.open(at);
            let name = self.devices[device].name.clone();
            let env = self.machine(device);
            let vault = self.vault(at);
            let place = vault.device();
            let snapshot = test_snapshot(vault);
            let list = vault.list();
            let is_active = vault
                .devices()
                .iter()
                .any(|device| device.this && !device.removed);
            assert!(is_active, "{name} is not in the list of devices");
            let shown = self.oracle.shows_locks(&snapshot.0, &list);
            self.must(shown);
            let conflicts = list.into_iter();
            let conflicts: BTreeMap<_, _> =
                conflicts.map(|entry| (entry.id, entry.conflicts)).collect();
            let digest = |file: &[u8]| self.oracle.files[&crate::world::tag(file)].digest();
            let need = self.devices[device].tabs[0]
                .vault
                .as_ref()
                .unwrap()
                .needs_upload(&env);
            let need = need.unwrap();
            assert!(
                matches!(need, UploadNeed::No),
                "{name} still needs an upload: {need:?}"
            );
            let stored = self.storage.get(&place).map(|file| digest(file));
            assert!(
                stored == Some(digest(&disk.saved.file)),
                "storage does not have what {name} has"
            );
            assert!(
                places.insert(place),
                "{name} does not notice that it is a copy"
            );
            let expected = conflicts_in(&snapshot.0);
            assert!(
                conflicts == expected,
                "{name} shows {conflicts:?} as changed on two devices, not {expected:?}"
            );
            match &first {
                None => {
                    self.check_credentials(at, &snapshot);
                    first = Some(snapshot);
                }
                Some(first) => {
                    assert!(first.0 == snapshot.0, "{name} has other contents");
                    assert!(first.1 == snapshot.1, "{name} has another password or kit");
                }
            }
        }
        let raw = first.expect("some device is left");
        let opened = self.oracle.keys.open_snapshot(&raw);
        let result = self.oracle.end(&opened);
        self.must(result);
        let result = self.oracle.end_locks(&raw.0, &opened.0);
        self.must(result);
        for file in self.backups.clone() {
            self.check_lock_keys(&file);
        }
    }

    /// If a tab could not save that its upload finished, only the open vault knows that. After
    /// a restart the next round finds the file in storage, and does not upload it again.
    fn finds_its_upload(&mut self, at: At) {
        let Some(Disk { saved, place, .. }) = self.disk(at).cloned() else {
            return;
        };
        let stored = self.storage.get(&place).cloned();
        let is_there = stored.as_deref() == Some(&saved.file[..]);
        if self.devices[at.device].gone || saved.state.mark != UploadMark::Started || !is_there {
            return;
        }
        for tab in &mut self.devices[at.device].tabs {
            tab.vault = None;
        }
        self.sync(at, NOW);
        assert!(
            self.storage.get(&place) == stored.as_ref(),
            "a file is uploaded that storage has"
        );
    }

    /// The last password and the last kit open the vault, with its lock key, and the kit has its id.
    fn check_credentials(&mut self, at: At, (_, slots, _): &Snapshot) {
        let saved = self.disk(at).unwrap().saved.clone();
        let place = (self.vault, self.disk(at).unwrap().place);
        let env = self.machine(at.device);
        let opens = |credential: Credential<'_>| {
            Vault::unlock(&env, &saved, place, credential, ClockReport::default()).is_ok()
        };
        let kit = self.vault(at).kit();
        let slot = &slots.recovery().unwrap().contents;
        // All strict kits have the same slot, which is empty.
        let kits = self.oracle.kits.iter().filter(|(of, ..)| of == slot);
        let kits: Vec<_> = kits.map(|(_, id, code)| (id, code)).collect();
        match kit {
            None => assert!(slot.is_empty(), "the kit that works is not shown"),
            Some(kit) => {
                let is_it = kits.iter().any(|(id, _)| **id == *kit.id);
                assert!(is_it, "another kit is shown than the one that works");
            }
        }
        if let Some((_, Some(code))) = kits.first() {
            let code = RecoveryCode::from_bytes(code).unwrap();
            let opens = opens(Credential::Recovery(&code));
            assert!(opens, "the kit does not open the vault");
        }
        self.check_lock_keys(&saved.file);
        // Slow, so only if it was changed.
        if self.oracle.passwords.len() > 1 {
            let mut passwords = self.oracle.passwords.iter().rev();
            let opens = passwords.any(|password| {
                opens(Credential::Password {
                    password,
                    secret: &self.secret,
                })
            });
            assert!(opens, "no password opens the vault");
        }
    }
}

/// The fields of each entry that show "Changed on two devices": those that its type has,
/// with different values in the versions that nobody replaced.
fn conflicts_in(shared: &Shared) -> BTreeMap<EntryId, Vec<HistoryField>> {
    let entries = shared.entries.iter();
    let conflicts = entries.map(|(id, entry)| {
        let fields = FIELDS.iter().filter(|(_, number, kind)| {
            let shown = entry.fields.get(number).map(unreplaced).unwrap_or_default();
            let is_shown = shown.iter().any(|(_, value)| *value != shown[0].1);
            is_shown && kind.is_none_or(|kind| kind == entry.kind)
        });
        (*id, fields.map(|(field, ..)| *field).collect())
    });
    conflicts.collect()
}

impl Edit {
    /// The history that it wrote to, in this entry.
    fn history<'a>(&self, entry: &'a Entry) -> Option<&'a Field> {
        match &self.spot {
            Spot::Field(_, field, None) if self.spot.is_history() => entry.fields.get(field),
            _ => None,
        }
    }
}

/// The harm that explains something. The second one is slow, so it is asked last.
fn reason(
    (is_first, first): (bool, &'static str),
    (is_second, second): (impl FnOnce() -> bool, &'static str),
) -> Option<&'static str> {
    if is_first {
        Some(first)
    } else {
        is_second().then_some(second)
    }
}

/// One of these harms, if each of them explains its part.
fn all(harms: Vec<Option<&'static str>>) -> Option<&'static str> {
    let harms: Option<BTreeSet<_>> = harms.into_iter().collect();
    harms?.pop_first()
}

/// What is wrong with a value that can be any of these edits. Two copies can write the same
/// text with the same stamp, and then nobody can say whose it is. So it is wrong only if each
/// of them is, and explained if one of them is. `why` gives what is wrong with one edit, each
/// time with the harm that explains it.
fn wrong_with_each(
    edits: &BTreeSet<usize>,
    why: impl Fn(usize) -> Vec<Option<&'static str>>,
) -> Option<(usize, Option<&'static str>)> {
    let mut found: Option<(usize, Option<&'static str>)> = None;
    for edit in edits {
        let harms = why(*edit);
        if harms.is_empty() {
            return None;
        }
        let harm = all(harms);
        if found.is_none_or(|(_, explained)| explained.is_none() && harm.is_some()) {
            found = Some((*edit, harm));
        }
    }
    found
}

impl Oracle {
    /// Checks the contents that all devices have at the end against every edit.
    pub fn end(&mut self, snapshot: &Snapshot) -> Result<(), String> {
        let mut problems = vec![];
        let mut kinds = vec![];
        for number in self.kept.edits.clone() {
            if let Some(harm) = self.lost(snapshot, number) {
                let why = self.why_lost(number, Some(harm)).or_else(|| {
                    let is_hidden = harm == REPLACED && self.is_hidden_by_brought_value(number);
                    is_hidden.then_some("conflict not shown: value of a copied device came back")
                });
                match why {
                    Some(kind) => kinds.push(kind),
                    None => problems.push(format!("{} {harm}", self.describe(number))),
                }
            }
        }
        for (id, entry) in &snapshot.0.entries {
            for (what, kind) in self.undone(*id, entry) {
                match kind {
                    Some(kind) => kinds.push(kind),
                    None => problems.push(what),
                }
            }
        }
        for (what, kind) in self.stale_values(snapshot) {
            match kind {
                Some(kind) => kinds.push(kind),
                None => problems.push(what),
            }
        }
        self.keeps_passkeys(&snapshot.0, &mut problems);
        for kind in kinds {
            self.count(kind);
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join("\n"))
        }
    }

    /// Whoever loses a passkey can lose the account with it. So nothing explains a lost one but that
    /// somebody who had seen it erased its entry, not even a copied device.
    fn keeps_passkeys(&mut self, shared: &Shared, problems: &mut Vec<String>) {
        let mut kept = 0;
        for number in self.kept.edits.clone() {
            let edit = &self.edits[number];
            let Spot::Field(id, PASSKEY, None) = edit.spot else {
                continue;
            };
            let entry = shared.entries.get(&id);
            let current = entry.and_then(|entry| versions(entry.fields.get(&PASSKEY)?).pop());
            let info = entry.and_then(|entry| entry.fields.get(&PASSKEY_INFO));
            let is_whole = match (&current, info, &edit.value) {
                (
                    Some((_, value)),
                    Some(Field::Single(_, Value::Array(info))),
                    Value::Array(passkey),
                ) => *value == edit.value && info[..4] == passkey[..4],
                _ => false,
            };
            if is_whole {
                kept += 1;
            } else if !self.is_removed(number, &[How::Erased]) {
                problems.push(format!("{} is a passkey, and lost", self.describe(number)));
            }
        }
        if kept > 0 {
            self.count("passkey kept to the end");
        }
    }

    /// Whether somebody who had seen the edit removed it like this.
    fn is_removed(&self, number: usize, how: &[How]) -> bool {
        self.kept_removals()
            .any(|removal| how.contains(&removal.how) && removal.saw.contains(&number))
    }

    fn kept_removals(&self) -> impl Iterator<Item = &Removal> {
        self.kept
            .removals
            .iter()
            .map(|removal| &self.removals[*removal])
    }

    /// Whether an edit is gone, or in the trash, or shown as replaced, although nobody who
    /// had seen it did that.
    fn lost(&self, snapshot: &Snapshot, number: usize) -> Option<&'static str> {
        let edit = &self.edits[number];
        let id = edit.spot.entry()?;
        if self.is_removed(number, &[How::Erased, How::Cleared]) {
            return None;
        }
        let is_history = edit.spot.is_history();
        // After a split, two versions can be this edit.
        let is_it = |stamp: &Stamp, value: &Value| self.wrote(number, &edit.spot, stamp, value);
        let holds = |entry: &&Entry| match edit.history(entry) {
            _ if !is_history => self.has(&self.kept, id, entry, number),
            Some(history) => {
                let versions = versions(history).into_iter();
                versions
                    .into_iter()
                    .any(|(stamp, value)| is_it(&stamp, &value))
            }
            None => false,
        };
        let Some(entry) = snapshot.0.entries.get(&id).filter(holds) else {
            return Some(GONE);
        };
        if entry.in_trash() && !self.is_removed(number, &[How::Trashed]) {
            return Some(IN_TRASH);
        }
        // Unreplaced versions stay so.
        let is_replaced = self.kept.edits.iter().any(|other| {
            let other = &self.edits[*other];
            other.spot == edit.spot && other.saw.contains(&number)
        });
        let shown = edit.history(entry).map(unreplaced).unwrap_or_default();
        let is_shown = shown.iter().any(|(stamp, value)| is_it(stamp, value));
        (is_history && !is_replaced && !is_shown).then_some(REPLACED)
    }

    /// Section 11 allows a loss only if two copies of a device made different edits with
    /// the same id, and nobody was left who could notice that.
    fn why_lost(&self, number: usize, harm: Option<&str>) -> Option<&'static str> {
        self.stamps(number)
            .into_iter()
            .find_map(|stamp| self.why_hidden(number, stamp, harm))
    }

    /// Whether another edit has the same stamp in the same place, and the greater value. Then
    /// nobody can have both.
    fn takes_its_place(&self, other: usize, number: usize, stamp: Stamp) -> bool {
        let (other, edit) = (&self.edits[other], &self.edits[number]);
        let bytes = |edit: &Edit| encode(&edit.value).unwrap();
        // One that is sealed wins over a plain one, and of two that are, any of them can.
        let is_sealed = match edit.spot {
            Spot::Field(id, field, None) => self.was_sealed((id, field, stamp)),
            _ => false,
        };
        (&other.spot, other.stamp) == (&edit.spot, stamp)
            && other.value != edit.value
            && (is_sealed || *bytes(other) > *bytes(edit))
    }

    /// The edits with the same device id that can hide this one, and were not made after it:
    /// one that takes its place, or one that somebody replaced or removed who had not seen
    /// this one. The list of that covers both.
    fn hides(&self, number: usize, stamp: Stamp) -> BTreeSet<usize> {
        let spot = &self.edits[number].spot;
        let removals = self.kept_removals();
        let removals = removals.filter(|removal| Some(removal.entry) == spot.entry());
        let edits = self.kept.edits.iter().map(|other| &self.edits[*other]);
        let edits = edits.filter(|other| other.spot == *spot);
        let saw = removals.map(|removal| &removal.saw);
        let saw = saw.chain(edits.map(|other| &other.saw));
        let saw: Vec<_> = saw.filter(|saw| !saw.contains(&number)).collect();

        let hides = |other: &usize| {
            let edit = &self.edits[*other];
            let is_later = edit.stamp.device == stamp.device && edit.stamp.tick >= stamp.tick;
            *other != number
                && is_later
                && !edit.saw.contains(&number)
                && (self.takes_its_place(*other, number, stamp)
                    || saw.iter().any(|saw| saw.contains(other)))
        };
        // Also one that is kept nowhere: what somebody saw of it still counts.
        (0..self.edits.len()).filter(hides).collect()
    }

    /// Whether somebody who had seen one of the others, but not this edit, replaced it, put it in
    /// the trash, or cleared or erased it. An edit is also gone if one of the others has its stamp.
    fn does(&self, harm: &str, number: usize, stamp: Stamp, others: &BTreeSet<usize>) -> bool {
        let spot = &self.edits[number].spot;
        let is_it = |saw: &BTreeSet<usize>| !saw.contains(&number) && !saw.is_disjoint(others);
        match harm {
            IN_TRASH => self.kept_removals().any(|removal| {
                removal.how == How::Trashed
                    && Some(removal.entry) == spot.entry()
                    && is_it(&removal.saw)
            }),
            REPLACED => self.kept.edits.iter().any(|edit| {
                let edit = &self.edits[*edit];
                edit.spot == *spot && is_it(&edit.saw)
            }),
            GONE => {
                let mut others = others.iter();
                others.any(|other| self.takes_its_place(*other, number, stamp))
                    || self.kept_removals().any(|removal| {
                        matches!(removal.how, How::Cleared | How::Erased)
                            && Some(removal.entry) == spot.entry()
                            && is_it(&removal.saw)
                    })
            }
            _ => false,
        }
    }

    /// Why nobody noticed that another edit with this device id hides this one.
    fn why_hidden(&self, number: usize, stamp: Stamp, harm: Option<&str>) -> Option<&'static str> {
        let device = stamp.device;
        if !self.copied.contains(&device) {
            return None;
        }
        let others = self.hides(number, stamp);
        if others.is_empty() {
            return None;
        }
        // The files of one copy have one of the two edits, and not the other one.
        let edits = |file: &Tag| &self.files[file].knows.edits;
        let has_number = |file: &Tag| edits(file).contains(&number);
        let has_it = |file: &Tag| has_number(file) && !others.is_subset(edits(file));
        let has_other = |file: &Tag| !has_number(file) && !others.is_disjoint(edits(file));
        let is_of_device = |file: &&Tag| self.files[*file].place == device;
        // Two uploads of which one was overwritten, and the other one did not know it. The one
        // with this edit can have the other edit too, with the new id of the copy that made it.
        let overwritten = self.overwritten.iter().filter(is_of_device);
        let pairs = overwritten.flat_map(|one| {
            let stored = self.files.iter();
            let stored = stored.filter(|(_, file)| file.place == device && file.was_stored);
            let others = stored.filter(|(_, file)| !file.knows.files.contains(one));
            others.flat_map(move |(other, _)| [(one, other), (other, one)])
        });
        let pairs: Vec<_> = pairs
            .filter(|(one, other)| has_number(one) && has_other(other))
            .collect();

        let gone = self.lost_disks.iter().filter(is_of_device);
        let is_gone = gone.clone().next().is_some();
        let is_removed = self.removed_devices.contains(&device);
        let mut backups = self.restored_backups.iter().filter(is_of_device);
        if (is_removed || is_gone) && backups.any(|file| has_it(file) || has_other(file)) {
            return Some("edit lost: backup of a copied device that was removed or is gone");
        }

        for rename in self.renames.iter().filter(|rename| rename.old == device) {
            // It keeps its stamp, because the copy that this one found has it. A third one
            // does not, and this device learned of that one too late.
            let is_third = |file: &Tag| {
                let mut known = rename.others.iter();
                has_other(file) && !known.any(|known| self.line(*known).contains(file))
            };
            let mut files = self.files.keys().filter(is_of_device);
            if self.copies[&device] > 1 && rename.kept.contains(&number) && files.any(is_third) {
                return Some("edit lost: three copies");
            }
        }
        // Only copies that are gone or were removed could have noticed: the edit was in no
        // other file with this id.
        let lines: BTreeSet<Tag> = gone.flat_map(|last| self.line(*last)).collect();
        let mut files = self.files.keys().filter(is_of_device);
        let is_only_there = !files.any(|file| !lines.contains(file) && has_number(file));
        if is_only_there && pairs.iter().any(|(file, _)| lines.contains(*file)) {
            return Some("edit lost: a copy never came back");
        }
        // The copy noticed and took a new id, but it was lost before anybody got its file with
        // that. Only its old upload is left, which it alone could tell from the other one. If
        // somebody who is left got the edit with any new id, that one must still be shown.
        let harm = harm.filter(|_| !self.has_come_with_new_id(number, device))?;
        let is_lost_after_split = |last: &&Tag| {
            let new = self.files[*last].place;
            self.renames.iter().any(|rename| {
                (rename.old, rename.new) == (device, new)
                    && rename.knew.contains(&number)
                    && !rename.kept.contains(&number)
            })
        };
        for last in self.lost_disks.iter().filter(is_lost_after_split) {
            let line = self.line(*last);
            let mut pairs = pairs.iter().filter(|(file, _)| line.contains(*file));
            if pairs.any(|(_, other)| {
                let others: BTreeSet<_> = others.intersection(edits(other)).copied().collect();
                self.does(harm, number, stamp, &others)
            }) {
                return Some("edit hidden: copy lost after it took a new id");
            }
        }
        None
    }

    /// What somebody had removed, but is there again. Each of these removals needs its own
    /// reason: the other one, or a new device id that it does not know.
    fn undone(&self, id: EntryId, entry: &Entry) -> Vec<(String, Option<&'static str>)> {
        let has = |number: &&usize| self.has(&self.kept, id, entry, **number);
        let edits: BTreeSet<usize> = self.kept.edits.iter().filter(has).copied().collect();
        let of_entry = |how: How| {
            let removals = self.kept.removals.iter();
            let removals = removals.map(|number| (*number, &self.removals[*number]));
            removals.filter(move |(_, removal)| (removal.entry, removal.how) == (id, how))
        };
        let mut undone = vec![];

        if !entry.in_trash() && !edits.is_empty() {
            let has_all = |removal: &Removal| edits.is_subset(&removal.saw);
            let erased = of_entry(How::Erased).filter(|(_, removal)| has_all(removal));
            let why = erased.map(|(erase, _)| {
                let mut edits = edits.iter();
                let has_new_id = edits.any(|edit| self.is_unknown_to(erase, entry, *edit));
                has_new_id.then_some("erased entry came back: new device id")
            });
            let why: Vec<_> = why.collect();
            if !why.is_empty() {
                undone.push((format!("{id:?} came back after it was erased"), all(why)));
            } else {
                let trashed = |edit: usize| {
                    of_entry(How::Trashed).filter(move |(_, trash)| trash.saw.contains(&edit))
                };
                if edits.iter().all(|edit| trashed(*edit).next().is_some()) {
                    // The trash list went away with an entry that somebody erased, or that
                    // several have erased who together had seen all of it.
                    let is_erased = |trash: usize, removal: &Removal| {
                        let erased = of_entry(How::Erased).map(|(_, erase)| erase);
                        let saw: BTreeSet<_> = erased.flat_map(|erase| &erase.saw).collect();
                        let mut erased = of_entry(How::Erased);
                        removal.saw.iter().all(|edit| saw.contains(edit))
                            || erased.any(|(_, erase)| {
                                erase.knew.contains(&trash) || removal.saw.is_subset(&erase.saw)
                            })
                    };
                    // One edit that no trash list covers any more is enough.
                    let why = edits.iter().filter_map(|edit| {
                        all(trashed(*edit)
                            .map(|(trash, removal)| {
                                reason(
                                    (
                                        is_erased(trash, removal),
                                        "entry left the trash: with an entry that came back",
                                    ),
                                    (
                                        || self.is_unknown_to(trash, entry, *edit),
                                        "entry left the trash: new device id",
                                    ),
                                )
                            })
                            .collect())
                    });
                    let by_split = || {
                        let trashed = of_entry(How::Trashed);
                        let mut trashed = trashed.filter(|(_, trash)| has_all(trash)).peekable();
                        let is_it = trashed.peek().is_some()
                            && trashed
                                .all(|(trash, _)| self.is_only_unknown_by_split(trash, entry));
                        is_it.then_some("entry left the trash: stamp that a split left")
                    };
                    let why = why.min().or_else(by_split);
                    undone.push((format!("{id:?} is not in the trash any more"), why));
                }
            }
        }

        // Histories. A cleared list, or the version that replaced another one, can go away
        // with an entry that somebody erased.
        let why = |is_back: bool, has_new_id: &dyn Fn() -> bool| {
            reason(
                (
                    is_back,
                    "replaced or cleared version came back: with an entry that came back",
                ),
                (
                    has_new_id,
                    "replaced or cleared version came back: new device id",
                ),
            )
        };
        for (field, history) in &entry.fields {
            if !matches!(history, Field::History(_)) {
                continue;
            }
            let spot = Spot::Field(id, *field, None);
            let edits = |versions: Vec<(Stamp, Value)>| -> BTreeSet<BTreeSet<usize>> {
                let versions = versions.iter();
                versions
                    .map(|(stamp, value)| self.who_wrote(&spot, stamp, value))
                    .collect()
            };
            let held = edits(versions(history));
            for version in &held {
                let cleared = wrong_with_each(version, |edit| {
                    let clears = of_entry(How::Cleared);
                    let clears = clears.filter(|(_, clear)| clear.saw.contains(&edit));
                    let why = clears.map(|(clear, _)| {
                        let mut erased = of_entry(How::Erased);
                        let is_back = erased.any(|(_, erase)| erase.knew.contains(&clear));
                        why(is_back, &|| self.is_unknown_to(clear, entry, edit))
                    });
                    why.collect()
                });
                if let Some((edit, kind)) = cleared {
                    let what = format!("{} was cleared, but is there", self.describe(edit));
                    undone.push((what, kind));
                }
            }
            for version in edits(unreplaced(history)) {
                let replaced = wrong_with_each(&version, |edit| {
                    let has_seen = |other: &usize| self.edits[*other].saw.contains(&edit);
                    let others = held.iter().filter(|other| !other.is_empty());
                    let others = others.filter(|other| other.iter().all(has_seen));
                    let why = others.map(|other| {
                        let mut erased = of_entry(How::Erased);
                        let is_back = erased.any(|(_, erase)| {
                            erase.saw.contains(&edit) || !erase.saw.is_disjoint(other)
                        });
                        why(is_back, &|| {
                            self.has_two_ids(edit) || self.is_unknown_after_split(other, edit)
                        })
                    });
                    why.collect()
                });
                if let Some((edit, kind)) = replaced {
                    let what = format!("{} was replaced, but is shown", self.describe(edit));
                    undone.push((what, kind));
                }
            }
        }
        undone
    }

    /// The edits that this value can be.
    pub fn who_wrote(&self, spot: &Spot, stamp: &Stamp, value: &Value) -> BTreeSet<usize> {
        let kept = self.kept.edits.iter().copied();
        kept.filter(|number| self.wrote(*number, spot, stamp, value))
            .collect()
    }

    /// Names, websites, the password and the kit: whoever replaced a value that they had
    /// seen has replaced it for all. Only an entry that comes back can bring an old one back, if
    /// somebody erased the one that had replaced it, or if that one is lost.
    fn stale_values(&self, snapshot: &Snapshot) -> Vec<(String, Option<&'static str>)> {
        let mut stale = vec![];
        for (spot, stamp, value) in values(&snapshot.0, &snapshot.1) {
            if spot.is_history() {
                continue;
            }
            let is_erased = |other: &usize| {
                self.kept_removals().any(|removal| {
                    removal.how == How::Erased
                        && Some(removal.entry) == spot.entry()
                        && removal.saw.contains(other)
                })
            };
            let why = "replaced name or website came back: with an entry that came back";
            let edits = self.who_wrote(&spot, &stamp, &value);
            let replaced = wrong_with_each(&edits, |edit| {
                let others = self.kept.edits.iter().filter(|other| {
                    let other = &self.edits[**other];
                    other.spot == spot && other.saw.contains(&edit)
                });
                // The one that replaced it can be lost itself. Then an edit of a copy has the
                // same stamp, so the included list cannot say that.
                others
                    .map(|other| {
                        is_erased(other)
                            .then_some(why)
                            .or_else(|| self.why_lost(*other, None))
                    })
                    .collect()
            });
            if let Some((edit, kind)) = replaced {
                let what = format!("{} was replaced, but is shown", self.describe(edit));
                stale.push((what, kind));
            }
        }
        stale
    }

    /// Only what is on one of these disks has to be there at the end, or was on it before: a
    /// merge can have hidden it since. And what is in one of the files in storage.
    pub fn only_kept_in(&mut self, disks: &[Tag], stored: &[Tag]) {
        let mut edits = BTreeSet::new();
        let mut removals = BTreeSet::new();
        let mut seals = BTreeSet::new();
        let on_disks = disks.iter().flat_map(|last| self.line(*last));
        for file in on_disks.chain(stored.iter().copied()) {
            // Storage can have a damaged one.
            if let Some(File { knows, .. }) = self.files.get(&file) {
                edits.extend(&knows.edits);
                removals.extend(&knows.removals);
                seals.extend(&knows.seals);
            }
        }
        self.kept.edits = edits;
        self.kept.removals = removals;
        self.kept.seals = seals;
    }

    /// The user copied the saved file without the client.
    pub fn copies_by_hand(&mut self, file: &[u8]) {
        let file: Tag = crate::world::tag(file);
        self.files.get_mut(&file).unwrap().by_hand = true;
    }
}
