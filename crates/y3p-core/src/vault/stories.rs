//! Restored and copied devices over several rounds: whose edits are left at the end
//! (sections 7, 10 and 11 of merging). The rules one by one are tested
//! beside their code.

use super::testing::{
    DAY, Machine, NOW, Other, PASSWORD, T, World, code, entry, example, later_password, name, open,
    password, passwords, place, secret, short_of, snapshot, text, with_password,
};
use crate::crypto::HashSetting;
use crate::test_tools::argon2id_runs;
use crate::testing::{B, at};
use crate::{
    Approval, ClockCheck, ClockReport, Credential, DeviceId, EntryId, Error, Field, Join, KitKind,
    OldSlots, Report, RoundOutcome, Saved, StoredFile, ToSave, UploadCheck, UploadStart, Vault,
};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// The device of the example, which the others call D or C.
fn own() -> DeviceId {
    place().1
}

/// The entries that are not in the trash.
fn visible(vault: &Vault) -> Vec<EntryId> {
    let list = vault.list().into_iter();
    let list = list.filter(|entry| entry.in_trash.is_none());
    list.map(|entry| entry.id).collect()
}

fn conflicts(vault: &Vault) -> usize {
    vault.list().iter().map(|entry| entry.conflicts.len()).sum()
}

// Backups.

/// The backup is a file that was never uploaded. Nobody was copied here.
#[test]
fn device_knows_its_own_backup() {
    let (mut world, mut d, _, saved) = with_password();
    let mut d2 = open(&world.env, &saved).unwrap();
    let backup = world.export(&mut d2);
    let mut n = world.restore(&backup);
    assert_eq!(world.sync(&mut n), []);

    assert_eq!(world.sync(&mut d2), []);
    assert_eq!(d2.device(), own());
    assert_eq!(d2.devices().len(), 2);
    // An earlier state of the device does not know the backup, so it is a copy.
    d.save(&mut world.env).unwrap();
    world.sync(&mut d);
    assert_ne!(d.device(), own());
}

#[test]
fn erased_entry_does_not_come_back_with_a_backup() {
    let (mut world, mut d, id, _) = with_password();
    let env = &mut world.env;
    let edits = vec![password("secret")];
    let erased = d.add_entry(env, crate::EntryType::Password, edits).unwrap();
    d.edit(env, id, vec![password("second")]).unwrap();
    let backup = world.export(&mut d);
    world.env.now += 1000;
    d.trash(&world.env, erased).unwrap();
    d.erase(&world.env, erased).unwrap();
    d.edit(&world.env, id, vec![password("third")]).unwrap();
    d.save(&mut world.env).unwrap();

    let mut n = world.restore(&backup);
    world.sync(&mut n);
    assert_eq!(world.sync(&mut d), []);
    world.sync(&mut n);
    for vault in [&d, &n] {
        assert_eq!(vault.list().len(), 2);
        assert_eq!(conflicts(vault), 0);
        assert_eq!(passwords(vault, id), ["second", "start", "third"]);
    }
    assert_eq!(d.device(), own());
}

/// Two copies write with the same stamp. Only a backup of the first one says so, and
/// that one was never uploaded.
#[test]
fn copy_is_found_through_a_backup() {
    let (mut world, mut d, id, saved) = with_password();
    let mut copy = open(&world.env, &saved).unwrap();
    d.edit(&world.env, id, vec![password("of d")]).unwrap();
    let backup = world.export(&mut d);
    copy.edit(&world.env, id, vec![password("of the copy")])
        .unwrap();
    let stamps = [&d, &copy].map(|vault| vault.shared.entries[&id].included.clone());
    assert_eq!(stamps[0], stamps[1]);

    let mut n = world.restore(&backup);
    world.sync(&mut n);
    assert_eq!(world.sync(&mut copy), []);
    assert_ne!(copy.device(), own());
    // The one that made the backup knows it, also when others tell.
    world.sync(&mut n);
    assert_eq!(world.sync(&mut d), []);
    assert_eq!(d.device(), own());
    for vault in [&copy, &n, &d] {
        assert_eq!(passwords(vault, id), ["of d", "of the copy", "start"]);
    }
}

/// The dates in a backup count. Otherwise all devices would say that the entry is in the
/// trash since 60 days ago.
#[test]
fn slow_clock_is_noticed_when_restoring() {
    let (mut world, mut a) = World::new();
    let backup = world.export(&mut a);
    world.env.now = NOW - 60 * DAY;
    let mut n = world.restore(&backup);
    assert_eq!(n.clock(), ClockCheck::Wrong);
    n.trash(&world.env, entry()).unwrap();
    assert_eq!(n.list()[0].in_trash, Some(NOW));
    let saved = n.save(&mut world.env).unwrap();
    // It is still noticed when the vault is opened again.
    let n = super::testing::open_as(&world.env, &saved, n.device());
    let mut n = n.unwrap();
    assert_eq!(n.clock(), ClockCheck::Wrong);
    world.sync(&mut n);

    world.env.now = NOW;
    world.sync(&mut a);
    assert_eq!(a.list()[0].in_trash, Some(NOW));
}

/// The storage that removed the device is not read while restoring. In a round with
/// it, the backup would be a newer file of a removed device, and be dropped.
#[test]
fn backup_newer_than_the_removal_keeps_its_edits() {
    let (mut world, mut d, id, _) = with_password();
    let mut a = world.join();
    d.edit(&world.env, id, vec![password("offline")]).unwrap();
    let backup = world.export(&mut d);
    world.remove(&mut a, own());
    world.upload(&mut a);
    let mark = a.shared.removal(own()).unwrap();
    assert!(mark.sequence < crate::read_header(&backup).unwrap().sequence);

    let mut n = world.restore(&backup);
    assert_eq!(world.sync(&mut n), []);
    assert!(n.shared.is_removed(own()));
    world.sync(&mut a);
    for vault in [&n, &a] {
        assert_eq!(passwords(vault, id), ["offline", "start"]);
    }
}

// Copies.

/// An image of A that is 25 uploads old. B's notes list only the last 20 uploads, but
/// A's own file has them all.
#[test]
fn old_image_brings_nothing_back() {
    let (mut world, mut a, id, _) = with_password();
    let mut b = world.join();
    let env = &mut world.env;
    let edits = vec![password("secret")];
    let erased = a.add_entry(env, crate::EntryType::Password, edits).unwrap();
    let image = world.upload(&mut a);
    world.env.now += 1000;
    a.edit(&world.env, id, vec![password("new")]).unwrap();
    a.trash(&world.env, erased).unwrap();
    a.erase(&world.env, erased).unwrap();
    a.trash(&world.env, entry()).unwrap();
    for number in 0..25 {
        a.rename_vault(&world.env, &number.to_string()).unwrap();
        world.upload(&mut a);
    }
    world.sync(&mut b);
    let before = a.list();

    let mut old = open(&world.env, &image).unwrap();
    assert_eq!(world.sync(&mut old), []);
    assert_ne!(old.device(), own());
    world.sync(&mut a);
    world.sync(&mut b);
    for vault in [&old, &a, &b] {
        assert_eq!(vault.list(), before);
        assert_eq!(passwords(vault, id), ["new", "start"]);
    }
}

/// A saves a file and is copied, then uploads exactly this file. What it holds was
/// seen by B, which puts an entry in the trash.
fn copied_before_the_upload() -> (World, Vault, EntryId, Saved) {
    let (mut world, mut a, id, _) = with_password();
    let mut b = world.join();
    world.sync(&mut a);
    a.edit(&world.env, id, vec![password("new")]).unwrap();
    let saved = a.save(&mut world.env).unwrap();
    world.upload_saved(&mut a, &saved);
    world.sync(&mut b);
    b.trash(&world.env, id).unwrap();
    world.upload(&mut b);
    (world, b, id, saved)
}

#[test]
fn saved_file_in_storage_is_an_upload_of_this_device() {
    let (mut world, _, id, saved) = copied_before_the_upload();
    let mut copy = open(&world.env, &saved).unwrap();
    let sequence = crate::read_header(&saved.file).unwrap().sequence;
    let check = copy.check_before_upload(Some(&world.stored[&own()]));
    assert!(matches!(check, Ok(UploadCheck::Continue(_))));
    assert_eq!(world.round(&mut copy), (vec![], ToSave::File));
    assert_eq!(copy.device(), own());
    let last = copy.notes.uploads.last().unwrap();
    assert_eq!(last.sequence, sequence);
    assert_eq!(last.short_fingerprint, short_of(&saved.file));
    assert_eq!(copy.notes.uploaded.unwrap().0, sequence);
    assert!(!visible(&copy).contains(&id));

    // Its next upload overwrites nothing that it does not have.
    copy.edit(&world.env, entry(), vec![name("of the copy")])
        .unwrap();
    assert_eq!(world.sync(&mut copy), []);
    assert_eq!(copy.device(), own());

    // The own file alone is enough.
    world.stored = [(own(), saved.file.clone())].into();
    let mut copy = open(&world.env, &saved).unwrap();
    world.round(&mut copy);
    assert_eq!(copy.device(), own());
}

/// Only B's notes say that the file was in storage. That is nothing about what is
/// there now.
#[test]
fn saved_file_in_the_notes_of_others_is_an_upload_too() {
    let (mut world, b, id, saved) = copied_before_the_upload();
    world.stored.remove(&own());
    let files = [crate::StoredFile {
        device: b.device(),
        bytes: &world.stored[&b.device()],
    }];
    let mut copy = open(&world.env, &saved).unwrap();
    let uploaded = copy.notes.uploaded;
    let round = copy.prepare_round(&mut world.env, &files, None, crate::Answers::default());
    let round = round.unwrap();
    assert_eq!(*round.outcome(), RoundOutcome::Complete);
    assert_eq!(copy.finish(round), Ok(ToSave::File));
    assert_eq!(copy.device(), own());
    let last = copy.notes.uploads.last().unwrap();
    assert_eq!(last.short_fingerprint, short_of(&saved.file));
    assert!(uploaded.is_some());
    assert_eq!(copy.notes.uploaded, uploaded);
    assert!(!visible(&copy).contains(&id));
}

/// A saves a file but gets no reply, so it does not know that this is the saved one. A copy
/// uploads exactly this file, and B puts an entry in the trash after seeing it. Storage has
/// the file, or only B's notes say that it was there.
#[test]
fn saved_file_whose_save_got_no_reply_is_an_upload_too() {
    for is_stored in [true, false] {
        let (mut world, mut a, id, before) = with_password();
        let mut b = world.join();
        a.edit(&world.env, id, vec![password("new")]).unwrap();
        let saved = a.seal(&mut world.env, Some(&before)).unwrap();
        let mut copy = open(&world.env, &saved).unwrap();
        world.upload_saved(&mut copy, &saved);
        world.sync(&mut b);
        b.trash(&world.env, id).unwrap();
        world.upload(&mut b);

        if !is_stored {
            world.stored.remove(&own());
        }
        let mut round = world.prepare(&a);
        assert_eq!(*round.outcome(), RoundOutcome::Complete);
        let to_save = a.finish_round(&mut round, Some(&saved));
        assert_eq!(to_save, Ok(ToSave::File));
        assert_eq!(a.device(), own());
        let last = a.notes.uploads.last().unwrap();
        assert_eq!(last.short_fingerprint, short_of(&saved.file));
        assert!(!visible(&a).contains(&id));
    }
}

/// The same file is in storage when A wants to upload. That is no reason for a round. The
/// upload only starts again, because A knows by then what is saved.
#[test]
fn upload_finds_out_which_file_is_saved() {
    let (mut world, mut a, id, before) = with_password();
    a.edit(&world.env, id, vec![password("new")]).unwrap();
    let saved = a.seal(&mut world.env, Some(&before)).unwrap();
    for is_known in [false, true] {
        let check = a.check_before_upload(Some(&saved.file));
        let Ok(UploadCheck::Continue(ready)) = check else {
            panic!("not ready: {check:?}");
        };
        let started = a.upload_started(&saved, ready).unwrap();
        assert_eq!(matches!(started, UploadStart::Upload(..)), is_known);
        assert_eq!(matches!(started, UploadStart::OtherFile), !is_known);
    }
}

/// The save failed, so the file before is still the saved one, which a copy uploads.
#[test]
fn file_that_was_never_saved_does_not_hide_the_saved_one() {
    let (mut world, mut a, id, _) = with_password();
    a.edit(&world.env, id, vec![password("new")]).unwrap();
    let saved = a.save(&mut world.env).unwrap();
    let mut copy = open(&world.env, &saved).unwrap();
    world.upload_saved(&mut copy, &saved);
    a.edit(&world.env, id, vec![password("newer")]).unwrap();
    a.seal(&mut world.env, Some(&saved)).unwrap();

    let mut round = world.prepare(&a);
    let to_save = a.finish_round(&mut round, Some(&saved));
    assert_eq!(to_save, Ok(ToSave::File));
    assert_eq!(a.device(), own());
    let last = a.notes.uploads.last().unwrap();
    assert_eq!(last.short_fingerprint, short_of(&saved.file));
}

/// The stopped round changes the notes, so there is a new saved file. The next round
/// must still know the one before.
#[test]
fn stopped_round_remembers_that_the_saved_file_left() {
    let (mut world, _, _, saved) = copied_before_the_upload();
    let mut copy = open(&world.env, &saved).unwrap();
    let round = world.prepare(&copy);
    assert_eq!(*round.outcome(), RoundOutcome::Complete);
    assert_eq!(copy.stop(round), Ok(ToSave::File));
    let saved = copy.save(&mut world.env).unwrap();
    let mut copy = open(&world.env, &saved).unwrap();
    assert_eq!(world.round(&mut copy).0, []);
    assert_eq!(copy.device(), own());
}

/// Not if this device was removed: then nothing of the round stays.
#[test]
fn removed_device_does_not_remember_that_the_saved_file_left() {
    let (mut world, mut b, _, saved) = copied_before_the_upload();
    world.remove(&mut b, own());
    world.upload(&mut b);
    let mut copy = open(&world.env, &saved).unwrap();
    let uploads = copy.notes.uploads.clone();
    let after = world.learn_removal(&mut copy, &saved);
    assert_eq!(after.file, saved.file);
    assert_eq!(copy.notes.uploads, uploads);
}

/// Somebody copied the saved file by hand and restored it. As long as it is the saved
/// file, there is no edit that the restored one does not have.
#[test]
fn saved_file_copied_by_hand_is_known_while_it_is_saved() {
    let (mut world, mut d, id, _) = with_password();
    d.edit(&world.env, id, vec![password("new")]).unwrap();
    let saved = d.save(&mut world.env).unwrap();
    let mut n = world.restore(&saved.file);
    world.sync(&mut n);
    for (sealed_again, splits) in [(false, false), (true, true)] {
        let mut d = open(&world.env, &saved).unwrap();
        if sealed_again {
            d.save(&mut world.env).unwrap();
        }
        assert_eq!(world.round(&mut d).0, []);
        assert_eq!(d.device() != own(), splits);
    }
}

/// Device D is gone, and its file with it. Only a backup of it is known, or its older
/// file is in storage.
#[test]
fn backups_cause_no_reports() {
    let (mut world, mut d, ..) = with_password();
    let mut a = world.join();
    d.edit(&world.env, entry(), vec![name("new")]).unwrap();
    let backup = world.export(&mut d);
    let mut n = world.restore(&backup);
    // Once it was seen, the real file is missed.
    let missing = [Report::Missing(own())];
    for expected in [&[][..], &missing] {
        if !expected.is_empty() {
            world.stored.remove(&own());
        }
        for _ in 0..2 {
            assert_eq!(world.sync(&mut n), expected);
            assert_eq!(world.sync(&mut a), expected);
        }
    }

    // A device that never saw another file of D does not miss it.
    let mut n = world.restore(&backup);
    let round = n.prepare_round(&mut world.env, &[], Some(&[]), crate::Answers::default());
    let round = round.unwrap();
    let known = n.notes.known.keys().copied().collect::<Vec<_>>();
    assert_eq!(known, [own()]);
    assert_eq!(round.reports().collect::<Vec<_>>(), []);
    // Its mark for D names no file.
    n.remove_device(&Machine::at(NOW + DAY), own(), None)
        .unwrap();
    let mark = n.shared.removal(own()).unwrap();
    assert_eq!((mark.sequence, mark.short_fingerprint), (0, [0; 8]));
}

// Later versions.

/// An updated device has set a password with a setting that this version does not know, or has
/// taken the master password away. Its file is merged, and only the password itself needs an
/// update.
#[test]
fn password_slot_of_a_later_version_is_merged() {
    let (secret, code) = (secret(), code());
    let by_password = |password| Credential::Password {
        password,
        secret: &secret,
    };
    for contents in [&[3; 200][..], &[]] {
        let (mut world, mut vault) = World::new();
        let old = world.stored[&own()].clone();
        let mut b = Other::new(B, 1);
        b.slots = later_password(at(B, T + 100), contents);
        let name = Field::Single(at(B, T + 101), text("Renamed"));
        b.shared.settings.insert(1, name);
        world.stored.insert(B, b.file());

        let changed = Report::PasswordChanged {
            device: B,
            date_ms: NOW,
        };
        assert_eq!(world.sync(&mut vault), [changed]);
        assert_eq!(*vault.name(), "Renamed");
        assert_eq!(vault.slots, b.slots);
        assert_eq!(vault.kit(), example().kit());
        assert!(vault.old_slots(&old).unwrap().password);

        let env = &mut world.env;
        let unlock = |env: &Machine, saved: &Saved, credential| {
            let clock = ClockReport::default();
            Vault::unlock(env, saved, place(), credential, clock).err()
        };
        let saved = vault.save(env).unwrap();
        let runs = argon2id_runs();
        let refused = unlock(env, &saved, by_password(PASSWORD));
        assert_eq!(refused, Some(Error::NeedsNewerVersion));
        assert_eq!(argon2id_runs(), runs);
        assert_eq!(unlock(env, &saved, Credential::Recovery(&code)), None);

        // Whether or not the old password still opens an older file.
        let mut join = |files: &[(DeviceId, &[u8])], credential| {
            let files = files.iter().map(|(device, bytes)| StoredFile {
                device: *device,
                bytes,
            });
            let join = Join {
                vault: place().0,
                device: None,
                files: &files.collect::<Vec<_>>(),
                listed: None,
                credential,
                device_name: "Phone",
                pairing: None,
            };
            Vault::join(env, &join, ClockReport::default()).err()
        };
        let b_file = b.file();
        let (new, both) = ((B, &b_file[..]), [(B, &b_file[..]), (own(), &old[..])]);
        for files in [&[new][..], &both] {
            for password in [PASSWORD, "wrong password"] {
                let refused = join(files, by_password(password));
                assert_eq!(refused, Some(Error::NeedsNewerVersion));
            }
            assert_eq!(join(files, Credential::Recovery(&code)), None);
        }

        // Nothing that this version opens would be left.
        let before = snapshot(&vault);
        let strict = vault
            .new_kit(env, Approval::for_tests(&vault), KitKind::Strict)
            .err();
        assert_eq!(strict, Some(Error::NeedsNewerVersion));
        assert_eq!(snapshot(&vault), before);
        assert!(
            vault
                .new_kit(env, Approval::for_tests(&vault), KitKind::Normal)
                .is_ok()
        );
        let setting = HashSetting::LowMemory;
        vault
            .change_password(env, Approval::for_tests(&vault), "new password", setting)
            .unwrap();
        assert!(
            vault
                .new_kit(env, Approval::for_tests(&vault), KitKind::Strict)
                .is_ok()
        );
        assert_eq!(world.sync(&mut vault), []);
        let saved = vault.save(&mut world.env).unwrap();
        assert_eq!(
            unlock(&world.env, &saved, by_password("new password")),
            None
        );
    }
}

/// Like an empty slot for the kit, it opens with nothing, before and after.
#[test]
fn empty_password_slot_is_no_old_password() {
    let (mut world, mut vault) = World::new();
    vault.slots = later_password(at(own(), T + 100), &[]);
    let mut b = Other::new(B, 1);
    b.slots = later_password(at(B, T + 101), &[]);
    world.stored.insert(B, b.file());
    assert_eq!(world.sync(&mut vault), []);
    vault
        .change_password(
            &mut world.env,
            Approval::for_tests(&vault),
            "new password",
            HashSetting::LowMemory,
        )
        .unwrap();
    assert_eq!(vault.old_slots(&b.file()), Ok(OldSlots::default()));
}
