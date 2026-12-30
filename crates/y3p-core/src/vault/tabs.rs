//! Several tabs with one saved vault, and saves that fail or whose reply is lost: what
//! every call checks that gives the client something to save.

use super::testing::{
    Machine, NOW, World, entry, example, example_saved, key, marked, name, new_device, open,
    open_as, place, ready, snapshot,
};
use crate::{
    Answers, ClockReport, Credential, DeviceId, Edit, EntryType, Error, Join, NewVault, Round,
    RoundOutcome, Saved, SavedState, StoredFile, ToSave, UploadMark, UploadNeed, UploadStart,
    Vault, crypto::HashSetting, read_header,
};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const CHANGED: Option<Error> = Some(Error::SavedVaultChanged);

/// A round without files. It must be complete.
fn round(vault: &Vault, env: &mut Machine) -> Round {
    let round = vault.prepare_round(env, &[], None, Answers::default());
    let round = round.unwrap();
    assert_eq!(*round.outcome(), RoundOutcome::Complete);
    round
}

fn sequence(saved: &Saved) -> u64 {
    read_header(&saved.file).unwrap().sequence
}

/// A saved vault, opened in two tabs.
fn two_tabs(env: &mut Machine) -> (Saved, Vault, Vault) {
    let saved = example().save(env).unwrap();
    let tabs = [&saved, &saved].map(|saved| open(env, saved).unwrap());
    let [one, other] = tabs;
    (saved, one, other)
}

// What is saved is not what the vault came from.

/// Nothing changes then, and the same call works with the right one.
#[test]
fn every_call_refuses_what_another_tab_saved() {
    let env = &mut Machine::at(NOW);
    let (saved, _, mut other) = two_tabs(env);
    let mut others = vec![];
    // Another file, with the same contents.
    others.push(other.save(env).unwrap());
    // The same file, with each other state.
    let state = saved.state;
    for state in [
        SavedState {
            mark: UploadMark::Started,
            ..state
        },
        SavedState {
            mark: UploadMark::Finished,
            ..state
        },
        SavedState {
            removed: true,
            ..state
        },
        SavedState {
            last_finished: Some(crate::FinishedUpload {
                content_digest: [1; 32],
                at_ms: 1,
                repeats: 0,
            }),
            ..state
        },
    ] {
        let file = saved.file.clone();
        others.push(Saved { file, state });
    }
    // A file that is damaged, or of another vault.
    others.push(marked(saved.file[1..].to_vec(), UploadMark::None));

    type Call = fn(&mut Vault, &mut Machine, Option<&Saved>) -> Option<Error>;
    let calls: [(&str, Call); 7] = [
        ("seal", |vault, env, saved| vault.seal(env, saved).err()),
        ("finish_round", |vault, env, saved| {
            let mut round = round(vault, env);
            vault.finish_round(&mut round, saved).err()
        }),
        ("stop_round", |vault, env, saved| {
            let mut round = round(vault, env);
            vault.stop_round(&mut round, saved).err()
        }),
        // These are only about a file.
        ("confirm_saved", |vault, _, saved| {
            saved.map_or(CHANGED, |saved| vault.confirm_saved(saved).err())
        }),
        ("export_started", |vault, _, saved| {
            saved.map_or(CHANGED, |saved| vault.export_started(saved).err())
        }),
        ("upload_started", |vault, _, saved| {
            let ready = ready(vault);
            saved.map_or(CHANGED, |saved| vault.upload_started(saved, ready).err())
        }),
        ("upload_finished", |vault, env, saved| {
            let (_, upload) = example().start_upload(&example_saved());
            saved.map_or(CHANGED, |saved| {
                vault.upload_finished(env, saved, &upload).err()
            })
        }),
    ];
    for (what, call) in calls {
        let mut vault = open(env, &saved).unwrap();
        vault.edit(env, entry(), vec![name("new")]).unwrap();
        let before = snapshot(&vault);
        for found in others.iter().map(Some).chain([None]) {
            assert_eq!(call(&mut vault, env, found), CHANGED, "{what}: {found:?}");
            assert_eq!(snapshot(&vault), before, "{what}");
        }
        assert_eq!(call(&mut vault, env, Some(&saved)), None, "{what}");
    }
}

/// A tab that did not notice the other one would write over its edit.
#[test]
fn stale_tab_makes_its_change_in_what_is_saved() {
    let env = &mut Machine::at(NOW);
    let (saved, mut one, mut other) = two_tabs(env);
    one.edit(env, entry(), vec![name("of one")]).unwrap();
    let after = one.seal(env, Some(&saved)).unwrap();

    let account = || Edit::Account(Some("of the other".to_owned().into()));
    other.edit(env, entry(), vec![account()]).unwrap();
    assert_eq!(other.seal(env, Some(&after)).err(), CHANGED);
    let mut other = open(env, &after).unwrap();
    other.edit(env, entry(), vec![account()]).unwrap();
    let last = other.seal(env, Some(&after)).unwrap();
    assert_eq!(sequence(&last), sequence(&saved) + 2);
    let list = open(env, &last).unwrap().list();
    assert_eq!(*list[0].name, "of one");
    assert_eq!(**list[0].account.as_ref().unwrap(), *"of the other");
}

/// The other tab saves an edit while an upload runs. The mark must not come beside that
/// edit, which is not in storage.
#[test]
fn upload_of_a_stale_tab_marks_nothing() {
    let env = &mut Machine::at(NOW);
    let (saved, mut one, _) = two_tabs(env);
    let (started, upload) = one.start_upload(&saved);
    let mut other = open(env, &started).unwrap();
    other.edit(env, entry(), vec![name("new")]).unwrap();
    let new = other.seal(env, Some(&started)).unwrap();
    let finished = one.upload_finished(env, &new, &upload);
    assert_eq!(finished.err(), CHANGED);
    let mut opened = open(env, &new).unwrap();
    assert_eq!(opened.upload_finished(env, &new, &upload), Ok(None));

    // Even if the client would save the state of the older file beside the new one.
    for mark in [UploadMark::Started, UploadMark::Finished] {
        let state = marked(started.file.clone(), mark).state;
        let file = new.file.clone();
        let opened = open(env, &Saved { file, state }).unwrap();
        assert_eq!(opened.needs_upload(env), Ok(UploadNeed::Now));
        let uploads: Vec<_> = opened.notes.uploads.iter().map(|u| u.sequence).collect();
        assert_eq!(uploads, [sequence(&started)]);
    }
}

/// While an upload runs, the other tab learns that this device was removed. The file is
/// still the uploaded one.
#[test]
fn upload_is_finished_in_what_another_tab_saved() {
    let env = &mut Machine::at(NOW);
    let (saved, mut one, _) = two_tabs(env);
    let (mut found, upload) = one.start_upload(&saved);
    found.state.removed = true;
    assert_eq!(one.upload_finished(env, &found, &upload).err(), CHANGED);
    let mut opened = open(env, &found).unwrap();
    let state = opened.upload_finished(env, &found, &upload).unwrap();
    let state = state.unwrap();
    assert_eq!(state.mark, UploadMark::Finished);
    assert!(state.removed && state.last_finished.is_some());
}

/// A state that is about another file is the same as one without a mark.
#[test]
fn mark_of_another_file_makes_no_difference() {
    let env = &mut Machine::at(NOW);
    let (saved, ..) = two_tabs(env);
    let other = marked(b"another file".to_vec(), UploadMark::Finished);
    let mixed = Saved {
        state: other.state,
        ..saved.clone()
    };
    for (opened, found) in [(&saved, &mixed), (&mixed, &saved)] {
        let mut vault = open(env, opened).unwrap();
        assert_eq!(vault.confirm_saved(found), Ok(()));
        let state = vault.export_started(found).unwrap();
        assert_eq!(state.file, saved.state.file);
    }
}

// Saves that fail.

/// The sequence is one more than that of the file it replaces, however often it is tried.
#[test]
fn change_is_not_saved_until_the_client_says_so() {
    let env = &mut Machine::at(NOW);
    let (first, mut vault, _) = two_tabs(env);
    vault.edit(env, entry(), vec![name("new")]).unwrap();
    let mut files = vec![];
    for _ in 0..3 {
        // Saving fails each time.
        let sealed = vault.seal(env, Some(&first)).unwrap();
        assert!(vault.needs_saving());
        assert_eq!(sequence(&sealed), sequence(&first) + 1);
        assert!(!files.contains(&sealed.state.file));
        files.push(sealed.state.file);
    }
    let second = vault.seal(env, Some(&first)).unwrap();
    vault.confirm_saved(&second).unwrap();
    assert!(!vault.needs_saving());
    // Twice makes no difference.
    vault.confirm_saved(&second).unwrap();
    // The one before is no longer saved.
    assert_eq!(vault.seal(env, Some(&first)).err(), CHANGED);
    let third = vault.seal(env, Some(&second)).unwrap();
    assert_eq!(sequence(&third), sequence(&first) + 2);
}

/// Only the last sealed file can be the one that is saved.
#[test]
fn file_that_failed_to_be_saved_is_not_taken_for_a_later_one() {
    let env = &mut Machine::at(NOW);
    let (first, mut vault, _) = two_tabs(env);
    let failed = vault.seal(env, Some(&first)).unwrap();
    vault.edit(env, entry(), vec![name("new")]).unwrap();
    let second = vault.seal(env, Some(&first)).unwrap();
    assert_eq!(sequence(&failed), sequence(&second));
    assert_eq!(vault.confirm_saved(&failed).err(), CHANGED);
    assert!(vault.needs_saving());
    vault.confirm_saved(&second).unwrap();
    assert!(!vault.needs_saving());
}

#[test]
fn edit_after_sealing_still_needs_saving() {
    let env = &mut Machine::at(NOW);
    let (first, mut vault, _) = two_tabs(env);
    vault.edit(env, entry(), vec![name("new")]).unwrap();
    let second = vault.seal(env, Some(&first)).unwrap();
    vault.edit(env, entry(), vec![name("newer")]).unwrap();
    vault.confirm_saved(&second).unwrap();
    assert!(vault.needs_saving());
    let third = vault.seal(env, Some(&second)).unwrap();
    vault.confirm_saved(&third).unwrap();
    assert!(!vault.needs_saving());
    assert_eq!(*open(env, &third).unwrap().list()[0].name, "newer");
}

/// The client never learned that the file was saved, and reads it the next time.
#[test]
fn next_call_finds_out_that_the_file_was_saved() {
    let env = &mut Machine::at(NOW);
    let (first, ..) = two_tabs(env);
    type Call = fn(&mut Vault, &mut Machine, &Saved);
    let calls: [Call; 5] = [
        |vault, env, saved| {
            let next = vault.seal(env, Some(saved)).unwrap();
            assert_eq!(sequence(&next), sequence(saved) + 1);
            vault.confirm_saved(&next).unwrap();
        },
        |vault, _, saved| {
            vault.export_started(saved).unwrap();
        },
        |vault, _, saved| {
            // It was looked at for the file before.
            let started = vault.upload_started(saved, ready(vault));
            assert_eq!(started, Ok(UploadStart::OtherFile));
            vault.start_upload(saved);
        },
        |vault, env, saved| {
            let mut round = round(vault, env);
            let to_save = vault.finish_round(&mut round, Some(saved));
            assert_eq!(to_save, Ok(ToSave::Nothing));
        },
        |vault, env, saved| {
            let mut round = round(vault, env);
            let to_save = vault.stop_round(&mut round, Some(saved));
            assert_eq!(to_save, Ok(ToSave::Nothing));
        },
    ];
    for call in calls {
        let mut vault = open(env, &first).unwrap();
        vault.edit(env, entry(), vec![name("new")]).unwrap();
        let second = vault.seal(env, Some(&first)).unwrap();
        assert!(vault.needs_saving());
        call(&mut vault, env, &second);
        assert!(!vault.needs_saving());
    }
}

/// The one before it is still saved, so it can go to storage. That does not hide the
/// change that is only in memory.
#[test]
fn saved_file_is_uploaded_although_the_next_save_failed() {
    let env = &mut Machine::at(NOW);
    let (first, mut vault, _) = two_tabs(env);
    vault.edit(env, entry(), vec![name("new")]).unwrap();
    vault.seal(env, Some(&first)).unwrap();
    let first = vault.finish_upload(env, &first);
    assert_eq!(first.state.mark, UploadMark::Finished);
    assert!(vault.needs_saving());
    let second = vault.seal(env, Some(&first)).unwrap();
    assert_eq!(sequence(&second), sequence(&first) + 1);
    assert_eq!(second.state.last_finished, first.state.last_finished);
    vault.confirm_saved(&second).unwrap();
    assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now));
}

/// A round after a save that failed says again that a file has to be saved.
#[test]
fn round_does_not_forget_a_failed_save() {
    let env = &mut Machine::at(NOW);
    let (first, mut vault, _) = two_tabs(env);
    vault.edit(env, entry(), vec![name("new")]).unwrap();
    vault.seal(env, Some(&first)).unwrap();
    for finish in [Vault::finish_round, Vault::stop_round] {
        let mut round = round(&vault, env);
        let to_save = finish(&mut vault, &mut round, Some(&first));
        assert_eq!(to_save, Ok(ToSave::File));
    }
}

/// The states are not saved either until they are read again.
#[test]
fn state_that_failed_to_be_saved_is_given_again() {
    let (mut world, mut a) = World::new();
    let mut b = world.join();
    let b_saved = b.save(&mut world.env).unwrap();
    world.sync(&mut a);
    world.remove(&mut a, b.device());
    world.upload(&mut a);
    for _ in 0..2 {
        let mut round = world.prepare(&b);
        assert_eq!(*round.outcome(), RoundOutcome::Removed);
        let to_save = b.finish_round(&mut round, Some(&b_saved)).unwrap();
        let ToSave::State(state) = to_save else {
            panic!("nothing to save: {to_save:?}");
        };
        assert!(state.removed && b.is_removed());
    }
    let mut after = b_saved.clone();
    after.state.removed = b.removed;
    let mut round = world.prepare(&b);
    let to_save = b.finish_round(&mut round, Some(&after));
    assert_eq!(to_save, Ok(ToSave::Nothing));

    // The same with the marks: what is saved decides.
    let env = &mut world.env;
    let (saved, mut vault, _) = two_tabs(env);
    vault.upload_started(&saved, ready(&vault)).unwrap();
    let (started, upload) = vault.start_upload(&saved);
    vault.export_started(&started).unwrap();
    let finished = vault.upload_finished(env, &started, &upload).unwrap();
    assert_eq!(finished.unwrap().mark, UploadMark::Finished);
    // The edit goes into a file that does not have the mark that was not saved.
    vault.edit(env, entry(), vec![name("new")]).unwrap();
    let next = vault.seal(env, Some(&started)).unwrap();
    assert_eq!(next.state.mark, UploadMark::None);
    assert!(next.state.last_finished.is_some());
}

// New vaults and new ids.

#[test]
fn new_vault_is_saved_where_nothing_is() {
    let env = &mut Machine::at(NOW);
    let new = NewVault {
        password: "horse-battery",
        setting: HashSetting::LowMemory,
        vault_name: "Home",
        device_name: "Laptop",
        kit: None,
    };
    let (mut vault, _) = Vault::create(env, &new, ClockReport::default()).unwrap();
    assert!(vault.needs_saving());
    let there = example_saved();
    assert_eq!(vault.seal(env, Some(&there)).err(), CHANGED);
    let mut round = round(&vault, env);
    assert_eq!(vault.finish_round(&mut round, None), Ok(ToSave::File));
    for _ in 0..2 {
        // Saving fails the first time.
        assert_eq!(sequence(&vault.seal(env, None).unwrap()), 1);
        assert!(vault.needs_saving());
    }
    let first = vault.seal(env, None).unwrap();
    vault.confirm_saved(&first).unwrap();
    assert!(!vault.needs_saving());
    // Now it must be there.
    assert_eq!(vault.seal(env, None).err(), CHANGED);
    assert_eq!(sequence(&vault.seal(env, Some(&first)).unwrap()), 2);
}

/// Two tabs join the same vault, or both restore the same file. The first one is saved
/// and goes on. The other one must not write over that.
#[test]
fn second_tab_that_becomes_a_new_device_overwrites_nothing() {
    let (mut world, vault) = World::new();
    let backup = world.stored[&vault.device()].clone();

    let key = key();
    let (clock, credential) = (ClockReport::default(), Credential::Key(&key));
    let start = |env: &mut Machine, how: &str| match how {
        "join" => {
            let files = [StoredFile {
                device: place().1,
                bytes: &backup,
            }];
            let join = Join {
                vault: place().0,
                device: None,
                files: &files,
                listed: None,
                credential,
                device_name: "Phone",
                pairing: None,
            };
            Vault::join(env, &join, clock).unwrap().vault
        }
        _ => {
            let restored = Vault::restore_backup(env, &backup, credential, "Phone", clock);
            new_device(restored).vault
        }
    };
    let env = &mut world.env;
    for how in ["join", "restore a backup"] {
        // Only for the device id: neither of them gives out a file yet.
        env.fills = 2;
        let [mut one, mut other] = [start(env, how), start(env, how)];
        assert_eq!(env.fills, 0, "{how}");
        env.fills = u64::MAX;
        assert_ne!(one.device(), other.device());

        let first = one.seal(env, None).unwrap();
        one.confirm_saved(&first).unwrap();
        let edits = vec![name("of one")];
        let id = one.add_entry(env, EntryType::Token, edits).unwrap();
        let second = one.seal(env, Some(&first)).unwrap();
        one.confirm_saved(&second).unwrap();

        for saved in [&first, &second] {
            assert_eq!(other.seal(env, Some(saved)).err(), CHANGED, "{how}");
            assert!(other.needs_saving());
        }
        let other = open_as(env, &second, one.device()).unwrap();
        assert!(other.list().iter().any(|entry| entry.id == id));
    }
}

/// A new device has no file until the client seals one, and it can try again.
#[test]
fn first_file_of_a_new_device_is_not_saved_yet() {
    let (mut world, vault) = World::new();
    let backup = world.stored[&vault.device()].clone();
    let mut new = world.restore(&backup);
    let env = &mut world.env;
    assert_eq!(new.needs_upload(env), Ok(UploadNeed::SaveFirst));
    for _ in 0..2 {
        // Saving fails the first time.
        assert!(new.needs_saving());
        let first = new.seal(env, None).unwrap();
        assert_eq!(sequence(&first), 1);
    }
    let first = new.seal(env, None).unwrap();
    new.confirm_saved(&first).unwrap();
    assert!(!new.needs_saving());
}

/// This device was copied. Until its first file under the new id is saved, the file under
/// the old one is.
#[test]
fn split_replaces_the_file_of_the_old_id() {
    let (mut world, mut other) = World::new();
    let saved = other.save(&mut world.env).unwrap();
    let mut vault = open(&world.env, &saved).unwrap();
    other.edit(&world.env, entry(), vec![name("new")]).unwrap();
    world.upload(&mut other);

    let ready_for_old = ready(&vault);
    let mut round = world.prepare(&vault);
    let to_save = vault.finish_round(&mut round, Some(&saved)).unwrap();
    let new = vault.device();
    let old = place().1;
    assert_eq!(to_save, ToSave::AsNewDevice { old, new });
    let env = &mut world.env;
    assert_eq!(vault.needs_upload(env), Ok(UploadNeed::SaveFirst));
    // The old file is no upload of the new id. Its owner can still get a copy.
    let notes = vault.notes.clone();
    for ready in [ready_for_old, ready(&vault)] {
        let started = vault.upload_started(&saved, ready);
        assert_eq!(started, Ok(UploadStart::OtherFile));
    }
    let exported = Saved {
        state: vault.export_started(&saved).unwrap(),
        ..saved.clone()
    };
    assert_eq!(exported.state.mark, UploadMark::Started);
    assert_eq!(vault.notes, notes);

    for _ in 0..2 {
        // Saving fails the first time.
        let first = vault.seal(env, Some(&exported)).unwrap();
        let header = read_header(&first.file).unwrap();
        assert_eq!((header.device, header.sequence), (new, 1));
        assert_eq!(first.state.mark, UploadMark::None);
    }
    let first = vault.seal(env, Some(&exported)).unwrap();
    vault.confirm_saved(&first).unwrap();
    assert!(!vault.needs_saving());
    assert_eq!(vault.seal(env, Some(&exported)).err(), CHANGED);
    let devices: Vec<DeviceId> = vault.devices().iter().map(|info| info.id).collect();
    assert!(devices.contains(&new));
    let edits = vec![name("Mail")];
    vault.add_entry(env, EntryType::Token, edits).unwrap();
    assert_eq!(sequence(&vault.seal(env, Some(&first)).unwrap()), 2);
}
