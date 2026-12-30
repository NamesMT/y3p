//! Large removals (section 8 of merging): when a round would trash or erase many
//! entries at once, the user is asked first.

use std::collections::{BTreeMap, BTreeSet};

use crate::{DeviceId, EntryId, Shared};

/// A smaller number of removals is never large.
const LARGE: usize = 10;

/// What a round does to an entry that is visible before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryRemoval {
    Trashed,
    Erased,
}

/// The entries that a round would remove. The vault still shows them, because the
/// round is not finished.
pub type RemovedEntries = BTreeMap<EntryId, EntryRemoval>;

/// Whether to let a round remove many entries at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The entries are removed.
    Accept,
    /// The entries stay visible, on all devices.
    Keep,
}

/// What the user has answered so far. The client starts a round without answers, except
/// if the one before it reported that a removed device has changed. When the round asks,
/// the client takes them back from it, adds the new answer, reads storage again and
/// prepares the round with them. If the user gives up, it drops them.
///
/// They cannot be copied, and a complete round gives them back only if it could not be
/// finished: they never count for a later question.
///
/// Meanwhile every other round of this vault waits when it is prepared, for example
/// in another tab, also if it has nothing to ask: the client gives it to
/// [`Vault::stop_round`](crate::Vault::stop_round), and starts again from reading
/// storage when the question is gone. A round that asks or waits does not hold the
/// upload lock.
#[derive(Debug, Default)]
pub struct Answers {
    entries: BTreeMap<EntryId, (EntryRemoval, Answer)>,
    /// Their files are merged in spite of a removal.
    merge_removed: BTreeSet<DeviceId>,
}

impl Answers {
    /// Adds the answer for the entries that were shown. It replaces an earlier one
    /// for the same entry.
    pub fn add(&mut self, shown: &RemovedEntries, answer: Answer) {
        let answers = shown.iter().map(|(id, removal)| (*id, (*removal, answer)));
        self.entries.extend(answers);
    }

    /// Merges the file of this device although it is newer than the removal of the device.
    /// This is the answer to [`Report::RemovedDeviceChanged`](crate::Report), if the user
    /// trusts the device. A device that is not removed needs no answer.
    pub fn merge_removed(&mut self, device: DeviceId) {
        self.merge_removed.insert(device);
    }

    pub(super) fn merges_removed(&self, device: DeviceId) -> bool {
        self.merge_removed.contains(&device)
    }
}

pub(super) enum Decision {
    /// The client has to ask about these.
    Ask(RemovedEntries),
    /// Of all entries that would be removed, these are kept.
    Keep(RemovedEntries),
}

/// Compares the vault before and after merging. Keeping is up to the caller.
pub(super) fn decide(before: &Shared, after: &Shared, answers: &Answers) -> Decision {
    let entries = before.entries.iter();
    let visible = entries.filter(|(_, entry)| !entry.in_trash());
    let (mut visible_count, mut removed) = (0_usize, RemovedEntries::new());
    for (id, _) in visible {
        visible_count = visible_count.saturating_add(1);
        removed.extend(removal(*id, after).map(|removal| (*id, removal)));
    }

    // Last shown as trashed, and now it would even be erased.
    let is_worse = |(id, removal): (&EntryId, &EntryRemoval)| {
        let shown = answers.entries.get(id).map(|(shown, _)| *shown);
        shown == Some(EntryRemoval::Trashed) && *removal == EntryRemoval::Erased
    };
    let is_open = |entry: (&EntryId, &EntryRemoval)| {
        !answers.entries.contains_key(entry.0) || is_worse(entry)
    };
    let is_large = removed.len() >= LARGE && removed.len().saturating_mul(4) > visible_count;
    if is_large && removed.iter().any(is_open) || removed.iter().any(is_worse) {
        removed.retain(|id, removal| is_open((id, removal)));
        return Decision::Ask(removed);
    }
    removed.retain(|id, _| matches!(answers.entries.get(id), Some((_, Answer::Keep))));
    Decision::Keep(removed)
}

/// What happened to an entry that was visible before.
fn removal(id: EntryId, after: &Shared) -> Option<EntryRemoval> {
    match after.entries.get(&id) {
        Some(entry) => entry.in_trash().then_some(EntryRemoval::Trashed),
        None => Some(EntryRemoval::Erased),
    }
}

#[cfg(test)]
mod tests {
    use super::{Answer, Answers, EntryRemoval, RemovedEntries};
    use crate::cbor::Value;
    use crate::testing::{B, C, N, at, seen};
    use crate::vault::testing::{Machine, NOW, Other, T, example, place, slots, snapshot};
    use crate::{
        Entry, EntryId, Error, Field, Round, RoundOutcome, Shared, StoredFile, ToSave, UploadCheck,
        Vault,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use EntryRemoval::{Erased, Trashed};
    use RoundOutcome::{Ask, Complete};

    fn id(number: u8) -> EntryId {
        EntryId([number; 16])
    }

    /// Changes entries of another device.
    type Change = fn(&mut Shared, EntryId);

    const TRASH: Change = |shared, id| shared.trash(id, 1000).unwrap();
    const ERASE: Change = |shared, id| {
        shared.trash(id, 1000).unwrap();
        shared.erase(id).unwrap();
    };

    /// This many visible entries, 1 and up, on this device and in the file of B.
    fn entries(count: u8) -> (Vault, Other) {
        let entry = |number: u8| Entry {
            kind: 2,
            included: seen(&[at(B, number.into())]),
            fields: [].into(),
            trash: None,
        };
        let entries = (1..=count).map(|number| (id(number), entry(number)));
        let mut vault = example();
        vault.shared.entries = entries.collect();
        let mut other = Other::new(B, 1);
        other.shared.entries.clone_from(&vault.shared.entries);
        (vault, other)
    }

    fn change(other: &mut Other, numbers: std::ops::RangeInclusive<u8>, change: Change) {
        for number in numbers {
            change(&mut other.shared, id(number));
        }
    }

    fn prepare(vault: &Vault, files: &[&Other], answers: &Answers) -> Round {
        let bytes: Vec<_> = files
            .iter()
            .map(|file| (file.device, file.file()))
            .collect();
        let files = bytes.iter().map(|(device, bytes)| StoredFile {
            device: *device,
            bytes,
        });
        let files: Vec<_> = files.collect();
        let env = &mut Machine::at(NOW);
        // The tests use the same answers for several vaults.
        let answers = Answers {
            entries: answers.entries.clone(),
            ..Answers::default()
        };
        vault.prepare_round(env, &files, None, answers).unwrap()
    }

    fn outcome(vault: &Vault, files: &[&Other], answers: &Answers) -> RoundOutcome {
        prepare(vault, files, answers).outcome().clone()
    }

    fn shown(numbers: std::ops::RangeInclusive<u8>, removal: EntryRemoval) -> RemovedEntries {
        numbers.map(|number| (id(number), removal)).collect()
    }

    fn answers(answers: &[(RemovedEntries, Answer)]) -> Answers {
        let mut all = Answers::default();
        for (shown, answer) in answers {
            all.add(shown, *answer);
        }
        all
    }

    /// Finishes a round that must be complete, and gives the visible entries.
    fn finish(vault: &mut Vault, files: &[&Other], answers: &Answers) -> Vec<EntryId> {
        let round = prepare(vault, files, answers);
        assert_eq!(*round.outcome(), Complete);
        vault.finish(round).unwrap();
        visible(vault)
    }

    fn visible(vault: &Vault) -> Vec<EntryId> {
        let list = vault.list().into_iter();
        let visible = list.filter(|entry| entry.in_trash.is_none());
        visible.map(|entry| entry.id).collect()
    }

    #[test]
    fn only_large_removals_are_asked_about() {
        let none = Answers::default();
        for (total, removed, is_large) in [
            (39, 10, true),
            (40, 10, false),
            (12, 9, false),
            (9, 9, false),
            (10, 10, true),
            (43, 11, true),
            (44, 11, false),
        ] {
            for (remove, removal) in [(TRASH, Trashed), (ERASE, Erased)] {
                let (mut vault, mut b) = entries(total);
                change(&mut b, 1..=removed, remove);
                if is_large {
                    let asked = Ask(shown(1..=removed, removal));
                    assert_eq!(outcome(&vault, &[&b], &none), asked);
                } else {
                    let left = finish(&mut vault, &[&b], &none);
                    assert_eq!(left.len(), usize::from(total - removed));
                }
            }
        }

        // Both kinds count together, also from several files.
        let (vault, mut b) = entries(10);
        let mut c = Other {
            device: C,
            ..b.clone()
        };
        change(&mut b, 1..=4, TRASH);
        change(&mut c, 5..=10, ERASE);
        let mut asked = shown(1..=4, Trashed);
        asked.extend(shown(5..=10, Erased));
        assert_eq!(outcome(&vault, &[&b, &c], &none), Ask(asked));
    }

    #[test]
    fn entries_that_were_not_visible_do_not_count() {
        let none = Answers::default();
        let (mut vault, mut b) = entries(12);
        change(&mut b, 1..=12, ERASE);
        (1..=3).for_each(|number| TRASH(&mut vault.shared, id(number)));
        assert_eq!(finish(&mut vault, &[&b], &none), []);

        // And they are not part of the total: 10 of 39.
        let (mut vault, mut b) = entries(41);
        change(&mut b, 1..=10, ERASE);
        (40..=41).for_each(|number| TRASH(&mut vault.shared, id(number)));
        let asked = Ask(shown(1..=10, Erased));
        assert_eq!(outcome(&vault, &[&b], &none), asked);
    }

    /// An entry with an edit that B had not seen stays.
    #[test]
    fn entries_that_come_back_are_not_removed() {
        let none = Answers::default();
        let (mut vault, mut b) = entries(10);
        change(&mut b, 1..=10, ERASE);
        for entry in vault.shared.entries.values_mut() {
            entry.included.add(&at(C, 1));
        }
        assert_eq!(outcome(&vault, &[&b], &none), Complete);

        // But others can have put it in the trash with that edit, or erased it.
        for (remove, removal) in [(TRASH, Trashed), (ERASE, Erased)] {
            let mut c = Other::new(C, 1);
            c.shared.entries.clone_from(&vault.shared.entries);
            change(&mut c, 1..=10, remove);
            let asked = Ask(shown(1..=10, removal));
            assert_eq!(outcome(&vault, &[&b, &c], &none), asked);
        }
    }

    #[test]
    fn question_changes_nothing() {
        let (mut vault, mut b) = entries(10);
        change(&mut b, 1..=10, ERASE);
        let before = snapshot(&vault);
        let round = prepare(&vault, &[&b], &Answers::default());
        assert_eq!(vault.finish(round), Ok(ToSave::Nothing));
        assert_eq!(snapshot(&vault), before);
    }

    #[test]
    fn accepted_entries_are_removed() {
        for (remove, removal, left) in [(TRASH, Trashed, 10), (ERASE, Erased, 0)] {
            let (mut vault, mut b) = entries(10);
            change(&mut b, 1..=10, remove);
            let accepted = answers(&[(shown(1..=10, removal), Answer::Accept)]);
            assert_eq!(finish(&mut vault, &[&b], &accepted), []);
            assert_eq!(vault.shared.entries.len(), left);
        }
    }

    /// The example of section 8.
    #[test]
    fn kept_entries_stay_visible() {
        // Ticks are above everything in the files.
        let high = T + 1_000_000;
        for (remove, removal) in [(TRASH, Trashed), (ERASE, Erased)] {
            let (mut vault, mut b) = entries(10);
            b.notes.last_tick = high;
            change(&mut b, 1..=10, remove);
            let kept = answers(&[(shown(1..=10, removal), Answer::Keep)]);
            let given = finish(&mut vault, &[&b], &kept);
            assert_eq!(given, (1..=10).map(id).collect::<Vec<_>>());
            // One tick for each, in the order of the ids.
            for number in 1..=10 {
                let entry = &vault.shared.entries[&id(number)];
                let tick = at(vault.device, high + u64::from(number));
                assert_eq!(entry.included, seen(&[at(B, number.into()), tick]));
            }
            assert_eq!(vault.notes.last_tick, high + 10);
            // What was kept stays when the same files come again.
            assert_eq!(finish(&mut vault, &[&b], &Answers::default()), given);
        }
    }

    #[test]
    fn two_devices_that_keep_end_with_one_copy() {
        let (_, mut b) = entries(10);
        change(&mut b, 1..=10, ERASE);
        let kept = answers(&[(shown(1..=10, Erased), Answer::Keep)]);
        let mut files = vec![];
        for device in [place().1, C] {
            let (mut vault, _) = entries(10);
            vault.device = device;
            finish(&mut vault, &[&b], &kept);
            let mut file = Other::new(device, 1);
            file.shared = vault.shared.clone();
            file.notes = vault.notes.clone();
            files.push(file);
        }
        let (mut vault, _) = entries(10);
        vault.device = N;
        vault.shared = files[0].shared.clone();
        let left = finish(&mut vault, &[&files[1]], &Answers::default());
        assert_eq!(left.len(), 10);
        assert_eq!(vault.shared.entries.len(), 10);
    }

    /// Step 1 of an upload does not need a round for a file that is known, so it does
    /// not wait for an answer either.
    #[test]
    fn known_own_file_needs_no_round_that_would_ask() {
        let env = &mut Machine::at(NOW);
        let (mut vault, mut b) = entries(10);
        change(&mut b, 1..=10, ERASE);
        let stored = vault.save(env).unwrap();
        let stored = vault.finish_upload(env, &stored).file;
        vault.rename_vault(env, "new").unwrap();
        vault.save(env).unwrap();

        let files = [(vault.device, stored.clone()), (B, b.file())];
        let files = files.each_ref().map(|(device, bytes)| StoredFile {
            device: *device,
            bytes,
        });
        let round = vault.prepare_round(env, &files, None, Answers::default());
        assert!(matches!(round.unwrap().outcome(), Ask(_)));
        let check = vault.check_before_upload(Some(&stored));
        assert!(matches!(check, Ok(UploadCheck::Continue(_))));
    }

    // Answers.

    /// They belong to the question. After a round that does not ask again, there is no
    /// way to use them in a later one.
    #[test]
    fn answers_come_back_only_while_the_round_asks() {
        // This does not compile if `Answers` can be cloned: both traits would fit.
        trait NoClone<T> {
            const YES: bool = true;
        }
        impl<T> NoClone<()> for T {}
        impl<T: Clone> NoClone<u8> for T {}
        const { assert!(<Answers as NoClone<_>>::YES) };

        let (mut vault, mut b) = entries(12);
        change(&mut b, 1..=10, TRASH);
        let mut round = prepare(&vault, &[&b], &Answers::default());
        assert_eq!(*round.outcome(), Ask(shown(1..=10, Trashed)));
        let mut answers = round.take_answers().unwrap();
        assert!(round.take_answers().is_none());
        assert_eq!(vault.finish(round), Ok(ToSave::Nothing));

        // The earlier answer comes back when the round asks about more.
        answers.add(&shown(1..=10, Trashed), Answer::Keep);
        change(&mut b, 11..=12, ERASE);
        let mut round = prepare(&vault, &[&b], &answers);
        assert_eq!(*round.outcome(), Ask(shown(11..=12, Erased)));
        let mut answers = round.take_answers().unwrap();
        answers.add(&shown(11..=12, Erased), Answer::Accept);

        // The other ways in which a round ends.
        let mut c = Other::new(C, 1);
        c.slots = slots(8, 1, 200 << 10);
        let mut too_large = b.clone();
        too_large.slots = slots(9, 1, 200 << 10);
        let mut removes = b.clone();
        let mark = crate::shared::RemovalMark {
            sequence: 1,
            short_fingerprint: [1; 8],
            date_ms: 1,
        };
        removes.shared.set_removal(vault.device, mark);
        let refused = RoundOutcome::Refused(Error::TooLarge);
        for (files, outcome) in [
            (vec![&c, &too_large], refused),
            (vec![&removes], RoundOutcome::Removed),
            (vec![&b], Complete),
        ] {
            let mut round = prepare(&vault, &files, &answers);
            assert_eq!(*round.outcome(), outcome);
            assert!(round.take_answers().is_none(), "{outcome:?}");
            if outcome == Complete {
                vault.finish(round).unwrap();
            }
        }
        assert_eq!(visible(&vault), (1..=10).map(id).collect::<Vec<_>>());
    }

    /// The vault changed after the round was prepared, or another tab saved something. The
    /// question is not over, although this round would not ask any more.
    #[test]
    fn refused_round_gives_the_answers_back() {
        let (_, mut b) = entries(12);
        change(&mut b, 1..=10, ERASE);
        let kept = answers(&[(shown(1..=10, Erased), Answer::Keep)]);
        let env = &mut Machine::at(NOW);
        let saves = |vault: &mut Vault, env: &mut Machine| {
            vault.rename_vault(env, "new").unwrap();
            vault.save(env).unwrap()
        };
        for finish in [Vault::finish_round, Vault::stop_round] {
            for by_another_tab in [false, true] {
                let (mut vault, _) = entries(12);
                let saved = vault.save(env).unwrap();
                let mut round = prepare(&vault, &[&b], &kept);
                assert_eq!(*round.outcome(), Complete);
                assert!(round.take_answers().is_none());
                let (saved, error) = if by_another_tab {
                    let mut tab = crate::vault::testing::open(env, &saved).unwrap();
                    (saves(&mut tab, env), Error::SavedVaultChanged)
                } else {
                    (saves(&mut vault, env), Error::InvalidValue)
                };
                let before = snapshot(&vault);
                let refused = finish(&mut vault, &mut round, Some(&saved));
                assert_eq!(refused, Err(error));
                assert_eq!(snapshot(&vault), before);

                // They count again.
                let answers = round.take_answers().unwrap();
                assert!(round.take_answers().is_none());
                let mut round = prepare(&vault, &[&b], &answers);
                assert_eq!(*round.outcome(), Complete);
                if by_another_tab {
                    continue;
                }
                assert_eq!(
                    vault.finish_round(&mut round, Some(&saved)),
                    Ok(ToSave::File)
                );
                assert_eq!(visible(&vault).len(), 12);
                // Now the question is over, whatever happens to the round.
                let again = vault.finish_round(&mut round, Some(&saved));
                assert_eq!(again, Err(Error::InvalidValue));
                assert!(round.take_answers().is_none());
            }
        }
    }

    #[test]
    fn only_entries_without_an_answer_are_shown() {
        let (mut vault, mut b) = entries(12);
        change(&mut b, 1..=10, TRASH);
        let first = (shown(1..=10, Trashed), Answer::Keep);
        change(&mut b, 11..=12, ERASE);
        let one = answers(std::slice::from_ref(&first));
        let asked = Ask(shown(11..=12, Erased));
        assert_eq!(outcome(&vault, &[&b], &one), asked);

        let both = answers(&[first, (shown(11..=12, Erased), Answer::Accept)]);
        let left = finish(&mut vault, &[&b], &both);
        assert_eq!(left, (1..=10).map(id).collect::<Vec<_>>());
    }

    /// Every answer is for what was shown. Being trashed is less than being erased.
    #[test]
    fn trashed_entry_that_would_now_be_erased_is_asked_about_again() {
        for answer in [Answer::Accept, Answer::Keep] {
            // Not a large removal by now, and one that was never asked about.
            let (mut vault, mut b) = entries(12);
            change(&mut b, 1..=1, ERASE);
            change(&mut b, 2..=3, TRASH);
            let first = (shown(1..=2, Trashed), answer);
            let mut asked = shown(1..=1, Erased);
            asked.extend(shown(3..=3, Trashed));
            let one = answers(std::slice::from_ref(&first));
            assert_eq!(outcome(&vault, &[&b], &one), Ask(asked.clone()));

            let both = answers(&[first, (asked, Answer::Accept)]);
            let left = finish(&mut vault, &[&b], &both);
            assert_eq!(left.contains(&id(2)), answer == Answer::Keep);
            assert_eq!(left.len(), if answer == Answer::Keep { 10 } else { 9 });

            // The other way round, there is no need.
            let (mut vault, mut b) = entries(10);
            change(&mut b, 1..=10, TRASH);
            let one = answers(&[(shown(1..=10, Erased), answer)]);
            let left = finish(&mut vault, &[&b], &one).len();
            assert_eq!(left, if answer == Answer::Keep { 10 } else { 0 });
        }
    }

    /// By the time of the answer, only a few entries would be removed.
    #[test]
    fn answers_count_also_if_fewer_entries_would_be_removed() {
        let (mut vault, mut b) = entries(12);
        change(&mut b, 1..=3, TRASH);
        let some = answers(&[
            (shown(1..=1, Trashed), Answer::Keep),
            (shown(2..=12, Trashed), Answer::Accept),
        ]);
        let left = finish(&mut vault, &[&b], &some);
        assert_eq!(left.len(), 10);
        assert!(left.contains(&id(1)));
        // Entries that nobody removes get no tick.
        assert_eq!(vault.shared.entries[&id(4)].included, seen(&[at(B, 4)]));
    }

    #[test]
    fn later_answer_replaces_the_earlier_one() {
        let (mut vault, mut b) = entries(10);
        change(&mut b, 1..=10, TRASH);
        let all = answers(&[
            (shown(1..=10, Trashed), Answer::Keep),
            (shown(1..=9, Trashed), Answer::Accept),
        ]);
        assert_eq!(finish(&mut vault, &[&b], &all), [id(10)]);
    }

    /// Keeping needs more room than there is. The vault itself, and what the round
    /// would leave, both fit.
    #[test]
    fn entries_that_do_not_fit_are_shown_again() {
        let (mut vault, mut b) = entries(12);
        let notes = |number: u8| {
            let filler = Value::Bytes(vec![number; 1300 << 10]);
            Field::Single(at(B, number.into()), filler)
        };
        for number in 1..=10 {
            let entry = vault.shared.entries.get_mut(&id(number)).unwrap();
            entry.fields.insert(50, notes(number));
        }
        change(&mut b, 1..=10, ERASE);
        // Something else that takes the room. A file from storage has at most 4 MiB.
        let filler = Value::Bytes(vec![1; 3500 << 10]);
        let filler = Field::Single(at(B, 1), filler);
        b.shared.settings.insert(50, filler);

        let all = shown(1..=10, Erased);
        let keep = answers(&[(all.clone(), Answer::Keep)]);
        let mut round = prepare(&vault, &[&b], &keep);
        assert_eq!(*round.outcome(), RoundOutcome::TooLargeToKeep(all));
        // It is enough to let some of them go.
        let mut some = round.take_answers().unwrap();
        some.add(&shown(1..=6, Erased), Answer::Accept);
        let before = snapshot(&vault);
        assert_eq!(vault.finish(round), Ok(ToSave::Nothing));
        assert!(snapshot(&vault) == before);
        assert_eq!(finish(&mut vault, &[&b], &some).len(), 6);
    }

    /// After a split, the lists that B has seen no longer cover what this device
    /// wrote, and that decides what would be removed.
    #[test]
    fn entries_are_compared_after_a_split() {
        let own = place().1;
        let (mut vault, mut b) = entries(10);
        for (entry, tick) in vault.shared.entries.values_mut().zip(11..) {
            entry.included.add(&at(own, tick));
        }
        // B has seen other edits with the same stamps, by the copy.
        b.shared.entries.clone_from(&vault.shared.entries);
        change(&mut b, 1..=10, TRASH);
        let none = Answers::default();
        let asked = Ask(shown(1..=10, Trashed));
        assert_eq!(outcome(&vault, &[&b], &none), asked);
        b.notes.known = [(own, vec![Other::new(own, 5).known()])].into();
        let round = prepare(&vault, &[&b], &none);
        assert_eq!(*round.outcome(), Complete);
        let to_save = vault.finish(round).unwrap();
        assert!(matches!(to_save, ToSave::AsNewDevice { .. }));
        assert_eq!(visible(&vault).len(), 10);
    }

    /// The new tick is by the new id.
    #[test]
    fn copied_device_can_keep_entries() {
        let own = place().1;
        let (mut vault, mut b) = entries(10);
        let common = crate::Upload {
            sequence: 1,
            short_fingerprint: [1; 8],
            tick: 1,
        };
        for entry in vault.shared.entries.values_mut() {
            entry.included.add(&at(own, 1));
        }
        vault.notes.uploads = vec![common];
        b.shared.entries.clone_from(&vault.shared.entries);
        change(&mut b, 1..=10, ERASE);
        let mut claim = Other::new(own, 5).known();
        claim.recent = vec![common];
        b.notes.known = [(own, vec![claim])].into();

        let kept = answers(&[(shown(1..=10, Erased), Answer::Keep)]);
        assert_eq!(finish(&mut vault, &[&b], &kept).len(), 10);
        assert_ne!(vault.device, own);
        // After the 3 ticks for the record of the new device.
        let tick = at(vault.device, T + 12);
        let entry = &vault.shared.entries[&id(1)];
        assert_eq!(entry.included, seen(&[at(own, 1), at(B, 1), tick]));
    }

    #[test]
    fn refusal_for_size_comes_before_the_question() {
        let (vault, mut b) = entries(10);
        change(&mut b, 1..=10, TRASH);
        let mut c = Other::new(C, 1);
        b.slots = slots(8, 1, 200 << 10);
        c.slots = slots(9, 1, 200 << 10);
        let none = Answers::default();
        let refused = RoundOutcome::Refused(Error::TooLarge);
        assert_eq!(outcome(&vault, &[&b, &c], &none), refused);
    }
}
