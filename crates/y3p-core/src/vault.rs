//! Creating, unlocking and sealing a vault, and keeping its clock.
//!
//! - `open` finds a file the user can unlock.
//! - `edits` applies the user's changes.
//! - `devices` adds and removes devices.
//! - `rounds` merges files, `found` checks them and `large` handles large removals.
//! - `uploads` tracks files sent to storage.
//! - `compare` brings back values from another copy.
//! - `copies` keeps earlier copies and checks what a backup lacks.
//! - `copy` copies entries to another vault.
//! - `import` adds entries from other apps.
//! - `site_passkeys` makes passkeys of websites and signs in with them.

mod compare;
mod copies;
mod copy;
mod devices;
mod edits;
mod found;
mod import;
mod large;
#[cfg(test)]
mod later_secrets;
mod locked;
mod open;
mod passkey;
mod rounds;
mod site_passkeys;
#[cfg(test)]
mod stories;
#[cfg(test)]
mod tabs;
#[cfg(test)]
mod testing;
mod uploads;

pub use compare::{Difference, DifferentField, FieldName, Here, OtherCopy, Pick};
pub use copies::{ChangedSince, OldSlots};
pub use copy::Copied;
pub use devices::{DeviceInfo, Join, NewDevice, Restored};
pub use edits::{KitInfo, KitKind, NewKit};
pub use import::{Already, NewEntry};
pub use large::{Answer, Answers, EntryRemoval, RemovedEntries};
pub use open::{Approval, Credential, StoredFile};
#[cfg(any(test, feature = "test-tools"))]
pub(crate) use passkey::open_lock_key;
pub use passkey::{SealedForPasskey, open_with_passkey};
use rounds::vault_length;
pub use rounds::{Report, Round, RoundOutcome, ToSave};
pub use site_passkeys::SitePasskeyExport;
pub use uploads::{
    FinishedUpload, ReadyUpload, Saved, SavedState, StartedUpload, UploadCheck, UploadMark,
    UploadNeed, UploadStart,
};

use zeroize::Zeroizing;

use self::open::{Opened, open_one};
use self::uploads::SavedFile;
use crate::body::{READER_VERSION, has_unknown_outside_entries};
use crate::cbor::Value;
use crate::crypto::{FORMAT_VERSION, HashSetting, LockKey, MasterPassword, SecretKey, VaultKey};
use crate::limits::MAX_NAME_BYTES;
use crate::lock::VaultHash;
use crate::{
    ClockCheck, ClockReport, DeviceId, Env, Error, Field, KeysToWrap, NewHeader, Notes, Record,
    Shared, Slots, Stamp, VaultId, check_clock, decode_body, encode_body, fingerprint, next_tick,
    open_file, seal_file,
};

// Fields of the settings and of a device (section 8 of the format).
const VAULT_NAME: u64 = 1;
const KITS: u64 = 3;
const DEVICE_NAME: u64 = 1;
const DEVICE_ADDED: u64 = 2;
const DEVICE_NEWEST_FORMAT: u64 = 3;

/// An open vault, all of it in memory.
///
/// A call that fails leaves it as it was. If [`Vault::needs_saving`] is true
/// afterwards, the client seals it, saves the result and confirms that with
/// [`Vault::confirm_saved`]. Sealing can fail with `TooLarge` after an edit that
/// worked, so the client says that something is saved only once it is.
///
/// Several tabs or processes can have the same vault open. So every call that gives
/// the client something to save takes what is saved now, or `None` if nothing is
/// yet. The client reads that in the same transaction, under a lock that all of them
/// share. If it is not what this `Vault` came from, the call gives
/// `SavedVaultChanged` and changes nothing: the client unlocks what is saved, and
/// makes the change there.
#[derive(Debug)]
pub struct Vault {
    id: VaultId,
    device: DeviceId,
    key: VaultKey,
    slots: Slots,
    shared: Shared,
    notes: Notes,
    /// What is saved, as far as this vault knows. None for a new vault.
    saved: Option<SavedFile>,
    /// What the client got last to save. It counts only once it is known to be saved.
    to_confirm: Option<SavedFile>,
    /// Whether another device removed this one, unless the vault says it itself.
    removed: bool,
    last_finished: Option<FinishedUpload>,
    /// The own file in storage, if a round has merged it and found nothing new.
    merged_own: Option<[u8; 8]>,
    clock: ClockCheck,
    /// The time of the storage at the last check of the clock, if it was known.
    storage_ms: Option<u64>,
    read_only: bool,
    /// Goes up with every change that needs a new file.
    changes: u64,
}

/// What the user chooses for a new vault.
#[derive(Clone, Copy)]
pub struct NewVault<'a> {
    pub password: &'a str,
    /// `LowMemory` only for a device that is short of memory.
    pub setting: HashSetting,
    pub vault_name: &'a str,
    pub device_name: &'a str,
    pub kit: Option<KitKind>,
}

/// What a device tells the others in the storage that it leaves (notes 6, section 8 of the
/// format).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The vault is in another storage now.
    StorageMoved,
    /// Somebody made a new vault with new keys from this one.
    FreshKeys,
}

impl Notice {
    fn number(self) -> u64 {
        match self {
            Self::StorageMoved => 1,
            Self::FreshKeys => 2,
        }
    }
}

/// The time and the ticks of one operation. The clock is read once for it, and
/// the ticks count only if the operation works: see [`Vault::changed`].
struct Ticks {
    now_ms: u64,
    /// The same, or none while the clock looks wrong.
    clock_ms: Option<u64>,
    last: u64,
    device: DeviceId,
}

impl Ticks {
    fn next_stamp(&mut self) -> Result<Stamp, Error> {
        self.last = next_tick(self.clock_ms, self.last)?;
        Ok(Stamp {
            tick: self.last,
            device: self.device,
        })
    }
}

impl Vault {
    /// Makes a new vault, which counts as opening it. It exists only in memory:
    /// the client seals and saves it once, also with entries that are added
    /// before that. Gives the recovery kit to print, if one was wanted.
    ///
    /// The client shows the kit only after it has confirmed that the vault is saved:
    /// before that, it opens nothing. If the user did not confirm having it, the client
    /// makes a new one.
    ///
    /// Runs Argon2id twice: the new password is tried.
    ///
    /// Takes random bytes in this order: vault id (16), device id (8), vault key
    /// (32), lock key (32), then as [`Vault::change_password`] and [`Vault::new_kit`].
    pub fn create(
        env: &mut dyn Env,
        new: &NewVault<'_>,
        clock: ClockReport,
    ) -> Result<(Self, Option<NewKit>), Error> {
        let password = MasterPassword::new(new.password)?;
        let [vault_name, device_name] = [new.vault_name, new.device_name].map(name_value);
        let (vault_name, device_name) = (vault_name?, device_name?);

        let (id, device) = (VaultId::random(env)?, DeviceId::random(env)?);
        let mut vault = Self::empty(id, device, VaultKey::random(env)?);
        // Only in the slots, and gone after that.
        let lock = LockKey::random(env)?;
        let now_ms = env.now_ms();
        vault.note_opening(now_ms, clock);

        let mut ticks = vault.ticks(now_ms);
        let name = Field::Single(ticks.next_stamp()?, vault_name);
        vault.shared.settings.insert(VAULT_NAME, name);
        let stamp = ticks.next_stamp()?;
        vault.slots = vault.with_password(env, stamp, &password, new.setting, &lock)?;
        let kit = match new.kit {
            Some(kind) => Some(vault.replace_kit(env, &mut ticks, kind, &lock)?),
            None => {
                let stamp = ticks.next_stamp()?;
                let keys = KeysToWrap {
                    vault: &vault.key,
                    lock: &lock,
                };
                vault.slots.set_recovery(env, vault.id, stamp, None, keys)?;
                None
            }
        };
        let record = device_record(&mut ticks, Some(device_name))?;
        vault.shared.devices.insert(vault.device.0.to_vec(), record);
        vault.changed(&ticks);
        Ok((vault, kit))
    }

    /// A vault without contents or slots, on a new device.
    fn empty(id: VaultId, device: DeviceId, key: VaultKey) -> Self {
        Self {
            id,
            device,
            key,
            slots: Slots::default(),
            shared: Shared::default(),
            notes: Notes::default(),
            saved: None,
            to_confirm: None,
            removed: false,
            last_finished: None,
            merged_own: None,
            clock: ClockCheck::Wrong,
            storage_ms: None,
            read_only: false,
            changes: 0,
        }
    }

    /// The vault in a file, before the clock is raised and checked.
    fn from_opened(opened: Opened) -> Self {
        let Opened {
            header,
            key,
            shared,
            notes,
            ..
        } = opened;
        Self {
            slots: header.slots,
            shared,
            notes,
            read_only: header.min_reader > READER_VERSION,
            ..Self::empty(header.vault, header.device, key)
        }
    }

    /// Opens the saved vault of this device, which the client found under this
    /// vault and device id ("Opening one file", section 6 of the format).
    ///
    /// A file with a minimum reader version above 1 opens read-only: every change,
    /// seal and upload gives `ReadOnly`. Opening changes nothing in it.
    pub fn unlock(
        env: &dyn Env,
        saved: &Saved,
        place: (VaultId, DeviceId),
        credential: Credential<'_>,
        clock: ClockReport,
    ) -> Result<Self, Error> {
        let opened = open_one(&saved.file, Some(place), credential)?;
        let sequence = opened.header.sequence;
        let mut vault = Self::from_opened(opened);
        let state = saved.known_state();
        vault.removed = state.removed;
        vault.last_finished = state.last_finished;
        if vault.read_only {
            return Ok(vault);
        }
        let mut file = vault.saved_as(&saved.file, sequence, vault.notes.last_tick, state)?;
        if vault.notes.moved.take().is_some() {
            // Only that one file has the notice. The next one is without it.
            file.has_notice = true;
            vault.count_change();
        }
        vault.saved = Some(file);
        vault.follow_mark(&file, state.mark);
        vault.notes.last_tick = greatest_tick(&vault.notes, &vault.shared, &vault.slots);
        vault.note_opening(env.now_ms(), clock);
        Ok(vault)
    }

    /// Makes the next file of this device ("Writing a file", section 5 of the
    /// format). The client saves the result in place of `saved`, in the same
    /// transaction, and then calls [`Vault::confirm_saved`]. If saving fails, it seals
    /// again.
    ///
    /// A device that was removed can still save what it has.
    ///
    /// Reads the file back with all checks before it returns. `TooLarge` if it is
    /// over 16 MiB. After any error, what was saved before stays valid, and this vault is
    /// as before.
    ///
    /// Takes random bytes in this order: file salt (32), nonce (24).
    pub fn seal(&mut self, env: &mut dyn Env, saved: Option<&Saved>) -> Result<Saved, Error> {
        self.check_not_read_only()?;
        self.check_saved(saved)?;
        self.seal_next(env, None)
    }

    /// The same, with a notice for the devices that still use the storage that this one leaves:
    /// their next round gives [`Report::Moved`]. The client saves this file, marks its upload as
    /// started and uploads it to the old storage. It never marks it as finished: the storage that
    /// counts from now on is another one.
    ///
    /// Only this file has the notice. So [`Vault::needs_saving`] is true afterwards, and the
    /// client saves the vault again when the notice was uploaded, before any other upload.
    ///
    /// `ReadOnly` for a device that was removed: it uploads nothing.
    pub fn seal_notice(
        &mut self,
        env: &mut dyn Env,
        saved: Option<&Saved>,
        notice: Notice,
    ) -> Result<Saved, Error> {
        self.check_writable()?;
        self.check_saved(saved)?;
        let sealed = self.seal_next(env, Some(notice))?;
        self.count_change();
        Ok(sealed)
    }

    /// The client has saved this in place of what was saved before. Until it says so,
    /// [`Vault::needs_saving`] stays true.
    ///
    /// If it cannot say so, because it never learned whether saving worked, the next
    /// call that takes what is saved finds out.
    pub fn confirm_saved(&mut self, saved: &Saved) -> Result<(), Error> {
        self.check_not_read_only()?;
        self.check_saved(Some(saved))
    }

    /// Refuses with `SavedVaultChanged` if this is not what the vault came from: what it
    /// was unlocked from, or what the client got from it since and has saved.
    fn check_saved(&mut self, saved: Option<&Saved>) -> Result<(), Error> {
        let found = saved.map(Saved::known_state);
        let is_found = |file: &SavedFile| Some(file.state) == found;
        if self.to_confirm.as_ref().is_some_and(is_found) {
            self.saved = self.to_confirm.take();
        }
        if self.saved.map(|file| file.state) != found {
            return Err(Error::SavedVaultChanged);
        }
        Ok(())
    }

    fn seal_next(&mut self, env: &mut dyn Env, notice: Option<Notice>) -> Result<Saved, Error> {
        let last = self.saved_file().map_or(0, |file| file.upload.sequence);
        let sequence = last.checked_add(1).ok_or(Error::ClockExhausted)?;

        let mut notes = self.notes.clone();
        let now_ms = env.now_ms();
        notes.note_date(self.clock_ms(now_ms));
        notes.moved = notice.map(|notice| (notice.number(), now_ms));
        let file = self.write_file(env, sequence, &notes)?;
        // A file that does not open must not replace the saved one.
        let place = (self.id, self.device);
        let (header, body) = open_file(&file, &self.key, Some(place))?;
        decode_body(&body, header.min_reader, header.device)?;
        drop(body);

        let state = self.state_of(fingerprint(&file), UploadMark::None);
        let mut next = self.saved_as(&file, sequence, notes.last_tick, state)?;
        next.has_notice = notes.moved.take().is_some();
        self.to_confirm = Some(next);
        self.notes = notes;
        Ok(Saved { file, state })
    }

    /// Looks at the clock again: when the time of the storage becomes known, and when
    /// the clock jumped. It decides about ticks until the next report, and the date of an
    /// entry that is put in the trash is not before the time of the storage in it.
    pub fn check_clock(&mut self, env: &dyn Env, report: ClockReport) -> ClockCheck {
        self.check_clock_at(env.now_ms(), report)
    }

    fn check_clock_at(&mut self, now_ms: u64, report: ClockReport) -> ClockCheck {
        self.storage_ms = report.storage_ms;
        self.clock = check_clock(now_ms, &self.notes.others_dates(), report);
        self.clock
    }

    /// The result of the last check of the clock.
    pub fn clock(&self) -> ClockCheck {
        self.clock
    }

    /// Wipes the keys and all contents from memory. Dropping the vault does the
    /// same.
    pub fn lock(self) {
        drop(self);
    }

    pub fn id(&self) -> VaultId {
        self.id
    }

    /// For what belongs only to this vault, and not to another one with its id.
    fn hash(&self) -> VaultHash {
        VaultHash::of(self.id, &self.key)
    }

    /// The id that this device has now.
    pub fn device(&self) -> DeviceId {
        self.device
    }

    /// For [`seal_local`](crate::seal_local) and [`open_local`](crate::open_local).
    /// Never save it.
    pub fn key(&self) -> &VaultKey {
        &self.key
    }

    /// The secret key, which the device keeps beside the vault: unlocking with the
    /// master password needs it. It is calculated from the vault key, and never taken
    /// from a file, where somebody could have replaced it.
    pub fn secret(&self) -> SecretKey {
        SecretKey::of(self.id, &self.key)
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Whether something changed since the vault was unlocked or last known to be
    /// saved.
    pub fn needs_saving(&self) -> bool {
        !self.read_only && self.saved.is_none_or(|file| file.changes != self.changes)
    }

    /// The name of the vault. Empty if there is none.
    pub fn name(&self) -> Zeroizing<String> {
        name_in(&self.shared.settings, VAULT_NAME)
    }

    /// Whether it holds something outside of its entries that this version does not know: in its
    /// settings, in the record of a device, or in a collection of a later version. Also `true` if
    /// it is read-only: then something can have been left out.
    ///
    /// None of that goes along when entries are copied, or into an export. So the client then
    /// never says that everything was copied, or that this vault is not needed any more.
    pub fn has_unknown_outside_entries(&self) -> bool {
        self.read_only || has_unknown_outside_entries(&self.shared)
    }

    /// For [`test_snapshot`](crate::test_tools::test_snapshot).
    #[cfg(feature = "test-tools")]
    pub(crate) fn parts(&self) -> (Shared, Slots, Notes) {
        (self.shared.clone(), self.slots.clone(), self.notes.clone())
    }

    /// For everything that saves, uploads or merges.
    fn check_not_read_only(&self) -> Result<(), Error> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        Ok(())
    }

    /// For every edit. A device that was removed only joins as a new one, and nobody
    /// would get what is still written in its old vault.
    fn check_writable(&self) -> Result<(), Error> {
        self.check_not_read_only()?;
        if self.is_removed() {
            return Err(Error::ReadOnly);
        }
        Ok(())
    }

    /// Steps 4 and 5 of writing a file.
    fn write_file(
        &self,
        env: &mut dyn Env,
        sequence: u64,
        notes: &Notes,
    ) -> Result<Vec<u8>, Error> {
        vault_length(&self.shared, &self.slots, notes)?;
        let body = encode_body(&self.shared, notes, self.device)?;
        let header = NewHeader {
            min_reader: READER_VERSION,
            vault: self.id,
            device: self.device,
            sequence,
            slots: self.slots.clone(),
        };
        seal_file(env, &header, &self.key, &body)
    }

    /// Checks the clock, and notes the date. For opening a vault, after the clock was
    /// raised and before the first tick.
    fn note_opening(&mut self, now_ms: u64, report: ClockReport) {
        self.check_clock_at(now_ms, report);
        self.notes.note_date(self.clock_ms(now_ms));
    }

    /// The time, or none while the clock looks wrong.
    fn clock_ms(&self, now_ms: u64) -> Option<u64> {
        (self.clock == ClockCheck::Fine).then_some(now_ms)
    }

    fn ticks(&self, now_ms: u64) -> Ticks {
        Ticks {
            now_ms,
            clock_ms: self.clock_ms(now_ms),
            last: self.notes.last_tick,
            device: self.device,
        }
    }

    /// Keeps the ticks of a change that worked.
    fn changed(&mut self, ticks: &Ticks) {
        self.notes.last_tick = ticks.last;
        self.notes.note_date(ticks.clock_ms);
        self.count_change();
    }

    fn count_change(&mut self) {
        self.changes = self.changes.wrapping_add(1);
    }
}

/// The record of a device that starts now, with one tick for each field.
fn device_record(ticks: &mut Ticks, name: Option<Value>) -> Result<Record, Error> {
    let added = Value::Uint(ticks.now_ms);
    let newest_format = Value::Uint(FORMAT_VERSION.into());
    let fields = [
        (DEVICE_NAME, name),
        (DEVICE_ADDED, Some(added)),
        (DEVICE_NEWEST_FORMAT, Some(newest_format)),
    ];
    let fields = fields.into_iter();
    let fields = fields.filter_map(|(field, value)| Some((field, value?)));
    fields
        .map(|(field, value)| Ok((field, Field::Single(ticks.next_stamp()?, value))))
        .collect()
}

/// The name of a vault or device.
fn name_value(name: &str) -> Result<Value, Error> {
    if name.len() > MAX_NAME_BYTES {
        return Err(Error::TooLarge);
    }
    Ok(Value::Text(name.to_owned()))
}

/// The name of a vault or device in its record, empty if there is none.
fn name_in(record: &Record, field: u64) -> Zeroizing<String> {
    match record.get(&field) {
        Some(Field::Single(_, name)) => name.clone().into_text().unwrap_or_default(),
        _ => Zeroizing::default(),
    }
}

/// The greatest tick in a file, for raising the clock ("Raising the clock",
/// section 2 of merging). `notes` are those in the file.
fn greatest_tick(notes: &Notes, shared: &Shared, slots: &Slots) -> u64 {
    let ticks = [shared.greatest_tick(), slots.greatest_tick()];
    ticks.into_iter().fold(notes.last_tick, u64::max)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::testing::{
        DAY, Machine, NOW, PASSWORD, T, code, entry, example, file, key, marked, name, open, place,
        ready, saved, secret, single, snapshot, text,
    };
    use super::{
        Credential, FinishedUpload, KitKind, NewVault, Saved, SavedState, UploadMark, UploadNeed,
        Vault, greatest_tick,
    };
    use crate::cbor::{Value, decode, encode};
    use crate::crypto::{HashSetting, RecoveryCode, SecretKey, VaultKey};
    use crate::limits::MAX_TICK;
    use crate::test_tools::argon2id_runs;
    use crate::testing::{A, B, BODY, C, at, example_slots, hex, seen, up};
    use crate::totp::{Algorithm, OtpSettings};
    use crate::{
        Approval, ClockCheck, ClockReport, DeviceId, Edit, Entry, EntryId, EntryType, Error, Field,
        History, HistoryField, ItemKey, Kit, Known, Notes, Record, Shared, Slots, Storage, Upload,
        VaultId, Version, content_digest, decode_body, encode_body, fingerprint, open_file,
        read_header,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const FINE: ClockReport = ClockReport {
        storage_ms: None,
        jumped_ms: 0,
    };
    /// What makes the clock look wrong.
    const JUMPED: ClockReport = ClockReport {
        storage_ms: None,
        jumped_ms: u64::MAX,
    };

    const NEW: NewVault<'_> = NewVault {
        password: PASSWORD,
        setting: HashSetting::LowMemory,
        vault_name: "Home",
        device_name: "Laptop",
        kit: None,
    };

    fn create(new: &NewVault<'_>) -> Vault {
        let (vault, _) = Vault::create(&mut Machine::at(NOW), new, FINE).unwrap();
        vault
    }

    /// The sequence of a file, and its contents.
    fn read(vault: &Vault, saved: &Saved) -> (u64, Shared, Notes) {
        let place = (vault.id, vault.device);
        let (header, body) = open_file(&saved.file, &vault.key, Some(place)).unwrap();
        let (shared, notes) = decode_body(&body, header.min_reader, vault.device).unwrap();
        (header.sequence, shared, notes)
    }

    /// The slots of the example and one of a type that only a later version
    /// knows, which is also given alone.
    fn with_unknown_slot(kind: u8, tick: u64, length: u32) -> (Slots, Vec<u8>) {
        let mut slot = vec![kind];
        slot.extend([7; 16]);
        slot.extend(tick.to_be_bytes());
        slot.extend([8; 8]);
        slot.extend(length.to_be_bytes());
        slot.resize(slot.len() + usize::try_from(length).unwrap(), 9);
        let bytes = [&example_slots().to_bytes()[..], &slot].concat();
        (Slots::from_bytes(&bytes).unwrap(), slot)
    }

    // Creating.

    /// Creating a vault, adding the entry and sealing gives every byte of the
    /// file in section 12 of the format.
    #[test]
    fn new_vault_is_the_one_in_the_worked_example() {
        let env = &mut Machine::at(NOW);
        env.given = [
            up(0, 16),    // vault id
            up(0xa1, 8),  // device id
            up(0x20, 32), // vault key
            up(0x40, 32), // lock key
            up(0x60, 16), // password slot: hash salt, slot salt, nonce
            up(0x70, 32),
            up(0x90, 24),
            up(0x50, 16), // recovery code
            up(0xb0, 32), // recovery slot: slot salt, nonce
            up(0xd0, 24),
            vec![7, 19, 3, 23], // kit id
            up(0xf0, 16),       // entry id
            up(0xc0, 32),       // file salt and nonce
            up(0xe0, 24),
        ]
        .concat();
        let new = NewVault {
            setting: HashSetting::Standard,
            kit: Some(KitKind::Normal),
            ..NEW
        };
        let (mut vault, kit) = Vault::create(env, &new, FINE).unwrap();
        assert!(vault.needs_saving());
        let kit = kit.unwrap();
        assert_eq!(*kit.id, "7K3Q");
        assert!(matches!(kit.kit, Kit::Normal(key) if key.as_bytes()[..] == up(0x50, 16)));

        let otp = OtpSettings {
            secret: b"12345678901234567890".to_vec().into(),
            algorithm: Algorithm::Sha1,
            digits: 6,
            period: 30,
        };
        let edits = vec![name("Example"), Edit::Otp(otp)];
        let id = vault.add_entry(env, EntryType::Code, edits).unwrap();
        assert_eq!(id, entry());

        let saved = vault.save(env).unwrap();
        assert!(env.given.is_empty());
        let file = fingerprint(&saved.file);
        let state = SavedState::default();
        assert_eq!(saved.state, SavedState { file, ..state });
        assert_eq!(saved.file.len(), 33_312);
        assert_eq!(
            fingerprint(&saved.file)[..],
            hex("921ee3272c0e8c81fcbce64f07eb8de31ae205ecddedbcc812288a2589a37366")
        );
        assert!(!vault.needs_saving());

        // It opens with each of its credentials.
        let (key, secret, code) = (key(), secret(), code());
        for credential in [
            Credential::Password {
                password: PASSWORD,
                secret: &secret,
            },
            Credential::Recovery(&code),
            Credential::Key(&key),
        ] {
            let opened = Vault::unlock(env, &saved, place(), credential, FINE).unwrap();
            assert_eq!(snapshot(&opened), snapshot(&vault));
            assert_eq!(opened.key().as_bytes(), key.as_bytes());
        }
    }

    #[test]
    fn new_vault_without_a_normal_kit_opens_only_with_the_password() {
        for kit in [None, Some(KitKind::Strict)] {
            let env = &mut Machine::at(NOW);
            let (mut vault, new_kit) = Vault::create(env, &NewVault { kit, ..NEW }, FINE).unwrap();
            let slots = &vault.slots;
            assert_eq!(slots.password().unwrap().stamp.tick, T + 1);
            assert_eq!(slots.recovery().unwrap().stamp.tick, T + 2);
            assert!(slots.recovery().unwrap().contents.is_empty());

            // The kit item has the next tick, if there is one.
            let first = if kit.is_some() { T + 4 } else { T + 3 };
            let device = &vault.shared.devices[&vault.device.0[..]];
            assert_eq!(single(device, 1), (first, text("Laptop")));
            assert_eq!(single(device, 2), (first + 1, Value::Uint(NOW)));
            assert_eq!(single(device, 3), (first + 2, Value::Uint(2)));
            assert_eq!(vault.notes.last_tick, first + 2);
            assert_eq!(vault.shared.settings.contains_key(&3), kit.is_some());
            assert_eq!(vault.kit().map(|kit| kit.kind), kit);
            let secret = vault.secret();
            match new_kit.map(|new| new.kit) {
                Some(Kit::Strict(key)) => assert_eq!(key.as_bytes(), secret.as_bytes()),
                other => assert!(other.is_none() && kit.is_none()),
            }

            let saved = vault.save(env).unwrap();
            let place = (vault.id, vault.device);
            let open = |credential| Vault::unlock(env, &saved, place, credential, FINE);
            let same_bytes = RecoveryCode::from_bytes(secret.as_bytes()).unwrap();
            let refused = open(Credential::Recovery(&same_bytes)).err();
            assert_eq!(refused, Some(Error::WrongCredential));
            let opened = open(Credential::Password {
                password: PASSWORD,
                secret: &secret,
            });
            assert_eq!(snapshot(&opened.unwrap()), snapshot(&vault));
        }
    }

    #[test]
    fn new_vaults_and_their_keys_differ() {
        let env = &mut Machine::at(NOW);
        let mut create = || Vault::create(env, &NEW, FINE).unwrap().0;
        let (one, other) = (create(), create());
        assert_ne!(one.id, other.id);
        assert_ne!(one.device, other.device);
        assert_ne!(one.key.as_bytes(), other.key.as_bytes());
        let secrets = [one, other].map(|vault| *vault.secret().as_bytes());
        assert_ne!(secrets[0], secrets[1]);
    }

    #[test]
    fn nothing_is_created_from_invalid_choices() {
        let (long, fits) = ("x".repeat(1025), "x".repeat(1024));
        let create = |new: NewVault<'_>| {
            let runs = argon2id_runs();
            let error = Vault::create(&mut Machine::at(NOW), &new, FINE).err();
            // A mistake is found before the slow part.
            assert_eq!(argon2id_runs() - runs, if error.is_some() { 0 } else { 2 });
            error
        };
        let password = "abe\u{301}";
        let short = create(NewVault { password, ..NEW });
        assert_eq!(short, Some(Error::PasswordTooShort));
        let vault_name = &long;
        let too_long = create(NewVault { vault_name, ..NEW });
        assert_eq!(too_long, Some(Error::TooLarge));
        let device_name = &long;
        let too_long = create(NewVault { device_name, ..NEW });
        assert_eq!(too_long, Some(Error::TooLarge));
        let longest = create(NewVault {
            vault_name: &fits,
            device_name: &fits,
            ..NEW
        });
        assert_eq!(longest, None);
    }

    #[test]
    fn creating_needs_random_bytes_and_a_clock_in_range() {
        let kit = Some(KitKind::Normal);
        // 4 ids and keys, 3 for the password slot, 4 for the kit.
        for fills in 0..=11 {
            let mut env = Machine::at(NOW);
            env.fills = fills;
            let error = Vault::create(&mut env, &NewVault { kit, ..NEW }, FINE).err();
            let expected = (fills < 11).then_some(Error::RandomFailed);
            assert_eq!(error, expected, "{fills}");
        }
        let error = Vault::create(&mut Machine::at(1 << 47), &NEW, FINE).err();
        assert_eq!(error, Some(Error::ClockExhausted));
    }

    /// With storage time or without it, the clock is checked before the first
    /// tick.
    #[test]
    fn new_vault_with_a_wrong_clock_takes_ticks_without_it() {
        let storage = ClockReport {
            storage_ms: Some(NOW - DAY - 1),
            jumped_ms: 0,
        };
        for report in [JUMPED, storage] {
            let (vault, _) = Vault::create(&mut Machine::at(NOW), &NEW, report).unwrap();
            assert_eq!(vault.clock(), ClockCheck::Wrong);
            assert_eq!(single(&vault.shared.settings, 1), (1, text("Home")));
            assert_eq!(vault.notes.last_tick, 6);
            assert_eq!(vault.notes.latest_date, 0);
            // Other dates are the clock as it is.
            let device = &vault.shared.devices[&vault.device.0[..]];
            assert_eq!(single(device, 2), (5, Value::Uint(NOW)));
        }
    }

    // Unlocking.

    #[test]
    fn wrong_credentials_do_not_unlock() {
        let saved = saved(file(1, 1, example_slots(), &hex(BODY)));
        let env = &Machine::at(NOW);
        let unlock = |credential| Vault::unlock(env, &saved, place(), credential, FINE).err();
        let (good, other) = (secret(), SecretKey::from_bytes(&[7; 16]).unwrap());
        for (password, secret, error) in [
            ("horse-batterz", &good, Error::WrongCredential),
            ("horse-battery ", &good, Error::WrongCredential),
            (PASSWORD, &other, Error::WrongCredential),
            ("abc", &good, Error::PasswordTooShort),
        ] {
            let result = unlock(Credential::Password { password, secret });
            assert_eq!(result, Some(error), "{password}");
        }
        let code = RecoveryCode::from_bytes(&[7; 16]).unwrap();
        let result = unlock(Credential::Recovery(&code));
        assert_eq!(result, Some(Error::WrongCredential));
        let key = VaultKey::from_bytes(&[7; 32]).unwrap();
        assert_eq!(unlock(Credential::Key(&key)), Some(Error::Damaged));
    }

    /// Each step comes before the next one, and the slow one after all that need
    /// no credential.
    #[test]
    fn unlocking_checks_in_order() {
        let good = file(1, 1, example_slots(), &hex(BODY));
        let (vault, device) = place();
        let unlock = |bytes: &[u8], place, password| {
            let runs = argon2id_runs();
            let secret = secret();
            let credential = Credential::Password {
                password,
                secret: &secret,
            };
            let saved = saved(bytes.to_vec());
            let result = Vault::unlock(&Machine::at(NOW), &saved, place, credential, FINE);
            (result.err(), argon2id_runs() - runs)
        };
        let elsewhere = (vault, B);
        let flip = |at: usize| {
            let mut bytes = good.clone();
            bytes[at] ^= 1;
            bytes
        };

        let short = unlock(b"", elsewhere, "abc");
        assert_eq!(short, (Some(Error::PasswordTooShort), 0));
        for (bytes, error) in [
            (&b""[..], Error::Damaged),
            (&good[..good.len() - 1], Error::Damaged),
            (&good[..20_000], Error::Damaged),
            (b"no vault", Error::UnknownFormat),
            (&flip(6), Error::NeedsNewerVersion),
        ] {
            assert_eq!(unlock(bytes, elsewhere, PASSWORD), (Some(error), 0));
        }
        for place in [elsewhere, (VaultId([7; 16]), device)] {
            let result = unlock(&good, place, "wrong password");
            assert_eq!(result, (Some(Error::WrongPlace), 0));
        }
        let changed = flip(good.len() - 1);
        let result = unlock(&changed, place(), "wrong password");
        assert_eq!(result, (Some(Error::WrongCredential), 1));
        // The wrapped key: after the head of the slot, setting, salts and nonce.
        let result = unlock(&flip(101 + 37 + 73), place(), PASSWORD);
        assert_eq!(result, (Some(Error::Damaged), 1));
        let result = unlock(&changed, place(), PASSWORD);
        assert_eq!(result, (Some(Error::Damaged), 1));

        // A genuine file with contents that break a rule.
        let empty = file(1, 1, example_slots(), b"\xa0");
        let result = unlock(&empty, place(), PASSWORD);
        assert_eq!(result, (Some(Error::InvalidContents), 1));
    }

    /// The example's contents with something added at the places that a later
    /// version can use.
    fn newer_body() -> Vec<u8> {
        let mut body = decode(&hex(BODY)).unwrap().into_map().unwrap();
        let array = Value::Array;
        body.insert(5, (6, text("later")));
        let Value::Array(entries) = &mut body[2].1 else {
            panic!("no entries");
        };
        let Value::Array(pair) = &mut entries[0] else {
            panic!("no pair");
        };
        let Value::Map(entry) = &mut pair[1] else {
            panic!("no entry");
        };
        entry.push((5, text("later")));
        let Value::Map(record) = &mut entry[2].1 else {
            panic!("no record");
        };
        record.push((11, array(vec![Value::Uint(4), text("later")])));
        encode(&Value::Map(body)).unwrap().to_vec()
    }

    #[test]
    fn file_for_a_newer_reader_opens_read_only() {
        let slots = example_slots;
        // The same contents, without the higher number in the header.
        let refused = open(
            &Machine::at(NOW),
            &saved(file(1, 1, slots(), &newer_body())),
        );
        assert_eq!(refused.err(), Some(Error::NeedsNewerVersion));

        let saved = marked(file(2, 1, slots(), &newer_body()), UploadMark::Finished);
        let good = super::testing::saved(file(1, 1, slots(), &hex(BODY)));
        let ready = ready(&example());
        let (_, upload) = example().start_upload(&good);
        // A new day, whose date another vault would note.
        let env = &mut Machine::at(NOW + DAY);
        let mut vault = open(env, &saved).unwrap();
        assert!(vault.is_read_only());
        assert!(!vault.needs_saving());
        assert_eq!(vault.secret().as_bytes(), secret().as_bytes());
        assert_eq!(vault.notes, example().notes);
        assert_eq!(vault.list(), example().list());
        assert!(vault.code(env, entry()).is_ok());
        assert_eq!(vault.code(env, entry()), example().code(env, entry()));

        let before = snapshot(&vault);
        let stamp = at(vault.device, T + 8);
        let field = HistoryField::Otp;
        let storage = || Storage::Server {
            address: String::new().into(),
            device_code: String::new().into(),
        };
        let errors = [
            vault.seal(env, Some(&saved)).err(),
            vault.confirm_saved(&saved).err(),
            vault.needs_upload(env).err(),
            vault.check_before_upload(None).err(),
            vault.upload_started(&saved, ready).err(),
            vault.upload_finished(env, &saved, &upload).err(),
            vault.export_started(&saved).err(),
            vault
                .pairing(env, Approval::for_tests(&vault), &saved.file, storage())
                .err(),
            vault.add_entry(env, EntryType::Code, vec![]).err(),
            vault.edit(env, entry(), vec![name("x")]).err(),
            vault.choose_version(env, entry(), field, stamp).err(),
            vault.clear_history(env, entry(), field).err(),
            vault.trash(env, entry()).err(),
            vault.restore(env, entry()).err(),
            vault.erase(env, entry()).err(),
            // Before the checks of the value.
            vault.rename_vault(env, &"x".repeat(1025)).err(),
            vault.rename_device(env, &"x".repeat(1025)).err(),
            vault
                .change_password(
                    env,
                    Approval::for_tests(&vault),
                    "abc",
                    HashSetting::Standard,
                )
                .err(),
            vault
                .new_kit(env, Approval::for_tests(&vault), KitKind::Normal)
                .err(),
            vault.remove_device(env, B, None).err(),
        ];
        assert_eq!(errors, [Some(Error::ReadOnly); 20]);
        assert_eq!(snapshot(&vault), before);
    }

    // The upload mark when opening (section 7 of merging, "The saved vault").

    fn upload(sequence: u64) -> Upload {
        Upload {
            sequence,
            short_fingerprint: [7; 8],
            tick: sequence,
        }
    }

    /// The upload of a file as notes 1 have it. `tick` is in the notes of that
    /// file, even if the clock is raised above it.
    #[test]
    fn mark_of_the_saved_file_goes_into_the_notes() {
        let (mut shared, mut notes) = decode_body(&hex(BODY), 1, place().1).unwrap();
        notes.uploads = vec![upload(2), upload(3)];
        notes.uploaded = Some((3, [9; 32]));
        notes.last_tick = 40;
        shared
            .erased
            .insert(EntryId([1; 16]), seen(&[at(B, T + 50)]));
        let body = encode_body(&shared, &notes, place().1).unwrap();
        let file = file(1, 5, example_slots(), &body);
        let this = Upload {
            sequence: 5,
            short_fingerprint: *fingerprint(&file).first_chunk().unwrap(),
            tick: 40,
        };
        let digest = content_digest(&shared, &example_slots()).unwrap();

        for (mark, uploads, uploaded) in [
            (UploadMark::None, vec![upload(2), upload(3)], (3, [9; 32])),
            (
                UploadMark::Started,
                vec![upload(2), upload(3), this],
                (3, [9; 32]),
            ),
            (
                UploadMark::Finished,
                vec![upload(2), upload(3), this],
                (5, digest),
            ),
        ] {
            let saved = marked(file.clone(), mark);
            let env = &Machine::at(NOW);
            let vault = open(env, &saved).unwrap();
            assert_eq!(vault.notes.uploads, uploads, "{mark:?}");
            assert_eq!(vault.notes.uploaded, Some(uploaded), "{mark:?}");
            assert_eq!(vault.notes.last_tick, T + 50);
            // The mark is saved already.
            assert!(!vault.needs_saving(), "{mark:?}");
            let need = vault.needs_upload(env).unwrap();
            assert_eq!(need == UploadNeed::No, mark == UploadMark::Finished);

            // A mark that is about another file counts as none. The rest of the state is
            // about the device.
            let last_finished = Some(FinishedUpload {
                content_digest: [1; 32],
                at_ms: 5,
                repeats: 3,
            });
            let state = SavedState {
                mark,
                last_finished,
                ..marked(b"another file".to_vec(), mark).state
            };
            for removed in [false, true] {
                let state = SavedState { removed, ..state };
                let file = file.clone();
                let mut vault = open(env, &Saved { file, state }).unwrap();
                assert_eq!(vault.notes.uploads, [upload(2), upload(3)], "{mark:?}");
                assert_eq!(vault.notes.uploaded, Some((3, [9; 32])), "{mark:?}");
                assert_eq!(vault.is_removed(), removed);
                let next = vault.save(&mut Machine::at(NOW)).unwrap().state;
                assert_eq!((next.removed, next.last_finished), (removed, last_finished));
            }
        }
    }

    #[test]
    fn notes_keep_the_last_1000_uploads() {
        let (shared, mut notes) = decode_body(&hex(BODY), 1, place().1).unwrap();
        notes.uploads = (1..=1000).map(upload).collect();
        let body = encode_body(&shared, &notes, place().1).unwrap();
        let saved = marked(file(1, 1001, example_slots(), &body), UploadMark::Started);
        let mut vault = open(&Machine::at(NOW), &saved).unwrap();
        let sequences = vault.notes.uploads.iter().map(|upload| upload.sequence);
        assert!(sequences.eq(2..=1001));
        assert!(vault.save(&mut Machine::at(NOW)).is_ok());
    }

    // Raising the clock.

    /// One tick far above all others, in each place where the format has one.
    #[test]
    fn every_tick_in_a_file_raises_the_clock() {
        let high = at(B, 1000);
        let single = |stamp| Field::Single(stamp, text("x"));
        let history = |cleared: &[_], stamp, seen_list: &[_]| {
            let version = Version {
                value: text("x"),
                seen: seen(seen_list),
            };
            Field::History(History {
                cleared: seen(cleared),
                versions: [(stamp, version)].into(),
            })
        };
        let items = |stamp| Field::Items([(ItemKey(text("k")), (stamp, Value::Null))].into());
        let (low, no) = (at(A, 5), &[][..]);
        let fields = [
            single(high),
            history(no, high, no),
            history(&[at(A, 1), high], low, no),
            history(no, low, &[low, high, at(C, 1)]),
            items(high),
        ];
        let mut cases: Vec<(&str, Shared)> = vec![];
        for field in fields {
            // As a known field and an unknown one, it makes no difference.
            let record: Record = [(1, single(low)), (99, field)].into();
            let settings = Shared {
                settings: record.clone(),
                ..Shared::default()
            };
            let devices = Shared {
                devices: [(vec![1; 8], Record::new()), (vec![2; 8], record.clone())].into(),
                ..Shared::default()
            };
            let unknown = Shared {
                unknown: [(20, [(vec![1], record.clone())].into())].into(),
                ..Shared::default()
            };
            let entry = Entry {
                kind: 9,
                included: seen(&[low]),
                fields: record,
                trash: None,
            };
            let entries = Shared {
                entries: [(EntryId([1; 16]), entry)].into(),
                ..Shared::default()
            };
            cases.extend([
                ("settings", settings),
                ("devices", devices),
                ("unknown", unknown),
                ("entries", entries),
            ]);
        }
        let entry = |included: &[_], trash: Option<&[_]>| Shared {
            entries: [(
                EntryId([1; 16]),
                Entry {
                    kind: 1,
                    included: seen(included),
                    fields: Record::new(),
                    trash: trash.map(|list| (u64::MAX, seen(list))),
                },
            )]
            .into(),
            ..Shared::default()
        };
        cases.push(("included", entry(&[low, high], None)));
        cases.push(("trash", entry(&[low], Some(&[high, at(C, 1)]))));
        cases.push((
            "erased",
            Shared {
                erased: [
                    (EntryId([1; 16]), seen(&[low, high])),
                    (EntryId([2; 16]), seen(&[low])),
                ]
                .into(),
                ..Shared::default()
            },
        ));
        for (case, (place, shared)) in cases.iter().enumerate() {
            let tick = greatest_tick(&Notes::default(), shared, &Slots::default());
            assert_eq!(tick, 1000, "case {case}, {place}");
        }

        let notes = Notes {
            last_tick: 1000,
            ..Notes::default()
        };
        let none = Shared::default();
        assert_eq!(greatest_tick(&notes, &none, &Slots::default()), 1000);
        assert_eq!(
            greatest_tick(&Notes::default(), &none, &example_slots()),
            T + 2
        );
    }

    /// Ticks that say nothing about the edits in the file.
    #[test]
    fn uploads_and_old_vaults_do_not_raise_the_clock() {
        let file = Upload {
            tick: 1000,
            ..upload(1)
        };
        let known = Known {
            sequence: 1,
            short_fingerprint: [1; 8],
            latest_date: 1000,
            recent: vec![file],
        };
        let notes = Notes {
            uploads: vec![file],
            known: [(B, vec![known])].into(),
            last_tick: 3,
            ..Notes::default()
        };
        let key = Value::Array(vec![
            Value::Bytes(vec![1; 16]),
            Value::Bytes(vec![1; 8]),
            Value::Uint(1000),
        ]);
        let old = Field::Items([(ItemKey(key), (at(A, 2), Value::Bool(true)))].into());
        let mark = Field::Mark(Value::Array(vec![Value::Uint(1000)]));
        let shared = Shared {
            settings: [(4, old), (99, mark)].into(),
            ..Shared::default()
        };
        assert_eq!(greatest_tick(&notes, &shared, &Slots::default()), 3);
        assert_eq!(
            greatest_tick(&Notes::default(), &shared, &Slots::default()),
            2
        );
    }

    /// An unknown slot and an unknown collection decide too, and the next edit
    /// goes above them.
    #[test]
    fn edits_after_opening_are_above_everything_in_the_file() {
        let (mut shared, notes) = decode_body(&hex(BODY), 1, place().1).unwrap();
        let record: Record = [(1, Field::Single(at(B, T + 70), Value::Null))].into();
        shared.unknown.insert(16, [(vec![], record)].into());
        let body = encode_body(&shared, &notes, place().1).unwrap();
        for (tick, last) in [(T + 90, T + 90), (T + 50, T + 70)] {
            let (slots, _) = with_unknown_slot(9, tick, 0);
            let saved = saved(file(1, 1, slots, &body));
            // The clock is far behind.
            let env = &Machine::at(5);
            let mut vault = open(env, &saved).unwrap();
            assert_eq!(vault.notes.last_tick, last);
            vault.edit(env, entry(), vec![name("new")]).unwrap();
            let fields = &vault.shared.entries[&entry()].fields;
            assert_eq!(single(fields, 1), (last + 1, text("new")));
        }
    }

    // Dates and the clock.

    /// The date alone needs no new file.
    #[test]
    fn opening_on_another_day_changes_nothing() {
        let env = &mut Machine::at(NOW);
        let (mut vault, _) = Vault::create(env, &NEW, FINE).unwrap();
        let saved = vault.save(env).unwrap();
        for (now, report, latest) in [
            (NOW + DAY, FINE, NOW + DAY),
            (NOW + 40 * DAY, FINE, NOW + 40 * DAY),
            // A clock that was set back.
            (NOW - DAY, FINE, NOW),
            (NOW + DAY, JUMPED, NOW),
        ] {
            let env = &Machine::at(now);
            let place = (vault.id, vault.device);
            let opened = Vault::unlock(env, &saved, place, Credential::Key(&vault.key), report);
            let opened = opened.unwrap();
            assert_eq!(opened.notes.latest_date, latest);
            assert!(!opened.needs_saving(), "{now}");
        }
    }

    /// The example's contents, as if files of other devices with these latest
    /// dates were merged.
    fn with_dates(dates: &[u64]) -> Vec<u8> {
        let (shared, mut notes) = decode_body(&hex(BODY), 1, place().1).unwrap();
        let known = |(date, number): (&u64, u8)| {
            let known = Known {
                sequence: 1,
                short_fingerprint: [number; 8],
                latest_date: *date,
                recent: vec![],
            };
            (DeviceId([number; 8]), vec![known])
        };
        notes.known = dates.iter().zip(1..).map(known).collect();
        let body = encode_body(&shared, &notes, place().1).unwrap();
        file(1, 1, example_slots(), &body)
    }

    #[test]
    fn clock_is_compared_with_the_dates_of_other_devices() {
        let saved = saved(with_dates(&[NOW + DAY, 5, NOW + 3 * DAY]));
        let env = &Machine::at(NOW + 2 * DAY);
        let mut vault = open(env, &saved).unwrap();
        assert_eq!(vault.clock(), ClockCheck::Fine);

        let env = &Machine::at(NOW + 2 * DAY - 1);
        vault = open(env, &saved).unwrap();
        assert_eq!(vault.clock(), ClockCheck::Wrong);
        // With storage time, the date that is far ahead of it no longer counts.
        let report = ClockReport {
            storage_ms: Some(env.now),
            jumped_ms: 0,
        };
        assert_eq!(vault.check_clock(env, report), ClockCheck::Fine);
        assert_eq!(vault.clock(), ClockCheck::Fine);
        assert_eq!(vault.check_clock(env, JUMPED), ClockCheck::Wrong);
    }

    /// The clock is far in the future, then right again: later edits still win
    /// over earlier ones.
    #[test]
    fn ticks_go_on_while_the_clock_looks_wrong() {
        let mut vault = example();
        let tick = |vault: &Vault| single(&vault.shared.entries[&entry()].fields, 1).0;
        let future = &Machine::at(NOW + 400 * DAY);
        vault.edit(future, entry(), vec![name("far")]).unwrap();
        let far = (NOW + 400 * DAY) * 65_536;
        assert_eq!(tick(&vault), far);

        let env = &Machine::at(NOW + DAY);
        assert_eq!(vault.check_clock(env, JUMPED), ClockCheck::Wrong);
        for more in 1..=2 {
            vault.edit(env, entry(), vec![name("later")]).unwrap();
            assert_eq!(tick(&vault), far + more);
        }
        assert_eq!(vault.notes.latest_date, NOW + 400 * DAY);

        // The clock of a wrong machine does not matter at all.
        let end = &Machine::at(u64::MAX);
        vault.edit(end, entry(), vec![name("last")]).unwrap();
        assert_eq!(tick(&vault), far + 3);
        assert_eq!(vault.notes.latest_date, NOW + 400 * DAY);
        vault.check_clock(end, FINE);
        let error = vault.edit(end, entry(), vec![name("no")]).err();
        assert_eq!(error, Some(Error::ClockExhausted));
    }

    // Sealing.

    #[test]
    fn every_file_has_the_next_sequence() {
        let env = &mut Machine::at(NOW);
        let mut vault = create(&NEW);
        let mut files = vec![];
        for sequence in 1..=3 {
            let saved = vault.save(env).unwrap();
            let (found, shared, notes) = read(&vault, &saved);
            assert_eq!(found, sequence);
            assert!(shared == vault.shared && notes == vault.notes);
            assert_eq!(read_header(&saved.file).unwrap().slots, vault.slots);
            files.push(saved.file);
        }
        // Never the same salt or nonce.
        assert_ne!(files[0][41..73], files[1][41..73]);
        assert_ne!(files[0][73..97], files[1][73..97]);

        let last = open(env, &saved(file(1, u64::MAX, example_slots(), &hex(BODY))));
        let mut last = last.unwrap();
        let before = snapshot(&last);
        assert_eq!(last.save(env).err(), Some(Error::ClockExhausted));
        assert_eq!(snapshot(&last), before);
    }

    #[test]
    fn sealing_notes_the_date_unless_the_clock_looks_wrong() {
        let env = &mut Machine::at(NOW + 500);
        let mut vault = example();
        let saved = vault.save(env).unwrap();
        assert_eq!(read(&vault, &saved).2.latest_date, NOW + 500);
        env.now += 500;
        vault.check_clock(env, JUMPED);
        let saved = vault.save(env).unwrap();
        assert_eq!(read(&vault, &saved).2.latest_date, NOW + 500);
    }

    /// The vectors have the same for files that this version reads in full.
    #[test]
    fn file_for_a_later_version_can_hold_something_unknown() {
        assert!(!example().has_unknown_outside_entries());
        let saved = saved(file(2, 1, example_slots(), &hex(BODY)));
        let vault = open(&Machine::at(NOW), &saved).unwrap();
        assert!(vault.has_unknown_outside_entries());
        assert!(vault.as_copy().has_unknown_outside_entries());
    }

    #[test]
    fn sealing_keeps_what_was_saved_beside_the_file() {
        let file = file(1, 1, example_slots(), &hex(BODY));
        let state = SavedState {
            file: fingerprint(&file),
            mark: UploadMark::Finished,
            removed: true,
            last_finished: Some(FinishedUpload {
                content_digest: [1; 32],
                at_ms: 5,
                repeats: 3,
            }),
        };
        let env = &mut Machine::at(NOW);
        let mut vault = open(env, &Saved { file, state }).unwrap();
        let next = vault.save(env).unwrap();
        let expected = SavedState {
            file: fingerprint(&next.file),
            mark: UploadMark::None,
            ..state
        };
        assert_eq!(next.state, expected);
    }

    #[test]
    fn failed_seal_changes_nothing() {
        let mut vault = example();
        vault
            .edit(&Machine::at(NOW), entry(), vec![name("new")])
            .unwrap();
        vault.notes.uploaded = Some((1, [1; 32]));
        let before = snapshot(&vault);
        for fills in 0..2 {
            let mut env = Machine::at(NOW + DAY);
            env.fills = fills;
            assert_eq!(vault.save(&mut env).err(), Some(Error::RandomFailed));
            assert_eq!(snapshot(&vault), before);
        }

        // Two unknown slots that no single file could have together.
        let [one, other] = [8, 9].map(|kind| with_unknown_slot(kind, 5, 200_000).0);
        vault.slots = one.merge(&other);
        let before = snapshot(&vault);
        let env = &mut Machine::at(NOW + DAY);
        assert_eq!(vault.save(env).err(), Some(Error::TooLarge));
        assert_eq!(snapshot(&vault), before);
        assert!(vault.notes.uploaded.is_some());
    }

    /// All ticks and dates of one operation come from one reading.
    #[test]
    fn every_operation_reads_the_clock_once() {
        let env = &mut Machine::at(NOW);
        let new = NewVault {
            kit: Some(KitKind::Normal),
            ..NEW
        };
        let (mut vault, _) = Vault::create(env, &new, FINE).unwrap();
        let mut last = 0;
        let mut once = |env: &Machine, what: &str| {
            assert_eq!(env.reads.get() - last, 1, "{what}");
            last = env.reads.get();
        };
        once(env, "create");
        let edits = vec![name("a"), Edit::Password("b".to_owned().into())];
        let id = vault.add_entry(env, EntryType::Password, edits).unwrap();
        once(env, "add_entry");
        vault
            .new_kit(env, Approval::for_tests(&vault), KitKind::Strict)
            .unwrap();
        once(env, "new_kit");
        vault.trash(env, id).unwrap();
        once(env, "trash");
        let saved = vault.save(env).unwrap();
        once(env, "seal");
        let place = (vault.id, vault.device);
        Vault::unlock(env, &saved, place, Credential::Key(&vault.key), FINE).unwrap();
        once(env, "unlock");
    }

    #[test]
    fn last_tick_is_not_passed() {
        let (shared, mut notes) = decode_body(&hex(BODY), 1, place().1).unwrap();
        notes.last_tick = MAX_TICK - 1;
        let body = encode_body(&shared, &notes, place().1).unwrap();
        let env = &mut Machine::at(NOW);
        let mut vault = open(env, &saved(file(1, 1, example_slots(), &body))).unwrap();

        // The second value has no tick, so the first one gives its tick back.
        let before = snapshot(&vault);
        let edits = vec![name("a"), Edit::Notes("b".to_owned().into())];
        let two = vault.add_entry(env, EntryType::Token, edits);
        assert_eq!(two.err(), Some(Error::ClockExhausted));
        let kit = vault.new_kit(env, Approval::for_tests(&vault), KitKind::Normal);
        assert_eq!(kit.err(), Some(Error::ClockExhausted));
        assert_eq!(snapshot(&vault), before);

        vault.edit(env, entry(), vec![name("one")]).unwrap();
        assert_eq!(vault.notes.last_tick, MAX_TICK);
        assert!(vault.save(env).is_ok());
        let none = vault.edit(env, entry(), vec![name("two")]);
        assert_eq!(none.err(), Some(Error::ClockExhausted));
    }

    #[test]
    fn debug_shows_no_secrets() {
        let mut vault = example();
        vault.notes.unknown = BTreeMap::from([(16, text("note-1"))]);
        let shown = format!("{vault:?}");
        let secret = format!("{:?}", up(0x40, 16));
        let key = format!("{:?}", up(0x20, 32));
        for hidden in ["Home", "Laptop", "Example", "7K3Q", "note-1", &secret, &key] {
            assert!(!shown.contains(hidden), "{hidden}");
        }
        // Not empty either.
        assert!(shown.contains("Vault") && shown.contains("last_tick"));
        vault.lock();
    }

    /// Unknown slots stay as they are when other slots change.
    #[test]
    fn unknown_slots_are_written_again() {
        let (slots, unknown) = with_unknown_slot(9, 5, 3);
        let env = &mut Machine::at(NOW);
        let mut vault = open(env, &saved(file(1, 1, slots, &hex(BODY)))).unwrap();
        vault
            .new_kit(env, Approval::for_tests(&vault), KitKind::Strict)
            .unwrap();
        vault
            .change_password(
                env,
                Approval::for_tests(&vault),
                "new password",
                HashSetting::LowMemory,
            )
            .unwrap();
        let sealed = vault.save(env).unwrap().file;
        let bytes = read_header(&sealed).unwrap().slots.to_bytes();
        assert_eq!(bytes.len(), 222 + 37 + unknown.len());
        assert!(bytes.ends_with(&unknown));
    }
}
