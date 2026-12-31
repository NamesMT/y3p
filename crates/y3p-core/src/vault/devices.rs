//! New devices, which join a vault or restore a backup of it (section 10 of
//! merging), and removed ones (section 6).

use std::fmt;

use zeroize::Zeroizing;

#[cfg(doc)]
use super::OtherCopy;
use super::open::{Opened, Prepared, find_key, open_one};
use super::rounds::Input;
use super::{
    Answers, Credential, DEVICE_ADDED, DEVICE_NAME, Report, RoundOutcome, StoredFile, Vault,
    device_record, name_in, name_value,
};
use crate::body::READER_VERSION;
use crate::cbor::Value;
use crate::crypto::{SecretKey, VaultKey};
use crate::file::short;
use crate::shared::RemovalMark;
use crate::{
    ClockReport, DeviceId, Env, Error, Field, Pairing, Record, Slot, VaultId, fingerprint,
};

/// A device in the shared contents of the vault.
#[derive(Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: DeviceId,
    /// Empty if there is none.
    pub name: Zeroizing<String>,
    /// The clock of that device when it started, in milliseconds since 1970.
    pub added_ms: Option<u64>,
    pub removed: bool,
    /// Whether it is this one. A device that took a new id is no longer the one with
    /// its earlier id.
    pub this: bool,
}

/// Leaves out the name.
impl fmt::Debug for DeviceInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceInfo")
            .field("id", &self.id)
            .field("added_ms", &self.added_ms)
            .field("removed", &self.removed)
            .field("this", &self.this)
            .finish_non_exhaustive()
    }
}

/// What a new device needs to join a synced vault.
#[derive(Clone, Copy)]
pub struct Join<'a> {
    pub vault: VaultId,
    /// The id that this device will have, if the client had to tell the storage before
    /// ([`DeviceId::random`]). Otherwise a new one.
    pub device: Option<DeviceId>,
    /// Every file in storage that could be downloaded, at most one for each device.
    pub files: &'a [StoredFile<'a>],
    /// The devices that have a file in storage, if the client knows them.
    pub listed: Option<&'a [DeviceId]>,
    pub credential: Credential<'a>,
    pub device_name: &'a str,
    /// If the user has a pairing code. It must be for the same vault.
    pub pairing: Option<&'a Pairing>,
}

/// A vault on a new device. It exists only in memory: as after [`Vault::create`], the
/// client reads what is saved in its place, calls [`Vault::seal`] with that, saves the
/// result together with the secret key, and calls [`Vault::confirm_saved`].
///
/// Nothing may be saved there yet. If another tab was faster, `seal` gives
/// `SavedVaultChanged`, and the client opens the vault of that one instead. So there is
/// one place for the new vault of a vault id, whatever its new device id is. For a removed
/// device it is beside the place of its old vault, which stays and is only shown: see
/// [`Vault::is_removed`].
///
/// Only when the first file is saved does the client say that it worked: `seal` can still
/// give `TooLarge`, because this device has a record of its own in the vault.
#[derive(Debug)]
pub struct NewDevice {
    pub vault: Vault,
    /// [`Vault::secret`], which the device needs for every later unlock with the master
    /// password.
    pub secret: SecretKey,
    pub reports: Vec<Report>,
    /// The devices that were removed in the backup, by ascending id. A backup takes these
    /// removals back: see section 10 of merging, step 3. Only a round with storage can bring
    /// them again, so the client names these devices once the vault is restored. Empty after
    /// joining.
    pub not_removed: Vec<DeviceId>,
}

/// Where the contents of a new device come from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Storage,
    Backup,
}

/// A backup that was opened.
#[derive(Debug)]
pub enum Restored {
    /// On a new device.
    New(Box<NewDevice>),
    /// The file needs a later version, so it is only shown. The vault is
    /// read-only, and there is nothing to save.
    ReadOnly(Box<Vault>),
}

impl Vault {
    /// Joins a synced vault as a new device. Everything happens in memory, and nothing is
    /// sealed yet: see [`NewDevice`].
    ///
    /// The errors are those of "Finding the key among several files" (section 6 of
    /// the format), and `WrongCredential` if the credential opens only an older file:
    /// the master password or the kit was changed since. `StorageChanged` if nothing opens
    /// and no file fits the pairing code: the credential can be right. `TooLarge` for a
    /// name over 1 KiB, or if the files together make a vault that is too large.
    /// `WrongPlace` for a pairing code of another vault. `InvalidValue` for a device id that is
    /// known in the vault or in storage.
    ///
    /// With the vault key as the credential, nobody has typed a password or a kit, so no
    /// report says that they were changed. The client then does what
    /// [`Report::PasswordChanged`] says.
    ///
    /// Runs Argon2id at most 16 times with a master password, and once more only if the
    /// merged vault has another password slot than the one that gave the key.
    ///
    /// Takes 8 random bytes for the device id, or none if there is one.
    pub fn join(
        env: &mut dyn Env,
        join: &Join<'_>,
        clock: ClockReport,
    ) -> Result<NewDevice, Error> {
        if join
            .pairing
            .is_some_and(|pairing| pairing.vault != join.vault)
        {
            return Err(Error::WrongPlace);
        }
        name_value(join.device_name)?;
        let slots = join.pairing.map(|pairing| pairing.slots);
        let found = find_key(join.vault, join.files, join.credential, slots)?;
        Self::new_device(env, found, join, clock, Source::Storage)
    }

    /// Restores a backup on a device that does not have the vault. If the vault is there,
    /// also that of a removed device, the client never saves the result: the user picks
    /// values from the backup instead ([`Vault::compare`]), or turns it into a separate vault
    /// ([`OtherCopy::copy_to`]).
    ///
    /// Everything happens in memory, as in [`Vault::join`]. A backup is accepted from any
    /// vault and device. Storage is not read: its files come with the first round of the new
    /// device. The errors are those of opening one file, and `TooLarge` if no file has room for
    /// what the new device adds. [`OtherCopy::open`] opens such a backup all the same.
    ///
    /// Takes 8 random bytes, for the device id.
    pub fn restore_backup(
        env: &mut dyn Env,
        file: &[u8],
        credential: Credential<'_>,
        device_name: &str,
        clock: ClockReport,
    ) -> Result<Restored, Error> {
        let opened = open_one(file, None, credential)?;
        if opened.header.min_reader > READER_VERSION {
            let vault = Self::from_opened(opened);
            return Ok(Restored::ReadOnly(Box::new(vault)));
        }
        name_value(device_name)?;
        // The round reads the contents again.
        let Opened { header, key, .. } = opened;
        let slot = Prepared::new(credential)?.slot(&header.slots).cloned();
        let files = [StoredFile {
            device: header.device,
            bytes: file,
        }];
        let join = Join {
            vault: header.vault,
            device: None,
            files: &files,
            listed: None,
            credential,
            device_name,
            pairing: None,
        };
        let device = Self::new_device(env, (key, slot), &join, clock, Source::Backup)?;
        Ok(Restored::New(Box::new(device)))
    }

    /// Steps 2 to 6 of section 10 of merging, with the vault key and the slot that the
    /// credential opened for it.
    fn new_device(
        env: &mut dyn Env,
        (key, opened): (VaultKey, Option<Slot>),
        join: &Join<'_>,
        clock: ClockReport,
        source: Source,
    ) -> Result<NewDevice, Error> {
        let device = match join.device {
            Some(device) => device,
            None => DeviceId::random(env)?,
        };
        let mut stored = join.files.iter().map(|file| file.device);
        let is_listed = join.listed.is_some_and(|listed| listed.contains(&device));
        if is_listed || stored.any(|stored| stored == device) {
            return Err(Error::InvalidValue);
        }
        let mut vault = Self::empty(join.vault, device, key);
        let now_ms = env.now_ms();
        let input = Input {
            files: join.files,
            listed: join.listed,
            answers: &Answers::default(),
            pairing: join.pairing,
            opened: opened.as_ref(),
            is_backup: source == Source::Backup,
        };
        let mut round = vault.plan_round(env, now_ms, &input)?;
        match round.outcome() {
            RoundOutcome::Complete => {}
            RoundOutcome::Refused(error) => return Err(*error),
            // An empty vault has no entries to lose, and no file names a new device.
            _ => return Err(Error::InvalidValue),
        }
        // For a new device, every entry is new.
        let reports = round.reports();
        let reports = reports.filter(|report| !matches!(report, Report::EntryCameBack(_)));
        let reports = reports.collect();
        vault.finish_round(&mut round, None)?;
        let mut not_removed = vec![];
        if input.is_backup {
            // They count again from the first round with storage.
            not_removed.extend(vault.shared.removals().map(|(device, ..)| device));
            for device in &not_removed {
                vault.shared.clear_removal(*device);
            }
        }
        // That of another device, perhaps of a removed one whose file is gone.
        if vault.shared.devices.contains_key(&vault.device.0[..]) {
            return Err(Error::InvalidValue);
        }

        let credential = Prepared::new(join.credential)?;
        let slot = credential.slot(&vault.slots);
        // If it is the same one, it gave this key already.
        if slot != opened.as_ref() {
            match credential.vault_key(vault.id, slot) {
                Ok(key) if key.as_bytes() == vault.key.as_bytes() => {}
                Err(error @ (Error::OutOfMemory | Error::NeedsNewerVersion)) => return Err(error),
                _ => return Err(Error::WrongCredential),
            }
        }

        vault.note_opening(now_ms, clock);
        let mut ticks = vault.ticks(now_ms);
        let record = device_record(&mut ticks, Some(name_value(join.device_name)?))?;
        vault.shared.devices.insert(vault.device.0.to_vec(), record);
        vault.changed(&ticks);

        Ok(NewDevice {
            secret: vault.secret(),
            vault,
            reports,
            not_removed,
        })
    }

    /// All devices that have a record in the vault, also removed ones, by ascending id. An
    /// empty record is what is left of a removal that does not count.
    pub fn devices(&self) -> Vec<DeviceInfo> {
        let info = |(id, record): (&Vec<u8>, &Record)| {
            let id = DeviceId(id[..].try_into().ok()?);
            if record.is_empty() {
                return None;
            }
            let this = id == self.device;
            Some(DeviceInfo {
                id,
                name: name_in(record, DEVICE_NAME),
                added_ms: match record.get(&DEVICE_ADDED) {
                    Some(Field::Single(_, Value::Uint(date))) => Some(*date),
                    _ => None,
                },
                // The removal of this device is only saved beside its vault.
                removed: self.shared.is_removed(id) || this && self.is_removed(),
                this,
            })
        };
        self.shared.devices.iter().filter_map(info).collect()
    }

    /// Marks another device as removed ("Removing a device", section 6 of merging).
    /// This device gives `NotAllowedForType`.
    ///
    /// `stored` is the file of that device, which the client has just read from storage,
    /// or `None` if storage says that there is none. If the download failed, the client
    /// tries again later. `StorageChanged` if this vault does not have what is in the
    /// file: first the client runs a round with it. If that is not complete, it does not
    /// remove the device. A file that cannot be read does not stop the removal: then the
    /// client warns that the latest changes of that device may be missing.
    ///
    /// What the device uploads after that is not merged any more. The device is told that it
    /// was removed ([`Vault::is_removed`]), but perhaps it never comes back. So after this
    /// vault is uploaded, the client reads storage once more, and runs a round. If that gives
    /// [`Report::RemovedDeviceChanged`], it asks the user.
    /// It does not remove the device again for that: then removals in that file would count.
    pub fn remove_device(
        &mut self,
        env: &dyn Env,
        device: DeviceId,
        stored: Option<&[u8]>,
    ) -> Result<(), Error> {
        self.check_writable()?;
        if device == self.device {
            return Err(Error::NotAllowedForType);
        }
        // If it is removed already, the mark can only grow: that drops no other file.
        if let Some(bytes) = stored
            && !self.shared.is_removed(device)
            && self.read_stored(&StoredFile { device, bytes })?.is_ok()
            && !self.notes.knows(device, short(&fingerprint(bytes)))
        {
            return Err(Error::StorageChanged);
        }
        // A file that was just merged is in the notes, or a newer one that lists it.
        let newest = self.notes.newest_known(device);
        let (sequence, short_fingerprint) =
            newest.map_or((0, [0; 8]), |file| (file.sequence, file.short_fingerprint));
        let ticks = self.ticks(env.now_ms());
        let mut mark = RemovalMark {
            sequence,
            short_fingerprint,
            date_ms: ticks.now_ms,
        };
        if let Some(old) = self.shared.removal(device) {
            let date_ms = mark.date_ms.min(old.date_ms);
            mark = mark.max(old);
            mark.date_ms = date_ms;
        }
        self.shared.set_removal(device, mark);
        self.changed(&ticks);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{DeviceInfo, Join, NewDevice, Restored};
    use crate::Locks;
    use crate::body::body_length;
    use crate::cbor::Value;
    use crate::crypto::{HashSetting, MasterPassword, RecoveryCode, SecretKey};
    use crate::limits::{MAX_NAME_BYTES, MAX_UPLOAD_BYTES};
    use crate::shared::RemovalMark;
    use crate::test_tools::argon2id_runs;
    use crate::testing::{A, B, C, N, at, example_slots, with_lock};
    use crate::vault::testing::{
        DAY, Machine, NOW, Other, PASSWORD, T, World, code, entry, example, key, name, new_device,
        open_as, password, passwords, place, replaced, secret, short_of, single, slots, snapshot,
        text,
    };
    use crate::{
        Answers, Approval, ClockCheck, ClockReport, Credential, DeviceId, Edit, EntryType, Error,
        Field, HistoryField, Kit, KitKind, Known, NewVault, OtherCopy, Pairing, Record, Report,
        RoundOutcome, Shared, Slots, Storage, StoredFile, ToSave, UploadMark, UploadNeed, Vault,
        VaultId, encode_body, read_header,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const FINE: ClockReport = ClockReport {
        storage_ms: None,
        jumped_ms: 0,
    };

    fn own() -> DeviceId {
        place().1
    }

    fn stored(files: &[(DeviceId, Vec<u8>)]) -> Vec<StoredFile<'_>> {
        let files = files.iter();
        files
            .map(|(device, bytes)| StoredFile {
                device: *device,
                bytes,
            })
            .collect()
    }

    fn files_of(others: &[&Other]) -> Vec<(DeviceId, Vec<u8>)> {
        let others = others.iter();
        others.map(|other| (other.device, other.file())).collect()
    }

    fn join_with(
        env: &mut Machine,
        files: &[(DeviceId, Vec<u8>)],
        credential: Credential<'_>,
        pairing: Option<&Pairing>,
    ) -> Result<NewDevice, Error> {
        let files = stored(files);
        let join = Join {
            vault: place().0,
            device: None,
            files: &files,
            listed: None,
            credential,
            device_name: "Phone",
            pairing,
        };
        Vault::join(env, &join, FINE)
    }

    /// Joins with the vault key, so without the time that Argon2id takes.
    fn join(files: &[&Other], pairing: Option<&Pairing>) -> Result<NewDevice, Error> {
        let key = key();
        let env = &mut Machine::at(NOW);
        join_with(env, &files_of(files), Credential::Key(&key), pairing)
    }

    fn pairing(slots: [u8; 32], devices: Vec<(DeviceId, u64, [u8; 8])>) -> Pairing {
        Pairing {
            vault: place().0,
            secret: secret(),
            storage: Storage::Server {
                address: String::new().into(),
                device_code: String::new().into(),
            },
            slots,
            devices,
        }
    }

    fn by_password<'a>(password: &'a str, secret: &'a SecretKey) -> Credential<'a> {
        Credential::Password { password, secret }
    }

    fn mark(shared: &mut Shared, device: DeviceId, sequence: u64, date_ms: u64) {
        let mark = RemovalMark {
            sequence,
            short_fingerprint: [1; 8],
            date_ms,
        };
        shared.set_removal(device, mark);
    }

    // Joining.

    #[test]
    fn new_device_joins_with_a_pairing_code() {
        let (mut world, mut a) = World::new();
        let mut b = world.join();
        world.sync(&mut a);
        world.sync(&mut b);
        let storage = Storage::Server {
            address: String::new().into(),
            device_code: String::new().into(),
        };
        let file = &world.stored[&own()];
        let pairing = a
            .pairing(&world.env, Approval::for_tests(&a), file, storage)
            .unwrap();

        world.env.now += DAY;
        world.env.reads.set(0);
        world.env.given = vec![0xd1; 8];
        let files: Vec<_> = world.stored.clone().into_iter().collect();
        let credential = by_password(PASSWORD, &pairing.secret);
        let runs = argon2id_runs();
        let mut joined = join_with(&mut world.env, &files, credential, Some(&pairing)).unwrap();
        // The merged vault has the slot that the search opened.
        assert_eq!(argon2id_runs() - runs, 1);
        assert_eq!(world.env.reads.get(), 1);
        assert_eq!(joined.reports, []);
        assert_eq!(joined.secret.as_bytes(), secret().as_bytes());

        let vault = &joined.vault;
        let device = DeviceId([0xd1; 8]);
        assert_eq!((vault.id(), vault.device()), (place().0, device));
        assert_eq!(vault.list(), a.list());
        assert_eq!(vault.slots, a.slots);
        assert_eq!(vault.clock(), ClockCheck::Fine);
        assert!(vault.needs_saving() && !vault.is_read_only());
        let notes = &vault.notes;
        assert_eq!((notes.uploads.len(), notes.uploaded), (0, None));
        assert_eq!(notes.latest_date, NOW + DAY);
        for (device, file) in &files {
            let known = &notes.known[device];
            assert_eq!(known.len(), 1);
            assert_eq!(known[0].short_fingerprint, short_of(file));
        }
        // Its record, and those of the others as they were.
        let record = &vault.shared.devices[&device.0[..]];
        let first = (NOW + DAY) * 65_536;
        let fields: Vec<_> = record.keys().map(|field| single(record, *field)).collect();
        assert_eq!(
            fields,
            [
                (first, text("Phone")),
                (first + 1, Value::Uint(NOW + DAY)),
                (first + 2, Value::Uint(2)),
            ]
        );
        let mut others = vault.shared.clone();
        others.devices.remove(&device.0[..]);
        assert_eq!(others, a.shared);

        // Its first file opens with the password.
        let saved = joined.vault.seal(&mut world.env, None).unwrap();
        assert_eq!(read_header(&saved.file).unwrap().sequence, 1);
        let credential = by_password(PASSWORD, &joined.secret);
        let place = (place().0, device);
        let opened = Vault::unlock(&world.env, &saved, place, credential, FINE).unwrap();
        assert_eq!(opened.shared, joined.vault.shared);
        assert_eq!(opened.needs_upload(&world.env), Ok(UploadNeed::Now));
    }

    /// The password was changed on one device and the kit on another. The merged vault
    /// has both, and only those open it.
    /// Our server has to know the id before the device can read anything.
    #[test]
    fn device_joins_with_the_id_that_it_was_given() {
        let other = Other::new(B, 5);
        let files = files_of(&[&other]);
        let key = key();
        let join = |device, listed: &[DeviceId], shared: Option<&Shared>| {
            let mut other = other.clone();
            other.shared = shared.unwrap_or(&other.shared).clone();
            let files = files_of(&[&other]);
            let join = Join {
                vault: place().0,
                device: Some(device),
                files: &stored(&files),
                listed: Some(listed),
                credential: Credential::Key(&key),
                device_name: "Phone",
                pairing: None,
            };
            // No random bytes.
            let env = &mut Machine {
                fills: 0,
                ..Machine::at(NOW)
            };
            Vault::join(env, &join, FINE).map(|new| new.vault.device)
        };
        assert_eq!(join(N, &[B], None), Ok(N));
        // The same for one that is chosen here: N is listed, but its file could not be read.
        let env = &mut Machine {
            given: N.0.to_vec(),
            ..Machine::at(NOW)
        };
        let listed = Join {
            vault: place().0,
            device: None,
            files: &stored(&files),
            listed: Some(&[B, N]),
            credential: Credential::Key(&key),
            device_name: "Phone",
            pairing: None,
        };
        let joined = Vault::join(env, &listed, FINE);
        assert_eq!(joined.err(), Some(Error::InvalidValue));
        assert_eq!(join(B, &[], None), Err(Error::InvalidValue), "has a file");
        assert_eq!(
            join(N, &[B, N], None),
            Err(Error::InvalidValue),
            "is listed"
        );
        let mut known = other.shared.clone();
        known.devices.insert(N.0.to_vec(), Record::new());
        let mut removed = other.shared.clone();
        mark(&mut removed, N, 3, NOW);
        for shared in [known, removed] {
            let joined = join(N, &[B], Some(&shared));
            assert_eq!(joined, Err(Error::InvalidValue), "is in the vault");
        }
    }

    #[test]
    fn credential_must_open_the_merged_vault() {
        let (mut world, mut a) = World::new();
        let mut b = world.join();
        let env = &mut world.env;
        env.now += 1;
        a.change_password(
            env,
            Approval::for_tests(&a),
            "new password",
            HashSetting::LowMemory,
        )
        .unwrap();
        let kit = b
            .new_kit(env, Approval::for_tests(&b), KitKind::Normal)
            .unwrap();
        let Kit::Normal(new_code) = kit.kit else {
            panic!("another kind");
        };
        world.upload(&mut a);
        world.upload(&mut b);
        let files: Vec<_> = world.stored.clone().into_iter().collect();

        let (secret, old_code) = (secret(), code());
        let refused = Some(Error::WrongCredential);
        for (credential, error) in [
            (by_password("new password", &secret), None),
            (Credential::Recovery(&new_code), None),
            // These open the file of the other device, but no longer the vault.
            (by_password(PASSWORD, &secret), refused),
            (Credential::Recovery(&old_code), refused),
            (Credential::Key(&key()), None),
        ] {
            let joined = join_with(&mut world.env, &files, credential, None);
            assert_eq!(joined.as_ref().err(), error.as_ref());
            let Ok(joined) = joined else { continue };
            assert_eq!(joined.vault.slots.password(), a.slots.password());
            assert_eq!(joined.vault.slots.recovery(), b.slots.recovery());
            assert_eq!(joined.vault.kit().unwrap().id, kit.id);
            assert_eq!(joined.secret.as_bytes(), secret.as_bytes());
        }
    }

    #[test]
    fn forged_files_do_not_stop_joining() {
        let good = Other::new(B, 1);
        let mut forged = Other::new(A, 9);
        forged.slots = example_slots();
        let mut files = files_of(&[&forged, &good]);
        let last = files[0].1.len() - 1;
        files[0].1[last] ^= 1;
        let code = code();
        let env = &mut Machine::at(NOW);
        let joined = join_with(env, &files, Credential::Recovery(&code), None).unwrap();
        assert_eq!(joined.reports, [Report::Unreadable(A)]);
        assert_eq!(joined.vault.notes.known.keys().collect::<Vec<_>>(), [&B]);

        // Without a genuine file there is no vault.
        let joined = join_with(env, &files[..1], Credential::Recovery(&code), None);
        assert_eq!(joined.err(), Some(Error::Damaged));
        let joined = join_with(env, &[], Credential::Recovery(&code), None);
        assert_eq!(joined.err(), Some(Error::NotFound));
        let twice = [files[1].clone(), files[1].clone()];
        let joined = join_with(env, &twice, Credential::Recovery(&code), None);
        assert_eq!(joined.err(), Some(Error::InvalidValue));
        let other = RecoveryCode::from_bytes(&[7; 16]).unwrap();
        let joined = join_with(env, &files, Credential::Recovery(&other), None);
        assert_eq!(joined.err(), Some(Error::WrongCredential));
    }

    #[test]
    fn file_for_a_later_version_is_left_out() {
        let good = Other::new(B, 1);
        let mut files = files_of(&[&good]);
        files.push((C, Other::new(C, 1).file_for(2, place().0, &key())));
        let key = key();
        let env = &mut Machine::at(NOW);
        let joined = join_with(env, &files, Credential::Key(&key), None).unwrap();
        assert_eq!(joined.reports, [Report::NeedsNewerVersion(C)]);
        assert!(!joined.vault.is_read_only());
    }

    /// Only the code knows that storage gives an old file of B, and none of C.
    #[test]
    fn pairing_code_reveals_old_and_missing_files() {
        let slots = example_slots().fingerprint();
        let (b, newer) = (Other::new(B, 5), Other::new(B, 7).known());
        let a = Other::new(A, 1);
        let known = |other: &Known| (other.sequence, other.short_fingerprint);
        let (sequence, short) = known(&newer);
        let code = pairing(slots, vec![(B, sequence, short), (C, 1, [1; 8])]);
        for order in [[&a, &b], [&b, &a]] {
            let joined = join(&order, Some(&code)).unwrap();
            assert_eq!(joined.reports, [Report::OlderThanKnown(B)]);
        }
        let code = pairing(slots, vec![(B, 5, [1; 8])]);
        let joined = join(&[&a, &b], Some(&code)).unwrap();
        assert_eq!(joined.reports, [Report::DifferentThanKnown(B)]);

        let files = files_of(&[&a]);
        let key = key();
        let join = Join {
            vault: place().0,
            device: None,
            files: &stored(&files),
            listed: Some(&[A]),
            credential: Credential::Key(&key),
            device_name: "Phone",
            pairing: Some(&code),
        };
        let joined = Vault::join(&mut Machine::at(NOW), &join, FINE).unwrap();
        assert_eq!(joined.reports, [Report::Missing(B)]);
    }

    /// The file that the code describes is tried first, although a forged one has a
    /// newer slot.
    #[test]
    fn pairing_code_saves_a_slow_search() {
        let good = Other::new(B, 1);
        let mut forged = Other::new(A, 1);
        let password = MasterPassword::new("forged").unwrap();
        let env = &mut Machine::at(NOW);
        let (stamp, secret, setting) = (at(A, T + 100), secret(), HashSetting::LowMemory);
        forged
            .slots
            .set_password(
                env,
                place().0,
                stamp,
                &password,
                &secret,
                with_lock(&key()),
                setting,
            )
            .unwrap();
        let mut files = files_of(&[&forged, &good]);
        files[0].1[1000] ^= 1;
        let pairing = pairing(good.slots.fingerprint(), vec![]);
        for (pairing, expected) in [(Some(&pairing), 1), (None, 2)] {
            let runs = argon2id_runs();
            let credential = by_password(PASSWORD, &secret);
            assert!(join_with(env, &files, credential, pairing).is_ok());
            assert_eq!(argon2id_runs() - runs, expected);
        }
    }

    /// The search takes all that it may, and the merged slot needs no run of its own.
    #[test]
    fn joining_runs_argon2id_at_most_16_times() {
        let mut good = Other::new(B, 1);
        let password = MasterPassword::new(PASSWORD).unwrap();
        let (secret, setting) = (secret(), HashSetting::LowMemory);
        let env = &mut Machine::at(NOW);
        let stamp = at(B, T + 10);
        good.slots
            .set_password(
                env,
                place().0,
                stamp,
                &password,
                &secret,
                with_lock(&key()),
                setting,
            )
            .unwrap();
        let bytes = good.slots.to_bytes();
        // Newer slots that do not open, because the stamp is authenticated.
        let forged = |number: u8| {
            let mut bytes = bytes.clone();
            bytes[17..25].clone_from_slice(&(T + 100 + u64::from(number)).to_be_bytes());
            let mut other = Other::new(DeviceId([number; 8]), 1);
            other.slots = Slots::from_bytes(&bytes).unwrap();
            let mut file = other.file();
            // Whoever forges it does not have the vault key.
            file[1000] ^= 1;
            (other.device, file)
        };
        let mut files: Vec<_> = (1..=15).map(forged).collect();
        files.push((B, good.file()));
        let runs = argon2id_runs();
        let credential = by_password(PASSWORD, &secret);
        assert!(join_with(env, &files, credential, None).is_ok());
        assert_eq!(argon2id_runs() - runs, 16);
    }

    /// The search opens B's slot first, because the code names it. The merged vault has
    /// that of A, and only the slot itself tells whether the password opens it.
    #[test]
    fn another_merged_slot_is_checked() {
        let b = Other::new(B, 1);
        let pairing = pairing(b.slots.fingerprint(), vec![]);
        let secret = secret();
        for (password, error) in [
            (PASSWORD, None),
            ("new password", Some(Error::WrongCredential)),
        ] {
            let mut a = Other::new(A, 1);
            let password = MasterPassword::new(password).unwrap();
            let env = &mut Machine::at(NOW);
            let (stamp, setting) = (at(A, T + 100), HashSetting::LowMemory);
            a.slots
                .set_password(
                    env,
                    place().0,
                    stamp,
                    &password,
                    &secret,
                    with_lock(&key()),
                    setting,
                )
                .unwrap();
            let runs = argon2id_runs();
            let credential = by_password(PASSWORD, &secret);
            let joined = join_with(env, &files_of(&[&a, &b]), credential, Some(&pairing));
            assert_eq!(joined.err(), error);
            assert_eq!(argon2id_runs() - runs, 2);
        }
    }

    /// The merged slot is the opened one only if all of it is equal. Two copies can
    /// change the password at the same tick, and whoever has the vault key can write
    /// anything.
    #[test]
    fn merged_slot_that_is_only_partly_the_same_is_checked() {
        let (stamp, setting) = (at(A, T + 100), HashSetting::LowMemory);
        let secret = secret();
        let with = |password: &str| {
            let mut slots = example_slots();
            let password = MasterPassword::new(password).unwrap();
            let env = &mut Machine::at(NOW);
            slots
                .set_password(
                    env,
                    place().0,
                    stamp,
                    &password,
                    &secret,
                    with_lock(&key()),
                    setting,
                )
                .unwrap();
            slots
        };
        let ours = with(PASSWORD);
        // The same stamp and greater contents. They differ first in the salt.
        let mut others = (0..).map(|number: u32| with(&format!("other {number}")));
        let contents = |slots: &Slots| slots.password().unwrap().contents.clone();
        let same_stamp = others.find(|other| contents(other) > contents(&ours));
        // The same contents and a greater stamp, which is authenticated.
        let mut bytes = ours.to_bytes();
        bytes[17..25].clone_from_slice(&(T + 101).to_be_bytes());
        let same_contents = Slots::from_bytes(&bytes).unwrap();
        assert_eq!(contents(&same_contents), contents(&ours));

        // The search opens B's slot first, because the code names it.
        let mut b = Other::new(B, 1);
        b.slots = ours;
        let pairing = pairing(b.slots.fingerprint(), vec![]);
        for slots in [same_stamp.unwrap(), same_contents] {
            let mut a = Other::new(A, 1);
            a.slots = slots;
            let runs = argon2id_runs();
            let credential = by_password(PASSWORD, &secret);
            let env = &mut Machine::at(NOW);
            let joined = join_with(env, &files_of(&[&a, &b]), credential, Some(&pairing));
            assert_eq!(joined.err(), Some(Error::WrongCredential));
            assert_eq!(argon2id_runs() - runs, 2);
        }
    }

    /// Storage gives the files from before the password was changed. The code shows
    /// that, so nobody is told that the new password is wrong.
    #[test]
    fn storage_that_went_back_is_not_a_wrong_password() {
        let (mut world, mut a) = World::new();
        let old = world.stored[&own()].clone();
        let env = &mut world.env;
        env.now += 1;
        a.change_password(
            env,
            Approval::for_tests(&a),
            "new password",
            HashSetting::LowMemory,
        )
        .unwrap();
        let new = world.upload(&mut a).file;
        let storage = Storage::Server {
            address: String::new().into(),
            device_code: String::new().into(),
        };
        let pairing = a
            .pairing(&world.env, Approval::for_tests(&a), &new, storage)
            .unwrap();
        let files = [(own(), old)];
        let secret = secret();
        for (password, code, result) in [
            ("new password", Some(&pairing), Err(Error::StorageChanged)),
            ("new password", None, Err(Error::WrongCredential)),
            (
                PASSWORD,
                Some(&pairing),
                Ok(vec![
                    Report::OlderThanKnown(own()),
                    Report::SlotsNotExpected,
                ]),
            ),
        ] {
            let credential = by_password(password, &secret);
            let joined = join_with(&mut world.env, &files, credential, code);
            assert_eq!(joined.map(|joined| joined.reports), result);
        }
    }

    /// Whoever holds the vault key can write any genuine file. The new device must get the
    /// secret key that opens the password slot, also if nobody typed it.
    #[test]
    fn new_device_gets_the_secret_key_of_the_vault_key() {
        let mut b = Other::new(B, 1);
        let forged = Field::Single(at(B, T + 50), Value::Bytes(vec![7; 16]));
        b.shared.settings.insert(2, forged.clone());
        let (file, files) = (b.file(), files_of(&[&b]));
        let (code, key) = (code(), key());
        let mut env = Machine::at(NOW);
        let restored =
            Vault::restore_backup(&mut env, &file, Credential::Recovery(&code), "Phone", FINE);
        for (how, new) in [
            ("restored", new_device(restored)),
            (
                "joined with a kit",
                join_with(&mut env, &files, Credential::Recovery(&code), None).unwrap(),
            ),
            (
                "joined with the vault key",
                join_with(&mut env, &files, Credential::Key(&key), None).unwrap(),
            ),
        ] {
            let NewDevice {
                mut vault, secret, ..
            } = new;
            assert_eq!(vault.shared.settings[&2], forged, "{how}");
            let saved = vault.seal(&mut env, None).unwrap();
            let place = (vault.id(), vault.device());
            let credential = by_password(PASSWORD, &secret);
            let opened = Vault::unlock(&env, &saved, place, credential, FINE);
            assert_eq!(opened.err(), None, "{how}");
        }
    }

    /// Only somebody with the vault key can make a password slot with another secret key.
    #[test]
    fn new_device_does_not_keep_the_secret_key_that_was_typed() {
        let mut b = Other::new(B, 1);
        let env = &mut Machine::at(NOW);
        let typed = SecretKey::from_bytes(&[7; 16]).unwrap();
        let password = MasterPassword::new(PASSWORD).unwrap();
        let (stamp, setting) = (at(B, T + 50), HashSetting::LowMemory);
        b.slots
            .set_password(
                env,
                place().0,
                stamp,
                &password,
                &typed,
                with_lock(&key()),
                setting,
            )
            .unwrap();
        let credential = by_password(PASSWORD, &typed);
        let joined = join_with(env, &files_of(&[&b]), credential, None).unwrap();
        assert_eq!(joined.secret.as_bytes(), secret().as_bytes());
    }

    #[test]
    fn slots_of_the_pairing_code_are_expected() {
        let mut a = Other::new(A, 5);
        a.slots
            .set_recovery(
                &mut Machine::at(0),
                place().0,
                at(A, T + 100),
                None,
                with_lock(&key()),
            )
            .unwrap();
        let mut b = Other::new(B, 1);
        let reports = |files: &[&Other], slots| {
            let pairing = pairing(slots, vec![]);
            join(files, Some(&pairing)).unwrap().reports
        };
        let not_expected = [Report::SlotsNotExpected];
        assert_eq!(reports(&[&a, &b], a.slots.fingerprint()), []);
        assert_eq!(reports(&[&a, &b], b.slots.fingerprint()), []);
        assert_eq!(reports(&[&a], b.slots.fingerprint()), not_expected);
        assert_eq!(join(&[&a], None).unwrap().reports, []);
        // Only the merged files count.
        mark(&mut b.shared, A, 4, 100);
        let changed = [Report::SlotsNotExpected, Report::RemovedDeviceChanged(A)];
        assert_eq!(reports(&[&a, &b], a.slots.fingerprint()), changed);
    }

    /// The credential opens the merged vault, but the other one was replaced since.
    #[test]
    fn replaced_password_and_kit_are_reported_when_joining() {
        let (stamp, date_ms) = (at(B, T + 5 * 65_536), NOW + 5);
        let (key, code) = (key(), code());
        let (a, mut b, c) = (Other::new(A, 1), Other::new(B, 1), Other::new(C, 1));
        let changed = [Report::PasswordChanged { device: B, date_ms }];
        b.slots = replaced(1, stamp);
        let slots = [&a, &b].map(|file| file.slots.fingerprint());
        for (what, files, credential, slots, reports) in [
            ("a kit", vec![&a, &b], Credential::Recovery(&code), None, 1),
            (
                "a kit, the new one first",
                vec![&b, &c],
                Credential::Recovery(&code),
                None,
                1,
            ),
            ("one file", vec![&b], Credential::Recovery(&code), None, 0),
            (
                "the code names the old one",
                vec![&a, &b],
                Credential::Recovery(&code),
                Some(slots[0]),
                1,
            ),
            (
                "the code names the new one",
                vec![&a, &b],
                Credential::Recovery(&code),
                Some(slots[1]),
                1,
            ),
            // Nobody tried a password or a kit.
            ("the key", vec![&a, &b], Credential::Key(&key), None, 0),
        ] {
            let pairing = slots.map(|slots| pairing(slots, vec![]));
            let env = &mut Machine::at(NOW + 10);
            let joined = join_with(env, &files_of(&files), credential, pairing.as_ref());
            assert_eq!(joined.unwrap().reports, changed[..reports], "{what}");
        }

        // A forged file with the slot of the kit does not hide it.
        let mut forged = Other {
            device: DeviceId([1; 8]),
            ..b.clone()
        }
        .file();
        *forged.last_mut().unwrap() ^= 1;
        let mut files = files_of(&[&a, &b]);
        files.push((DeviceId([1; 8]), forged));
        let env = &mut Machine::at(NOW + 10);
        let joined = join_with(env, &files, Credential::Recovery(&code), None).unwrap();
        let unreadable = Report::Unreadable(DeviceId([1; 8]));
        assert_eq!(joined.reports, [unreadable, changed[0]]);

        // With the password, the kit.
        b.slots = replaced(2, stamp);
        let secret = secret();
        let credential = by_password(PASSWORD, &secret);
        let joined = join_with(env, &files_of(&[&a, &b]), credential, None).unwrap();
        assert_eq!(joined.reports, [Report::KitChanged { device: B, date_ms }]);
    }

    /// The late file of a removed device is not merged, but the user can know its password.
    #[test]
    fn password_in_a_dropped_file_counts_when_joining() {
        let (mut b, c) = (Other::new(B, 1), Other::new(C, 8));
        b.slots = replaced(1, at(B, T + 5 * 65_536));
        mark(&mut b.shared, C, 7, 100);
        let code = code();
        let env = &mut Machine::at(NOW + 10);
        let files = files_of(&[&b, &c]);
        let joined = join_with(env, &files, Credential::Recovery(&code), None).unwrap();
        let changed = Report::PasswordChanged {
            device: B,
            date_ms: NOW + 5,
        };
        assert_eq!(joined.reports, [Report::RemovedDeviceChanged(C), changed]);
    }

    /// Everything is new here, also what was erased and came back.
    #[test]
    fn entries_that_came_back_are_not_reported_when_joining() {
        let (mut a, mut b) = (Other::new(A, 1), Other::new(B, 1));
        a.shared.trash(entry(), 1000).unwrap();
        a.shared.erase(entry()).unwrap();
        let edited = b.shared.entries.get_mut(&entry()).unwrap();
        edited.included.add(&at(B, 1));
        let joined = join(&[&a, &b], None).unwrap();
        let entries = joined.vault.shared.entries.into_keys();
        assert_eq!(entries.collect::<Vec<_>>(), [entry()]);
        assert_eq!(joined.reports, []);
    }

    #[test]
    fn joining_is_refused_before_the_slow_part() {
        let files = files_of(&[&Other::new(B, 1)]);
        let files = stored(&files);
        let secret = secret();
        let other_vault = Pairing {
            vault: VaultId([7; 16]),
            ..pairing([0; 32], vec![])
        };
        let long = "x".repeat(MAX_NAME_BYTES + 1);
        let good = Join {
            vault: place().0,
            device: None,
            files: &files,
            listed: None,
            credential: by_password(PASSWORD, &secret),
            device_name: "Phone",
            pairing: None,
        };
        for (join, error) in [
            (
                Join {
                    pairing: Some(&other_vault),
                    ..good
                },
                Error::WrongPlace,
            ),
            (
                Join {
                    device_name: &long,
                    ..good
                },
                Error::TooLarge,
            ),
        ] {
            let runs = argon2id_runs();
            let joined = Vault::join(&mut Machine::at(NOW), &join, FINE);
            assert_eq!(joined.err(), Some(error));
            assert_eq!(argon2id_runs(), runs);
        }
    }

    #[test]
    fn files_that_are_too_large_together_make_no_vault() {
        let mut files = [Other::new(B, 1), Other::new(C, 1)];
        files[0].slots = slots(8, 1, 200 << 10);
        files[1].slots = slots(9, 1, 200 << 10);
        let joined = join(&[&files[0], &files[1]], None);
        assert_eq!(joined.err(), Some(Error::TooLarge));
    }

    /// The clock is checked with the dates of the files, before the first tick.
    #[test]
    fn slow_clock_is_noticed_when_joining() {
        for (ahead, clock) in [(DAY, ClockCheck::Fine), (DAY + 1, ClockCheck::Wrong)] {
            let mut b = Other::new(B, 1);
            b.notes.latest_date = NOW + ahead;
            b.notes.last_tick = T + 500;
            let vault = join(&[&b], None).unwrap().vault;
            assert_eq!(vault.clock(), clock);
            let record = &vault.shared.devices[&vault.device.0[..]];
            assert_eq!(single(record, 2), (T + 502, Value::Uint(NOW)));
            let date = if clock == ClockCheck::Fine { NOW } else { 0 };
            assert_eq!(vault.notes.latest_date, date);
        }
    }

    /// Step 3 of a round counts here too, and always leaves a file.
    #[test]
    fn removals_count_when_joining() {
        let mut a = Other::new(A, 5);
        mark(&mut a.shared, B, 7, 100);
        let mut b = Other::new(B, 8);
        mark(&mut b.shared, A, 4, 150);
        let vault = join(&[&a, &b], None).unwrap().vault;
        assert_eq!(vault.notes.known.keys().collect::<Vec<_>>(), [&A]);
        assert!(vault.shared.is_removed(B) && !vault.shared.is_removed(A));
    }

    // Restoring.

    fn restore(env: &mut Machine, file: &[u8], credential: Credential<'_>) -> NewDevice {
        new_device(Vault::restore_backup(env, file, credential, "Phone", FINE))
    }

    #[test]
    fn backup_becomes_a_new_device() {
        let mut backup = Other::new(B, 9);
        let mut only_removed = Shared::default();
        mark(&mut only_removed, A, 1, 100);
        backup.shared.devices.extend(only_removed.devices);
        mark(&mut backup.shared, own(), 3, 100);
        mark(&mut backup.shared, B, 3, 100);
        backup.notes.known = [(C, vec![Other::new(C, 1).known()])].into();
        backup.notes.uploads = vec![crate::Upload {
            sequence: 1,
            short_fingerprint: [1; 8],
            tick: 1,
        }];
        let file = backup.file();
        let (secret, code) = (secret(), code());
        for credential in [
            by_password(PASSWORD, &secret),
            Credential::Recovery(&code),
            Credential::Key(&key()),
        ] {
            let runs = argon2id_runs();
            let restored = restore(&mut Machine::at(NOW), &file, credential);
            let expected = u64::from(matches!(credential, Credential::Password { .. }));
            assert_eq!(argon2id_runs() - runs, expected);
            let vault = &restored.vault;
            assert_eq!(restored.reports, []);
            assert_eq!(restored.secret.as_bytes(), secret.as_bytes());
            assert_eq!(vault.id(), place().0);
            assert!(![A, B, C, own()].contains(&vault.device()));
            assert_eq!(vault.list(), example().list());
            assert_eq!(vault.slots, backup.slots);
            // Removals count again from the first round with storage. The records
            // stay.
            assert_eq!(vault.shared.removals().count(), 0);
            let devices = &vault.shared.devices;
            assert_eq!(devices[&A.0[..]].len(), 0);
            assert_eq!(devices[&own().0[..]].len(), 3);
            assert_eq!(devices.len(), 4);
            // The file itself is remembered as a backup.
            let mut itself = backup.known();
            itself.sequence = 0;
            itself.short_fingerprint = short_of(&file);
            let mut known = backup.notes.known.clone();
            known.insert(B, vec![itself]);
            assert_eq!(vault.notes.known, known);
            assert!(vault.notes.uploads.is_empty());
        }
    }

    /// The backup fits, but the record of the new device is one byte too many. The client
    /// learns that before anything is saved.
    #[test]
    fn restored_vault_without_room_for_its_device_is_not_sealed() {
        let env = &mut Machine::at(NOW);
        let mut restored = |bytes: usize| {
            let mut backup = Other::new(B, 9);
            let filler = Field::Single(at(B, 1), Value::Bytes(vec![7; bytes]));
            backup.shared.settings.insert(99, filler);
            restore(env, &backup.file(), Credential::Key(&key())).vault
        };
        let vault = restored(100_000);
        let body = encode_body(&vault.shared, &vault.notes, vault.device);
        // A length of 100,000 takes as many bytes as one of 16 million.
        // The note about the last upload always has room for its 45 bytes.
        let fits = 511 * 32_768 - 4 - 45 - (body.unwrap().len() - 100_000);
        assert!(restored(fits).seal(&mut Machine::at(NOW), None).is_ok());
        let sealed = restored(fits + 1).seal(&mut Machine::at(NOW), None);
        assert_eq!(sealed.err(), Some(Error::TooLarge));
    }

    /// A vault can be so full that its backup has no room for one more device. The user has to
    /// get at every value of it all the same.
    #[test]
    fn full_backup_can_be_read_without_a_new_device() {
        let env = &mut Machine::at(NOW);
        let notes = |bytes: usize| Edit::Notes("x".repeat(bytes).into());
        let new = NewVault {
            password: PASSWORD,
            setting: HashSetting::LowMemory,
            vault_name: "Home",
            device_name: "Laptop",
            kit: Some(KitKind::Normal),
        };
        let (mut vault, kit) = Vault::create(env, &new, FINE).unwrap();
        let Some(Kit::Normal(code)) = kit.map(|kit| kit.kit) else {
            panic!("no kit");
        };
        for _ in 0..255 {
            let edits = vec![name("Example"), notes(64 * 1024)];
            vault.add_entry(env, EntryType::Password, edits).unwrap();
        }
        let last = |bytes| vec![name("Example"), password("a 16-byte secret"), notes(bytes)];
        let small = vault.add_entry(env, EntryType::Password, last(1000));
        let length = body_length(&vault.shared, &vault.notes).unwrap() - 1000;
        vault.shared.entries.remove(&small.unwrap());

        // The new device has a record, and remembers the backup. Only the first file shows
        // whether there is room for both.
        for (room, restores, seals) in [(0, false, false), (60, true, false), (150, true, true)] {
            let most = 511 * 32_768 - 4 - 45;
            let edits = last(most - length - room);
            let id = vault.add_entry(env, EntryType::Password, edits).unwrap();
            let file = vault.seal(env, None).unwrap().file;
            vault.shared.entries.remove(&id);

            let credential = Credential::Recovery(&code);
            let restored = Vault::restore_backup(env, &file, credential, "Phone", FINE);
            assert_eq!(restored.is_ok(), restores, "{room}");
            if let Ok(Restored::New(mut new)) = restored {
                assert_eq!(new.vault.seal(env, None).is_ok(), seals, "{room}");
            }

            let copy = OtherCopy::open(&file, credential).unwrap();
            assert_eq!(copy.name().as_str(), "Home");
            assert_eq!(copy.list().len(), 256);
            let versions = copy.reveal(id, HistoryField::Password).unwrap();
            assert_eq!(versions[0].value.as_str(), "a 16-byte secret");
            let mut target = example();
            let copied = copy.copy_to(
                env,
                &mut target,
                Some(&[id]),
                false,
                false,
                Locks::default(),
            );
            let (_, new) = copied.unwrap().entries[0];
            assert_eq!(passwords(&target, new), ["a 16-byte secret"]);
        }
    }

    /// The limit of 4 MiB is only for files from storage.
    #[test]
    fn backup_can_be_larger_than_an_upload() {
        let mut backup = Other::new(B, 9);
        let filler = Value::Bytes(vec![7; MAX_UPLOAD_BYTES]);
        let filler = Field::Single(at(B, 1), filler);
        backup.shared.settings.insert(99, filler);
        let vault = restore(
            &mut Machine::at(NOW),
            &backup.file(),
            Credential::Key(&key()),
        )
        .vault;
        assert!(vault.shared.settings == backup.shared.settings);
    }

    #[test]
    fn backup_for_a_later_version_is_only_shown() {
        let backup = Other::new(B, 9);
        let file = backup.file_for(2, place().0, &key());
        let env = &mut Machine::at(NOW);
        env.fills = 0;
        let code = code();
        let credential = Credential::Recovery(&code);
        let restored = Vault::restore_backup(env, &file, credential, "Phone", FINE);
        let Ok(Restored::ReadOnly(mut vault)) = restored else {
            panic!("not read-only");
        };
        assert!(vault.is_read_only());
        assert_eq!(vault.device(), B);
        assert_eq!(vault.list(), example().list());
        assert_eq!(vault.seal(env, None).err(), Some(Error::ReadOnly));
        let removed = vault.remove_device(env, C, None);
        assert_eq!(removed, Err(Error::ReadOnly));
    }

    #[test]
    fn backup_gives_the_errors_of_its_file() {
        let good = Other::new(B, 9).file();
        let mut damaged = good.clone();
        damaged[600] ^= 1;
        let mut other_format = good.clone();
        other_format[4] = 1;
        let env = &mut Machine::at(NOW);
        let (code, wrong) = (code(), RecoveryCode::from_bytes(&[7; 16]).unwrap());
        for (file, code, error) in [
            (&good, &wrong, Error::WrongCredential),
            (&damaged, &code, Error::Damaged),
            (&other_format, &code, Error::UnknownFormat),
        ] {
            let credential = Credential::Recovery(code);
            let restored = Vault::restore_backup(env, file, credential, "Phone", FINE);
            assert_eq!(restored.err(), Some(error));
        }
        let long = "x".repeat(MAX_NAME_BYTES + 1);
        let credential = Credential::Recovery(&code);
        let restored = Vault::restore_backup(env, &good, credential, &long, FINE);
        assert_eq!(restored.err(), Some(Error::TooLarge));
    }

    // Names and devices.

    #[test]
    fn vault_and_devices_have_names() {
        let mut vault = example();
        let env = &Machine::at(NOW + 5);
        assert_eq!(*vault.name(), "Home");
        vault.rename_vault(env, "Work").unwrap();
        assert_eq!(*vault.name(), "Work");
        vault.shared.settings.remove(&1);
        assert_eq!(*vault.name(), "");

        // B has a record, and was removed. C has only the mark.
        let mut b = Other::new(B, 1);
        let fields = [(1, text("Phone")), (2, Value::Uint(7)), (3, Value::Uint(1))];
        let fields = fields.map(|(field, value)| (field, Field::Single(at(B, 1), value)));
        b.shared.devices.insert(B.0.to_vec(), fields.into());
        vault.shared = vault.shared.merge(&b.shared);
        for (removed, device) in [(false, B), (true, C)] {
            if removed {
                vault.remove_device(env, B, None).unwrap();
                vault.remove_device(env, device, None).unwrap();
            }
            let info = |id, name: &str, added_ms, removed| DeviceInfo {
                id,
                name: name.to_owned().into(),
                added_ms,
                removed,
                this: id == own(),
            };
            let mut expected = vec![
                info(own(), "Laptop", Some(NOW), false),
                info(B, "Phone", Some(7), removed),
            ];
            if removed {
                expected.push(info(C, "", None, true));
            }
            assert_eq!(vault.devices(), expected);
        }

        let shown = format!("{:?}", vault.devices());
        assert!(shown.contains("added_ms: Some(7), removed: true, this: false"));
        assert!(!shown.contains("Phone") && !shown.contains("Laptop"));
    }

    /// The mark that removed this device is not in its own vault: it is only saved
    /// beside it.
    #[test]
    fn removed_device_shows_that_it_was_removed() {
        let mut b = Other::new(B, 1);
        mark(&mut b.shared, own(), 1, 100);
        let mut vault = example();
        let record = [].into();
        vault.shared.devices.insert(B.0.to_vec(), record);
        let file = b.file();
        let files = [StoredFile {
            device: B,
            bytes: &file,
        }];
        let env = &mut Machine::at(NOW);
        let round = vault.prepare_round(env, &files, None, Answers::default());
        vault.finish(round.unwrap()).unwrap();
        let devices = vault.devices().into_iter();
        let devices: Vec<_> = devices.map(|info| (info.id, info.removed)).collect();
        // The empty record of B is no device.
        assert_eq!(devices, [(own(), true)]);
    }

    // A device that was removed.

    type Change = fn(&mut Vault);

    /// The marks that remove this device: one saved beside its file, or one in its vault.
    fn removals() -> [(&'static str, Change); 2] {
        [
            ("beside the file", |vault| vault.removed = true),
            ("in the vault", |vault| {
                mark(&mut vault.shared, own(), 1, 100)
            }),
        ]
    }

    #[test]
    fn a_removed_device_refuses_every_edit() {
        let env = &mut Machine::at(NOW);
        let (field, stamp) = (HistoryField::Otp, at(own(), T + 8));
        for (what, remove) in removals() {
            let mut vault = example();
            let saved = vault.save(env).unwrap();
            remove(&mut vault);
            let before = snapshot(&vault);
            let refused = Some(Error::ReadOnly);
            let added = vault.add_entry(env, EntryType::Code, vec![]);
            assert_eq!(added.err(), refused, "{what}");
            assert_eq!(vault.edit(env, entry(), vec![name("x")]).err(), refused);
            let chosen = vault.choose_version(env, entry(), field, stamp);
            assert_eq!(chosen.err(), refused);
            let cleared = vault.clear_history(env, entry(), field);
            assert_eq!(cleared.err(), refused);
            assert_eq!(vault.trash(env, entry()).err(), refused);
            assert_eq!(vault.restore(env, entry()).err(), refused);
            assert_eq!(vault.erase(env, entry()).err(), refused);
            assert_eq!(vault.rename_vault(env, "x").err(), refused);
            assert_eq!(vault.rename_device(env, "x").err(), refused);
            let changed = vault.change_password(
                env,
                Approval::for_tests(&vault),
                "another one",
                HashSetting::LowMemory,
            );
            assert_eq!(changed.err(), refused);
            for kind in [KitKind::Normal, KitKind::Strict] {
                assert_eq!(
                    vault.new_kit(env, Approval::for_tests(&vault), kind).err(),
                    refused
                );
            }
            assert_eq!(vault.remove_device(env, B, None).err(), refused);
            assert_eq!(snapshot(&vault), before, "{what}");
            assert!(!vault.needs_saving() && !vault.is_read_only());

            // Reading, saving again and locking work as before.
            assert_eq!(vault.list(), example().list());
            assert!(vault.reveal(entry(), field).is_ok());
            assert!(vault.code(env, entry()).is_ok());
            let sealed = vault.seal(env, Some(&saved)).unwrap();
            assert_eq!(vault.confirm_saved(&sealed), Ok(()));
            vault.lock();
        }
    }

    /// The edit was made before the round that brought the removal, and is not saved yet.
    #[test]
    fn a_removed_device_still_saves_what_it_had() {
        let (mut world, mut a) = World::new();
        let mut b = world.join();
        let saved = b.save(&mut world.env).unwrap();
        world.sync(&mut a);
        world.remove(&mut a, b.device());
        world.upload(&mut a);
        b.edit(&world.env, entry(), vec![name("of b")]).unwrap();
        let round = world.prepare(&b);
        assert_eq!(*round.outcome(), RoundOutcome::Removed);
        assert_eq!(b.finish(round), Ok(ToSave::File));
        assert!(b.is_removed() && b.needs_saving());
        let refused = b.edit(&world.env, entry(), vec![name("too late")]);
        assert_eq!(refused, Err(Error::ReadOnly));

        let sealed = b.seal(&mut world.env, Some(&saved)).unwrap();
        b.confirm_saved(&sealed).unwrap();
        assert!(sealed.state.removed && !b.needs_saving());
        let opened = open_as(&world.env, &sealed, b.device()).unwrap();
        assert!(opened.is_removed() && !opened.is_read_only());
        assert_eq!(*opened.list()[0].name, "of b");
    }

    #[test]
    fn a_removed_device_can_be_exported() {
        let env = &mut Machine::at(NOW);
        for (what, remove) in removals() {
            let mut vault = example();
            remove(&mut vault);
            let sealed = vault.save(env).unwrap();
            let state = vault.export_started(&sealed).unwrap();
            assert_eq!(state, sealed.exported(), "{what}");
            assert_eq!(state.mark, UploadMark::Started);
            // The backup is restored elsewhere as any other.
            let n = restore(env, &sealed.file, Credential::Key(&key())).vault;
            assert!(!n.is_removed());
            assert_eq!(n.list(), example().list());
        }
    }

    // Removing a device.

    #[test]
    fn removal_names_the_newest_known_file() {
        let env = &Machine::at(NOW + 5);
        let known = |sequence, number| Known {
            sequence,
            short_fingerprint: [number; 8],
            latest_date: 0,
            recent: vec![],
        };
        for (files, sequence, number) in [
            (vec![known(4, 1)], 4, 1),
            // A copied device: the greatest sequence, then the greatest fingerprint.
            (vec![known(9, 1), known(9, 2), known(8, 3)], 9, 2),
            (vec![], 0, 0),
            // A backup is no file that was in storage.
            (vec![known(0, 1)], 0, 0),
            (vec![known(4, 1), known(0, 2)], 4, 1),
        ] {
            let mut vault = example();
            if !files.is_empty() {
                vault.notes.known = [(B, files)].into();
            }
            let before = snapshot(&vault);
            vault.remove_device(env, B, None).unwrap();
            // Field 4 only, in a new record.
            let mark = Value::Array(vec![
                Value::Uint(sequence),
                Value::Bytes(vec![number; 8]),
                Value::Uint(NOW + 5),
            ]);
            let record = &vault.shared.devices[&B.0[..]];
            assert_eq!(*record, [(4, Field::Mark(mark))].into());
            assert!(vault.needs_saving());
            assert!(vault.save(&mut Machine::at(NOW)).is_ok());
            // No tick, and nothing else.
            vault.shared.devices.remove(&B.0[..]);
            assert_eq!(vault.shared, before.shared);
            assert_eq!(vault.notes.last_tick, before.notes.last_tick);
        }

        let mut vault = example();
        let before = snapshot(&vault);
        let removed = vault.remove_device(env, own(), None);
        assert_eq!(removed, Err(Error::NotAllowedForType));
        assert_eq!(snapshot(&vault), before);
    }

    /// The greater mark, with the earlier date.
    #[test]
    fn second_removal_joins_the_marks() {
        for (old, date, new) in [
            ((3, 100), 200, (5, 100)),
            ((3, 300), 200, (5, 200)),
            ((7, 100), 200, (7, 100)),
            ((7, 300), 200, (7, 200)),
        ] {
            let mut vault = example();
            let mut file = Other::new(B, 5).known();
            file.short_fingerprint = [9; 8];
            vault.notes.known = [(B, vec![file])].into();
            let name = Field::Single(at(B, 1), text("Phone"));
            let record = [(1, name)].into();
            vault.shared.devices.insert(B.0.to_vec(), record);
            mark(&mut vault.shared, B, old.0, old.1);
            vault.remove_device(&Machine::at(date), B, None).unwrap();
            let mark = vault.shared.removal(B).unwrap();
            assert_eq!((mark.sequence, mark.date_ms), new);
            let number = if new.0 == 5 { 9 } else { 1 };
            assert_eq!(mark.short_fingerprint, [number; 8]);
            assert_eq!(vault.shared.devices[&B.0[..]].len(), 2);
        }
    }

    /// First a round with the file of that device, so that its edits stay.
    #[test]
    fn removed_device_loses_no_edit_that_is_in_storage() {
        let (mut world, mut a) = World::new();
        let mut b = world.join();
        let mut c = world.join();
        b.edit(&world.env, entry(), vec![name("last edit")])
            .unwrap();
        world.upload(&mut b);

        let file = world.stored[&b.device()].clone();
        let files = [StoredFile {
            device: b.device(),
            bytes: &file,
        }];
        let env = &mut world.env;
        let round = a.prepare_round(env, &files, None, Answers::default());
        let round = round.unwrap();
        assert_eq!(*round.outcome(), RoundOutcome::Complete);
        assert_eq!(a.finish(round), Ok(ToSave::File));
        a.remove_device(env, b.device(), Some(&file)).unwrap();
        let mark = a.shared.removal(b.device()).unwrap();
        assert_eq!(mark.short_fingerprint, short_of(&file));
        world.upload(&mut a);

        // An edit that B uploads later does not reach the others, but they know of it.
        b.edit(&world.env, entry(), vec![name("too late")]).unwrap();
        world.upload(&mut b);
        for vault in [&mut a, &mut c] {
            let changed = [Report::RemovedDeviceChanged(b.device())];
            assert_eq!(world.sync(vault), changed);
            assert_eq!(*vault.list()[0].name, "last edit");
        }
        let round = world.prepare(&b);
        assert_eq!(*round.outcome(), RoundOutcome::Removed);
    }

    /// Only a round merges the file, and only then does nobody lose what is in it.
    #[test]
    fn device_with_a_file_that_is_not_merged_is_not_removed() {
        let (mut world, mut a) = World::new();
        let mut b = world.join();
        b.edit(&world.env, entry(), vec![name("last edit")])
            .unwrap();
        world.upload(&mut b);
        let id = b.device();
        let first = snapshot(&a);
        let new = world.stored[&id].clone();
        let refused = a.remove_device(&world.env, id, Some(&new));
        assert_eq!(refused, Err(Error::StorageChanged));
        assert_eq!(snapshot(&a), first);

        // A round without this file is not enough, and neither is a backup that has it.
        let file = world.stored.remove(&id).unwrap();
        world.round(&mut a);
        let refused = a.remove_device(&world.env, id, Some(&file));
        assert_eq!(refused, Err(Error::StorageChanged));
        let mut listed = Other::new(id, 9);
        listed.notes.uploads.clone_from(&b.notes.uploads);
        let mut backup = listed.known();
        backup.sequence = 0;
        a.notes.known = [(id, vec![backup])].into();
        let refused = a.remove_device(&world.env, id, Some(&file));
        assert_eq!(refused, Err(Error::StorageChanged));

        world.stored.insert(id, file.clone());
        world.round(&mut a);
        let after = a.remove_device(&world.env, id, Some(&file));
        assert_eq!(after, Ok(()));
        assert_eq!(
            a.shared.removal(id).unwrap().short_fingerprint,
            short_of(&file)
        );
        assert_eq!(*a.list()[0].name, "last edit");
    }

    /// A newer file that this vault knows lists it, so everything in it was merged.
    #[test]
    fn older_file_does_not_stop_the_removal() {
        let (mut world, mut a) = World::new();
        let mut b = world.join();
        let old = world.stored[&b.device()].clone();
        b.edit(&world.env, entry(), vec![name("new")]).unwrap();
        world.upload(&mut b);
        world.round(&mut a);
        let removed = a.remove_device(&world.env, b.device(), Some(&old));
        assert_eq!(removed, Ok(()));
        let new = short_of(&world.stored[&b.device()]);
        assert_eq!(a.shared.removal(b.device()).unwrap().short_fingerprint, new);
    }

    #[test]
    fn file_that_cannot_be_opened_does_not_stop_the_removal() {
        let good = Other::new(B, 5).file();
        let mut damaged = good.clone();
        damaged[300] ^= 1;
        let mut other_format = good.clone();
        other_format[5] = 3;
        let mut large = good.clone();
        large.resize(MAX_UPLOAD_BYTES + 1, 0);
        let newer = Other::new(B, 5).file_for(2, place().0, &key());
        let of_another_device = Other::new(C, 5).file();
        let env = &Machine::at(NOW);
        for (what, stored, result) in [
            ("good", Some(good), Err(Error::StorageChanged)),
            ("none", None, Ok(())),
            ("damaged", Some(damaged), Ok(())),
            ("another format", Some(other_format), Ok(())),
            ("a later version", Some(newer), Ok(())),
            ("too large", Some(large), Ok(())),
            ("empty", Some(vec![]), Ok(())),
            ("another device", Some(of_another_device), Ok(())),
        ] {
            let mut vault = example();
            let removed = vault.remove_device(env, B, stored.as_deref());
            assert_eq!(removed, result, "{what}");
            assert_eq!(vault.shared.is_removed(B), result.is_ok(), "{what}");
        }
    }

    /// Rounds drop its newer files, so these never become known. The mark can only grow.
    #[test]
    fn device_that_is_removed_already_can_be_removed_again() {
        let mut vault = example();
        mark(&mut vault.shared, B, 7, 100);
        for sequence in [6, 7, 8] {
            let file = Other::new(B, sequence).file();
            let removed = vault.remove_device(&Machine::at(200), B, Some(&file));
            assert_eq!(removed, Ok(()));
            let mark = vault.shared.removal(B).unwrap();
            assert_eq!((mark.sequence, mark.date_ms), (7, 100));
        }
    }

    /// B uploads between the last look at storage and the removal. Nobody merges that,
    /// but B still has it.
    #[test]
    fn upload_during_the_removal_is_not_lost() {
        let (mut world, mut a) = World::new();
        let mut b = world.join();
        world.sync(&mut a);
        let seen = world.stored[&b.device()].clone();
        b.edit(&world.env, entry(), vec![name("last edit")])
            .unwrap();
        world.upload(&mut b);
        a.remove_device(&world.env, b.device(), Some(&seen))
            .unwrap();
        world.upload(&mut a);
        let changed = [Report::RemovedDeviceChanged(b.device())];
        assert_eq!(world.sync(&mut a), changed);
        assert_eq!(*a.list()[0].name, "Example");

        let round = world.prepare(&b);
        assert_eq!(*round.outcome(), RoundOutcome::Removed);
        b.finish(round).unwrap();
        assert_eq!(*b.list()[0].name, "last edit");
    }

    /// The same, but B never comes back. A's user wants what it uploaded.
    #[test]
    fn late_upload_of_a_removed_device_can_be_merged() {
        for removes_again in [false, true] {
            let (mut world, mut a) = World::new();
            let (mut b, mut c) = (world.join(), world.join());
            let gone = b.device();
            world.sync(&mut a);
            world.remove(&mut a, gone);
            let first = a.shared.removal(gone).unwrap();
            world.upload(&mut a);
            world.env.now += 1000;
            b.edit(&world.env, entry(), vec![name("last edit")])
                .unwrap();
            world.upload(&mut b);
            drop(b);
            let changed = [Report::RemovedDeviceChanged(gone)];
            for vault in [&mut a, &mut c] {
                assert_eq!(world.sync(vault), changed);
                assert_eq!(*vault.list()[0].name, "Example");
            }

            let mut answers = Answers::default();
            answers.merge_removed(gone);
            let round = world.prepare_with(&a, answers);
            assert_eq!(*round.outcome(), RoundOutcome::Complete);
            assert_eq!(round.reports().count(), 0);
            a.finish(round).unwrap();
            assert_eq!(*a.list()[0].name, "last edit");
            let mut expected = first;
            if removes_again {
                world.remove(&mut a, gone);
                let file = &world.stored[&gone];
                expected.sequence = read_header(file).unwrap().sequence;
                expected.short_fingerprint = short_of(file);
                assert!(expected.sequence > first.sequence);
            }
            assert_eq!(a.shared.removal(gone), Some(expected));
            world.upload(&mut a);

            // Everybody agrees, also a device that joins now.
            for _ in 0..2 {
                assert_eq!(world.sync(&mut c), []);
                assert_eq!(world.sync(&mut a), []);
            }
            let mut n = world.join();
            for vault in [&mut a, &mut c, &mut n] {
                assert_eq!(world.sync(vault), []);
            }
            assert_eq!(*c.list()[0].name, "last edit");
            assert!(a.shared == n.shared && c.shared == n.shared);
        }
    }

    /// The trash date is never before a date that the device has seen from others.
    #[test]
    fn entry_trashed_by_a_slow_device_has_no_early_date() {
        let (mut world, mut a) = World::new();
        let mut b = world.join();
        world.sync(&mut a);
        world.sync(&mut b);
        world.env.now = NOW - 60 * DAY;
        assert_eq!(b.check_clock(&world.env, FINE), ClockCheck::Wrong);
        b.trash(&world.env, entry()).unwrap();
        world.upload(&mut b);

        world.env.now = NOW;
        world.sync(&mut a);
        assert_eq!(a.list()[0].in_trash, Some(NOW));
    }
}
