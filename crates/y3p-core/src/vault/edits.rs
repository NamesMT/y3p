//! Changes that the user makes in an open vault (section 6 of merging). Each
//! reads the clock once, and changes nothing if it fails.

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::{Approval, DEVICE_NAME, KITS, Ticks, VAULT_NAME, Vault, name_value};
use crate::cbor::Value;
use crate::crypto::{HashSetting, LockKey, MasterPassword, RecoveryCode, VaultKey};
use crate::slots::{Keys, password_keys, recovery_keys};
use crate::{
    Code, Edit, EntryId, EntrySummary, EntryType, Env, Error, Field, HistoryField, ItemKey,
    KeysToWrap, Kit, NextStamp, RevealedVersion, Shared, Slot, Slots, Stamp, random_symbols,
};

/// The two kinds of recovery kits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KitKind {
    /// Opens the vault alone.
    Normal,
    /// Opens the vault together with the master password.
    Strict,
}

/// A recovery kit to print. The vault does not keep the key in a normal one.
#[derive(Debug)]
pub struct NewKit {
    /// 4 symbols by which people tell kits apart.
    pub id: Zeroizing<String>,
    pub kit: Kit,
}

/// What the vault knows about the kit that works now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KitInfo {
    pub id: Zeroizing<String>,
    pub kind: KitKind,
    pub created_ms: u64,
}

impl Vault {
    /// Adds an entry with these values, and gives its new id. See
    /// [`Shared::add_entry`]. Takes 16 random bytes.
    pub fn add_entry(
        &mut self,
        env: &mut dyn Env,
        kind: EntryType,
        edits: Vec<Edit>,
    ) -> Result<EntryId, Error> {
        self.check_writable()?;
        let id = EntryId::random(env)?;
        self.change(env.now_ms(), |shared, next| {
            shared.add_entry(id, kind, next, edits)
        })?;
        Ok(id)
    }

    /// All of these values in one change. See [`Shared::edit`].
    pub fn edit(&mut self, env: &dyn Env, id: EntryId, edits: Vec<Edit>) -> Result<(), Error> {
        self.change(env.now_ms(), |shared, next| shared.edit(id, next, edits))
    }

    /// See [`Shared::choose_version`].
    pub fn choose_version(
        &mut self,
        env: &dyn Env,
        id: EntryId,
        field: HistoryField,
        pick: Stamp,
    ) -> Result<(), Error> {
        self.change(env.now_ms(), |shared, next| {
            shared.choose_version(id, next, field, pick)
        })
    }

    /// See [`Shared::clear_history`].
    pub fn clear_history(
        &mut self,
        env: &dyn Env,
        id: EntryId,
        field: HistoryField,
    ) -> Result<(), Error> {
        let (last_tick, changes) = (self.notes.last_tick, self.changes);
        self.change(env.now_ms(), |shared, next| {
            shared.clear_history(id, next, field)
        })?;
        // Without a tick there was nothing to clear.
        if self.notes.last_tick == last_tick {
            self.changes = changes;
        }
        Ok(())
    }

    /// Puts an entry in the trash. Its date is never before one that this device
    /// has seen, or before the time of the storage at the last check of the clock. So with
    /// a slow clock it is too early only if none of these is recent.
    pub fn trash(&mut self, env: &dyn Env, id: EntryId) -> Result<(), Error> {
        let now_ms = env.now_ms();
        let others = self.notes.others_dates().into_iter();
        let known = others.chain(self.storage_ms);
        let date = known.fold(now_ms.max(self.notes.latest_date), u64::max);
        self.change(now_ms, |shared, _| shared.trash(id, date))
    }

    /// Takes an entry out of the trash.
    pub fn restore(&mut self, env: &dyn Env, id: EntryId) -> Result<(), Error> {
        self.change(env.now_ms(), |shared, next| shared.restore(id, next))
    }

    /// Erases an entry that is in the trash, because the user wants it.
    pub fn erase(&mut self, env: &dyn Env, id: EntryId) -> Result<(), Error> {
        self.change(env.now_ms(), |shared, _| shared.erase(id))
    }

    /// All entries. See [`Shared::list`].
    pub fn list(&self) -> Vec<EntrySummary> {
        self.shared.list()
    }

    /// The versions of a secret field. See [`Shared::reveal`].
    pub fn reveal(&self, id: EntryId, field: HistoryField) -> Result<Vec<RevealedVersion>, Error> {
        self.shared.reveal(id, field)
    }

    /// The one-time code of an entry now. See [`Shared::code`].
    pub fn code(&self, env: &dyn Env, id: EntryId) -> Result<Code, Error> {
        self.shared.code(id, env.now_ms())
    }

    /// At most 1 KiB, otherwise `TooLarge`.
    pub fn rename_vault(&mut self, env: &dyn Env, name: &str) -> Result<(), Error> {
        self.check_writable()?;
        let name = name_value(name)?;
        let mut ticks = self.ticks(env.now_ms());
        let field = Field::Single(ticks.next_stamp()?, name);
        self.shared.settings.insert(VAULT_NAME, field);
        self.changed(&ticks);
        Ok(())
    }

    /// Renames this device. At most 1 KiB, otherwise `TooLarge`.
    pub fn rename_device(&mut self, env: &dyn Env, name: &str) -> Result<(), Error> {
        self.check_writable()?;
        let name = name_value(name)?;
        let mut ticks = self.ticks(env.now_ms());
        let field = Field::Single(ticks.next_stamp()?, name);
        let record = self.shared.devices.entry(self.device.0.to_vec());
        record.or_default().insert(DEVICE_NAME, field);
        self.changed(&ticks);
        Ok(())
    }

    /// Changes the master password. The secret key and the vault key stay. Needs an [`Approval`].
    ///
    /// Runs Argon2id twice: the new password must open the vault before it
    /// replaces the old one.
    ///
    /// Takes random bytes in this order: hash salt (16), slot salt (32),
    /// nonce (24).
    pub fn change_password(
        &mut self,
        env: &mut dyn Env,
        approval: Approval,
        password: &str,
        setting: HashSetting,
    ) -> Result<(), Error> {
        let lock = approval.check(self)?;
        self.check_writable()?;
        let password = MasterPassword::new(password)?;
        let mut ticks = self.ticks(env.now_ms());
        let stamp = ticks.next_stamp()?;
        self.slots = self.with_password(env, stamp, &password, setting, &lock)?;
        self.changed(&ticks);
        Ok(())
    }

    /// Makes a new recovery kit. The normal kit before it stops working. A strict
    /// kit holds the secret key, which stays the same. Needs an [`Approval`].
    ///
    /// The client shows the kit only after it has confirmed that the vault is saved:
    /// before that, the kit opens nothing and the one before it still works. If the user
    /// did not confirm having it, the client makes a new one.
    ///
    /// A strict one works only with the master password. So `NeedsNewerVersion` if only a later
    /// version can open the vault with that, and `WrongCredential` if the approval came from
    /// anything else, such as the normal kit that it replaces: who has forgotten the password would
    /// lose the vault.
    ///
    /// A normal kit takes random bytes in this order: recovery code (16), slot
    /// salt (32), nonce (24), kit id (4). A strict one takes only the kit id.
    pub fn new_kit(
        &mut self,
        env: &mut dyn Env,
        approval: Approval,
        kind: KitKind,
    ) -> Result<NewKit, Error> {
        let by_password = approval.is_by_password();
        let lock = approval.check(self)?;
        self.check_writable()?;
        if kind == KitKind::Strict {
            if self.slots.needs_newer_for_password() {
                return Err(Error::NeedsNewerVersion);
            }
            if !by_password {
                return Err(Error::WrongCredential);
            }
        }
        let mut ticks = self.ticks(env.now_ms());
        let kit = self.replace_kit(env, &mut ticks, kind, &lock)?;
        self.changed(&ticks);
        Ok(kit)
    }

    /// The kit that belongs to the recovery slot, or `None` if there is no kit.
    pub fn kit(&self) -> Option<KitInfo> {
        let slot = self.slots.recovery()?;
        let Some(Field::Items(kits)) = self.shared.settings.get(&KITS) else {
            return None;
        };
        let (_, value) = kits.get(&kit_key(slot))?;
        let Value::Array(parts) = value else {
            return None;
        };
        match &parts[..] {
            [Value::Text(id), Value::Uint(kind), Value::Uint(created_ms)] => Some(KitInfo {
                id: id.clone().into(),
                kind: match kind {
                    1 => KitKind::Normal,
                    2 => KitKind::Strict,
                    _ => return None,
                },
                created_ms: *created_ms,
            }),
            _ => None,
        }
    }

    /// Changes the entries, and keeps the ticks only if that works.
    pub(super) fn change(
        &mut self,
        now_ms: u64,
        change: impl FnOnce(&mut Shared, &mut NextStamp<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.check_writable()?;
        let mut ticks = self.ticks(now_ms);
        change(&mut self.shared, &mut || ticks.next_stamp())?;
        self.changed(&ticks);
        Ok(())
    }

    /// The slots with a new password slot, which was opened once with this
    /// password: sealing does not try that, and a slot with a wrong key would lock
    /// the user out.
    pub(super) fn with_password(
        &self,
        env: &mut dyn Env,
        stamp: Stamp,
        password: &MasterPassword,
        setting: HashSetting,
        lock: &LockKey,
    ) -> Result<Slots, Error> {
        let keys = KeysToWrap {
            vault: &self.key,
            lock,
        };
        let secret = self.secret();
        let mut slots = self.slots.clone();
        slots.set_password(env, self.id, stamp, password, &secret, keys, setting)?;
        let slot = slots.password().ok_or(Error::Damaged)?;
        self.check_keys(&password_keys(self.id, slot, password, &secret)?, lock)?;
        Ok(slots)
    }

    /// Makes a new recovery slot, opens it once if it is not empty, and adds the
    /// item for the kit. Changes nothing if it fails, except the ticks.
    pub(super) fn replace_kit(
        &mut self,
        env: &mut dyn Env,
        ticks: &mut Ticks,
        kind: KitKind,
        lock: &LockKey,
    ) -> Result<NewKit, Error> {
        let kit = match kind {
            KitKind::Normal => Kit::Normal(RecoveryCode::random(env)?),
            KitKind::Strict => Kit::Strict(self.secret()),
        };
        let code = match &kit {
            Kit::Normal(code) => Some(code),
            Kit::Strict(_) => None,
        };
        let mut slots = self.slots.clone();
        let keys = KeysToWrap {
            vault: &self.key,
            lock,
        };
        slots.set_recovery(env, self.id, ticks.next_stamp()?, code, keys)?;
        let slot = slots.recovery().ok_or(Error::Damaged)?;
        if let Some(code) = code {
            self.check_keys(&recovery_keys(self.id, slot, code)?, lock)?;
        }

        let id = random_symbols::<4>(env)?;
        let value = Value::Array(vec![
            Value::Text(id.to_string()),
            Value::Uint(match kind {
                KitKind::Normal => 1,
                KitKind::Strict => 2,
            }),
            Value::Uint(ticks.now_ms),
        ]);
        let item = (kit_key(slot), (ticks.next_stamp()?, value));
        let kits = self.shared.settings.entry(KITS);
        // A vault never holds another kind here.
        if let Field::Items(kits) = kits.or_insert_with(|| Field::Items([].into())) {
            kits.extend([item]);
        }
        self.slots = slots;
        Ok(NewKit { id, kit })
    }

    /// Whether a new slot gives what was put into it.
    fn check_keys(&self, keys: &Keys, lock: &LockKey) -> Result<(), Error> {
        if keys.lock.as_bytes() != lock.as_bytes() {
            return Err(Error::Damaged);
        }
        self.check_key(&keys.vault)
    }

    pub(super) fn check_key(&self, key: &VaultKey) -> Result<(), Error> {
        if key.as_bytes() == self.key.as_bytes() {
            Ok(())
        } else {
            Err(Error::Damaged)
        }
    }
}

/// The key of the item for the kit that belongs to a recovery slot.
fn kit_key(slot: &Slot) -> ItemKey {
    ItemKey(Value::Bytes(Sha256::digest(&slot.contents).to_vec()))
}

#[cfg(test)]
mod tests {
    use super::{KitInfo, KitKind};
    use crate::cbor::Value;
    use crate::crypto::{HashSetting, MasterPassword, RecoveryCode, SecretKey};
    use crate::test_tools::argon2id_runs;
    use crate::testing::{B, BODY, C, at, example_slots, hex, seen, with_lock};
    use crate::vault::testing::{
        DAY, Machine, NOW, Other, PASSWORD, T, World, code, entry, example, file, key, name, open,
        place, saved, secret, single, snapshot, text,
    };
    use crate::{
        Approval, ClockCheck, ClockReport, Credential, DeviceId, Edit, EntryId, EntryType, Error,
        Field, HistoryField, Kit, Known, NewVault, Vault, decode_body, encode_body,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const JUMPED: ClockReport = ClockReport {
        storage_ms: None,
        jumped_ms: u64::MAX,
    };
    /// Storage does not tell its time.
    const NO_TIME: ClockReport = ClockReport {
        storage_ms: None,
        jumped_ms: 0,
    };

    /// Storage tells its time.
    const fn storage(ms: u64) -> ClockReport {
        ClockReport {
            storage_ms: Some(ms),
            jumped_ms: 0,
        }
    }

    fn password(text: &str) -> Edit {
        Edit::Password(text.to_owned().into())
    }

    /// Whether a credential opens the next file of this vault.
    fn unlock(vault: &mut Vault, credential: Credential<'_>) -> Result<(), Error> {
        let env = &mut Machine::at(NOW);
        let saved = vault.save(env).unwrap();
        Vault::unlock(env, &saved, place(), credential, ClockReport::default()).map(|_| ())
    }

    fn by_password<'a>(password: &'a str, secret: &'a SecretKey) -> Credential<'a> {
        Credential::Password { password, secret }
    }

    // Entries.

    /// Each edit gets the next tick of this device, by the clock.
    #[test]
    fn entries_are_edited_through_the_vault() {
        let env = &mut Machine::at(NOW + 1000);
        let mut vault = example();
        let edits = vec![name("Mail"), password("one")];
        let id = vault.add_entry(env, EntryType::Password, edits).unwrap();
        assert!(vault.needs_saving());
        let first = (NOW + 1000) * 65_536;
        let device = vault.device;
        assert_eq!(
            single(&vault.shared.entries[&id].fields, 1),
            (first, text("Mail"))
        );
        assert_eq!(
            vault.shared.entries[&id].included,
            seen(&[at(device, first + 1)])
        );
        assert_eq!(vault.notes.last_tick, first + 1);
        assert_eq!(vault.notes.latest_date, NOW + 1000);

        vault.edit(env, id, vec![password("two")]).unwrap();
        let field = HistoryField::Password;
        vault
            .choose_version(env, id, field, at(device, first + 1))
            .unwrap();
        let shown = vault.reveal(id, field).unwrap();
        let shown: Vec<_> = shown
            .iter()
            .map(|version| (version.stamp.tick - first, version.value.as_str()))
            .collect();
        assert_eq!(shown, [(3, "one"), (2, "two"), (1, "one")]);
        vault.clear_history(env, id, field).unwrap();
        assert_eq!(vault.reveal(id, field).unwrap().len(), 1);
        assert_eq!(vault.notes.last_tick, first + 4);

        vault.trash(env, id).unwrap();
        assert_eq!(vault.reveal(id, field).unwrap().len(), 1);
        vault.restore(env, id).unwrap();
        assert_eq!(vault.notes.last_tick, first + 5);
        vault.trash(env, id).unwrap();
        vault.erase(env, id).unwrap();
        assert_eq!(vault.list().len(), 1);
        assert_eq!(vault.shared.erased[&id], seen(&[at(device, first + 5)]));
        assert!(vault.save(env).is_ok());
    }

    /// One change, with a tick for each value.
    #[test]
    fn several_edits_are_one_change() {
        let env = &mut Machine::at(NOW + 1000);
        let mut vault = example();
        let edits = vec![Edit::IconHue(Some(5)), name("Post")];
        vault.edit(env, entry(), edits).unwrap();
        let first = (NOW + 1000) * 65_536;
        let fields = &vault.shared.entries[&entry()].fields;
        assert_eq!(single(fields, 1), (first, text("Post")));
        assert_eq!(single(fields, 4), (first + 1, Value::Uint(5)));
        assert_eq!(vault.notes.last_tick, first + 1);
        let summary = &vault.list()[0];
        assert_eq!(summary.last_change, Some((NOW + 1000, vault.device)));
    }

    #[test]
    fn code_is_the_one_of_the_clock() {
        // Both times in the example of section 6 of the codes, 30 seconds apart.
        let vault = example();
        let code = vault.code(&Machine::at(59_000), entry()).unwrap();
        assert_eq!(*code.code, "287082");
        assert_eq!((code.valid_seconds, code.period), (1, 30));
        let later = vault.code(&Machine::at(60_000), entry()).unwrap();
        assert_eq!(later.valid_seconds, 30);
        let none = vault.code(&Machine::at(0), EntryId([1; 16]));
        assert_eq!(none.err(), Some(Error::NotFound));
    }

    #[test]
    fn failed_edits_change_nothing() {
        let env = &mut Machine::at(NOW + DAY);
        let mut vault = example();
        let before = snapshot(&vault);
        let missing = EntryId([1; 16]);
        let field = HistoryField::Otp;
        let errors = [
            vault.edit(env, missing, vec![name("x")]).err(),
            vault.edit(env, entry(), vec![password("x")]).err(),
            vault
                .edit(env, entry(), vec![name(&"x".repeat(1025))])
                .err(),
            vault
                .edit(
                    env,
                    entry(),
                    vec![Edit::IconHue(None), name(&"x".repeat(1025))],
                )
                .err(),
            vault.edit(env, entry(), vec![]).err(),
            vault.choose_version(env, entry(), field, at(B, 1)).err(),
            vault.clear_history(env, missing, field).err(),
            vault.trash(env, missing).err(),
            vault.restore(env, entry()).err(),
            vault.erase(env, entry()).err(),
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
        ];
        let expected = [
            Error::NotFound,
            Error::NotAllowedForType,
            Error::TooLarge,
            Error::TooLarge,
            Error::InvalidValue,
            Error::NotFound,
            Error::NotFound,
            Error::NotFound,
            Error::NotAllowedForType,
            Error::NotAllowedForType,
            Error::TooLarge,
            Error::TooLarge,
            Error::PasswordTooShort,
        ];
        assert_eq!(errors, expected.map(Some));
        assert_eq!(snapshot(&vault), before);

        env.fills = 0;
        let new = vault.add_entry(env, EntryType::Code, vec![]);
        assert_eq!(new.err(), Some(Error::RandomFailed));
        assert_eq!(snapshot(&vault), before);
    }

    #[test]
    fn clearing_nothing_needs_no_saving() {
        let env = &Machine::at(NOW + DAY);
        let mut vault = example();
        let field = HistoryField::Notes;
        for (text, unsaved) in [("one", false), ("two", true)] {
            let edit = Edit::Notes(text.to_owned().into());
            vault.edit(env, entry(), vec![edit]).unwrap();
            let last_tick = vault.notes.last_tick;
            vault.pretend_saved();
            vault.clear_history(env, entry(), field).unwrap();
            assert_eq!(vault.needs_saving(), unsaved, "{text}");
            assert_eq!(vault.notes.last_tick, last_tick + u64::from(unsaved));
        }
        // It does not hide the change before it.
        vault.clear_history(env, entry(), field).unwrap();
        assert!(vault.needs_saving());
    }

    // The trash.

    /// The example's vault, which knows a file of another device with this latest
    /// date.
    fn with_date(date: u64) -> Vault {
        let mut vault = example();
        let known = |latest_date| Known {
            sequence: 1,
            short_fingerprint: [1; 8],
            latest_date,
            recent: vec![],
        };
        vault.notes.known = [(B, vec![known(3)]), (C, vec![known(date)])].into();
        vault
    }

    fn trash_date(vault: &Vault) -> u64 {
        vault.shared.entries[&entry()].trash.as_ref().unwrap().0
    }

    #[test]
    fn trash_date_is_the_greatest_that_the_device_knows() {
        for (now, noted, other, report, date) in [
            (NOW + 9, NOW, 0, NO_TIME, NOW + 9),
            (NOW + 9, NOW + 10, 0, NO_TIME, NOW + 10),
            (NOW + 9, NOW, NOW + 11, NO_TIME, NOW + 11),
            (5, NOW, 7, NO_TIME, NOW),
            (NOW + 9, NOW, 7, storage(NOW + 8), NOW + 9),
            (NOW + 9, NOW, 7, storage(NOW + 10), NOW + 10),
            (NOW + 9, NOW + 12, 7, storage(NOW + 10), NOW + 12),
            (5, 6, 7, storage(NOW), NOW),
            (5, 6, 7, storage(u64::MAX), u64::MAX),
        ] {
            for clock in [ClockCheck::Fine, ClockCheck::Wrong] {
                let mut vault = with_date(other);
                vault.notes.latest_date = noted;
                let env = &Machine::at(now);
                vault.check_clock(env, report);
                vault.clock = clock;
                vault.trash(env, entry()).unwrap();
                assert_eq!(trash_date(&vault), date);
            }
        }
    }

    /// Storage time is that of the last check. If that had none, an earlier one does not
    /// count.
    #[test]
    fn trash_date_uses_the_storage_time_of_the_last_check() {
        for (reports, date) in [
            ([storage(NOW), storage(NOW + 5)], NOW + 5),
            ([storage(NOW + 5), storage(NOW)], NOW),
            ([storage(NOW), NO_TIME], 8),
            ([NO_TIME, storage(NOW)], NOW),
        ] {
            let mut vault = with_date(7);
            vault.notes.latest_date = 6;
            let env = &Machine::at(8);
            for report in reports {
                vault.check_clock(env, report);
            }
            vault.trash(env, entry()).unwrap();
            assert_eq!(trash_date(&vault), date);
        }
        // Opening the vault is a check too.
        let mut vault = example();
        let saved = vault.save(&mut Machine::at(NOW)).unwrap();
        let (env, key) = (&Machine::at(8), key());
        let credential = Credential::Key(&key);
        let opened = Vault::unlock(env, &saved, place(), credential, storage(NOW + 3));
        let mut vault = opened.unwrap();
        vault.trash(env, entry()).unwrap();
        assert_eq!(trash_date(&vault), NOW + 3);
    }

    /// A user can erase at any time.
    #[test]
    fn erasing_by_hand_works_with_a_wrong_clock() {
        let mut vault = example();
        vault.trash(&Machine::at(NOW), entry()).unwrap();
        vault.pretend_saved();
        let env = &Machine::at(5);
        vault.check_clock(env, JUMPED);
        assert_eq!(vault.erase(env, entry()), Ok(()));
        assert!(vault.needs_saving());
        assert_eq!(vault.notes.latest_date, NOW);
    }

    /// Only the user erases it, however long it has been there.
    #[test]
    fn an_old_entry_stays_in_the_trash() {
        let mut vault = example();
        let env = &mut Machine::at(NOW + DAY);
        vault.trash(env, entry()).unwrap();
        let saved = vault.save(env).unwrap();
        env.now = NOW + 400 * DAY;
        let mut vault = open(env, &saved).unwrap();
        vault.check_clock(env, storage(env.now));
        let list = vault.list();
        assert_eq!((list[0].id, list[0].in_trash), (entry(), Some(NOW + DAY)));
        assert!(!vault.needs_saving());
        vault.erase(env, entry()).unwrap();
        assert!(vault.list().is_empty());
    }

    // Vault-wide edits.

    #[test]
    fn names_are_singles_with_their_own_tick() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let longest = "x".repeat(1024);
        vault.rename_vault(env, "Work").unwrap();
        assert!(vault.needs_saving());
        vault.rename_device(env, &longest).unwrap();
        let shared = &vault.shared;
        assert_eq!(single(&shared.settings, 1), (T + 9, text("Work")));
        let device = &shared.devices[&vault.device.0[..]];
        assert_eq!(single(device, 1), (T + 10, text(&longest)));
        // The other fields stay.
        assert_eq!(single(device, 2), (T + 5, Value::Uint(NOW)));
        assert_eq!(vault.notes.last_tick, T + 10);
        assert!(vault.save(env).is_ok());

        // A file can come without a record of its own device.
        vault.shared.devices.clear();
        vault.rename_device(env, "Phone").unwrap();
        let device = &vault.shared.devices[&vault.device.0[..]];
        assert_eq!(single(device, 1), (T + 11, text("Phone")));
        assert!(vault.save(env).is_ok());
    }

    #[test]
    fn new_password_replaces_the_old_one() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let (secret, code) = (secret(), code());
        let slot = |vault: &Vault| vault.slots.password().unwrap().clone();
        for (new, setting, tick) in [
            ("ｎｅｗ 1", HashSetting::LowMemory, T + 9),
            ("newer", HashSetting::Standard, T + 10),
        ] {
            let old = slot(&vault);
            let runs = argon2id_runs();
            vault
                .change_password(env, Approval::for_tests(&vault), new, setting)
                .unwrap();
            // One to make it, one to try it.
            assert_eq!(argon2id_runs() - runs, 2);
            assert!(vault.needs_saving());
            assert_eq!(slot(&vault).stamp, at(vault.device, tick));
            assert_eq!(slot(&vault).contents[0], setting.byte());
            assert_ne!(slot(&vault).contents[1..], old.contents[1..]);
            let opened = unlock(&mut vault, by_password(new, &secret));
            assert_eq!(opened, Ok(()));
            let refused = unlock(&mut vault, by_password(PASSWORD, &secret));
            assert_eq!(refused, Err(Error::WrongCredential));
        }
        // The kit still works, and nothing else changed.
        assert_eq!(unlock(&mut vault, Credential::Recovery(&code)), Ok(()));
        assert!(vault.shared == example().shared);
    }

    /// The key of an open vault is what an attacker has there. It must approve nothing.
    #[test]
    fn only_a_password_or_kit_approves() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let (secret, code, key) = (secret(), code(), key());
        let old = vault.save(env).unwrap().file;
        let right = by_password(PASSWORD, &secret);
        let recovery = Credential::Recovery(&code);
        let approve = |vault: &Vault, credential, file| vault.approve(credential, file).err();

        let wrong = Some(Error::WrongCredential);
        for file in [None, Some(&old[..])] {
            assert_eq!(approve(&vault, right, file), None);
            assert_eq!(approve(&vault, recovery, file), None);
            assert_eq!(approve(&vault, Credential::Key(&key), file), wrong);
            let other = by_password("horse-batterz", &secret);
            assert_eq!(approve(&vault, other, file), wrong);
        }

        // Another password and kit: the old ones count only with the file that they open.
        let approval = vault.approve(right, None).unwrap();
        let low = HashSetting::LowMemory;
        vault.change_password(env, approval, "newer", low).unwrap();
        let approval = vault.approve(by_password("newer", &secret), None).unwrap();
        vault.new_kit(env, approval, KitKind::Strict).unwrap();
        for credential in [right, recovery] {
            assert_eq!(approve(&vault, credential, None), wrong);
            assert_eq!(approve(&vault, credential, Some(&old)), None);
        }

        // Nothing of another vault.
        let clock = ClockReport::default();
        let new = NewVault {
            password: PASSWORD,
            setting: low,
            vault_name: "",
            device_name: "",
            kit: None,
        };
        let (mut other, _) = Vault::create(env, &new, clock).unwrap();
        assert_eq!(approve(&other, right, Some(&old)), Some(Error::WrongPlace));
        assert_eq!(approve(&other, right, None), wrong);
        let approval = vault.approve(right, Some(&old)).unwrap();
        let refused = other.new_kit(env, approval, KitKind::Normal).err();
        assert_eq!(refused, Some(Error::WrongPlace));
    }

    #[test]
    fn password_change_that_fails_keeps_the_old_one() {
        let mut vault = example();
        let before = snapshot(&vault);
        for fills in 0..3 {
            let mut env = Machine::at(NOW);
            env.fills = fills;
            let error = vault.change_password(
                &mut env,
                Approval::for_tests(&vault),
                "new password",
                HashSetting::LowMemory,
            );
            assert_eq!(error, Err(Error::RandomFailed));
            assert_eq!(snapshot(&vault), before);
        }
    }

    /// Whoever holds the vault key can write any genuine file. A secret key in it must not get
    /// into the next password slot: the one that this device keeps would not open that.
    #[test]
    fn secret_key_in_a_file_is_never_used() {
        let forged = Field::Single(at(B, T + 50), Value::Bytes(vec![7; 16]));
        // What this device has kept since its start.
        let stored = secret();
        for replaces_slots in [false, true] {
            let (mut world, mut vault) = World::new();
            let mut b = Other::new(B, 1);
            b.shared.settings.insert(2, forged.clone());
            if replaces_slots {
                let env = &mut Machine::at(NOW);
                let secret = SecretKey::from_bytes(&[7; 16]).unwrap();
                let (password, setting) = (MasterPassword::new("forged"), HashSetting::LowMemory);
                let (password, stamp, key) = (password.unwrap(), at(B, T + 51), key());
                b.slots
                    .set_password(
                        env,
                        place().0,
                        stamp,
                        &password,
                        &secret,
                        with_lock(&key),
                        setting,
                    )
                    .unwrap();
                let code = RecoveryCode::from_bytes(&[7; 16]).unwrap();
                b.slots
                    .set_recovery(env, place().0, stamp, Some(&code), with_lock(&key))
                    .unwrap();
            }
            world.stored.insert(B, b.file());
            let (reports, _) = world.round(&mut vault);
            assert_eq!(reports.len(), if replaces_slots { 2 } else { 0 });
            // Unknown fields are kept.
            assert_eq!(vault.shared.settings[&2], forged);

            let (env, setting) = (&mut world.env, HashSetting::LowMemory);
            vault
                .change_password(env, Approval::for_tests(&vault), "new password", setting)
                .unwrap();
            let kit = vault
                .new_kit(env, Approval::for_tests(&vault), KitKind::Strict)
                .unwrap()
                .kit;
            assert!(matches!(kit, Kit::Strict(key) if key.as_bytes() == stored.as_bytes()));
            let opened = unlock(&mut vault, by_password("new password", &stored));
            assert_eq!(opened, Ok(()), "{replaces_slots}");
        }
    }

    fn kits(vault: &Vault) -> usize {
        match &vault.shared.settings[&3] {
            Field::Items(kits) => kits.len(),
            other => panic!("another kind: {other:?}"),
        }
    }

    #[test]
    fn new_kit_replaces_the_one_before() {
        let env = &mut Machine::at(NOW + 5);
        let mut vault = example();
        let example_kit = KitInfo {
            id: "7K3Q".to_owned().into(),
            kind: KitKind::Normal,
            created_ms: NOW,
        };
        assert_eq!(vault.kit(), Some(example_kit));

        let new = vault
            .new_kit(env, Approval::for_tests(&vault), KitKind::Normal)
            .unwrap();
        assert!(vault.needs_saving());
        let Kit::Normal(new_code) = &new.kit else {
            panic!("a strict kit");
        };
        let first = (NOW + 5) * 65_536;
        let slot = vault.slots.recovery().unwrap();
        assert_eq!(slot.stamp, at(vault.device, first));
        assert_eq!(vault.notes.last_tick, first + 1);
        let info = KitInfo {
            id: new.id.clone(),
            kind: KitKind::Normal,
            created_ms: NOW + 5,
        };
        assert_eq!(vault.kit(), Some(info));
        assert_ne!(*new.id, "7K3Q");
        // The item of the old kit stays.
        assert_eq!(kits(&vault), 2);
        let opened = unlock(&mut vault, Credential::Recovery(new_code));
        assert_eq!(opened, Ok(()));
        let old = unlock(&mut vault, Credential::Recovery(&code()));
        assert_eq!(old, Err(Error::WrongCredential));

        // Two strict kits in a row have the same key, so they share an item.
        for _ in 0..2 {
            let strict = vault
                .new_kit(env, Approval::for_tests(&vault), KitKind::Strict)
                .unwrap();
            let Kit::Strict(key) = &strict.kit else {
                panic!("a normal kit");
            };
            assert_eq!(key.as_bytes(), secret().as_bytes());
            let info = vault.kit().unwrap();
            assert_eq!((info.kind, info.id), (KitKind::Strict, strict.id));
            assert_eq!(kits(&vault), 3);
        }
        let old = unlock(&mut vault, Credential::Recovery(new_code));
        assert_eq!(old, Err(Error::WrongCredential));
        let secret = secret();
        assert_eq!(unlock(&mut vault, by_password(PASSWORD, &secret)), Ok(()));
    }

    #[test]
    fn kit_that_fails_keeps_the_old_one() {
        let mut vault = example();
        let before = snapshot(&vault);
        for (kind, needed) in [(KitKind::Normal, 4), (KitKind::Strict, 1)] {
            for fills in 0..needed {
                let mut env = Machine::at(NOW);
                env.fills = fills;
                let error = vault
                    .new_kit(&mut env, Approval::for_tests(&vault), kind)
                    .err();
                assert_eq!(error, Some(Error::RandomFailed), "{kind:?}, {fills}");
                assert_eq!(snapshot(&vault), before);
            }
        }
    }

    /// The slot decides, not the date or the number of items.
    #[test]
    fn kit_is_the_one_of_the_recovery_slot() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        vault
            .new_kit(env, Approval::for_tests(&vault), KitKind::Normal)
            .unwrap();
        vault.slots = example_slots();
        assert_eq!(*vault.kit().unwrap().id, "7K3Q");

        // A removed item means no kit, and so does none at all.
        let Some(Field::Items(items)) = vault.shared.settings.get_mut(&3) else {
            panic!("no kits");
        };
        items
            .values_mut()
            .for_each(|(_, value)| *value = Value::Null);
        assert_eq!(vault.kit(), None);
        vault.shared.settings.remove(&3);
        assert_eq!(vault.kit(), None);
        // The first kit of such a vault.
        let new = vault
            .new_kit(env, Approval::for_tests(&vault), KitKind::Normal)
            .unwrap();
        assert_eq!(vault.kit().unwrap().id, new.id);
        assert!(vault.save(env).is_ok());
    }

    /// A password that came from a device with a faster clock is replaced all the
    /// same.
    #[test]
    fn new_slots_are_newer_than_the_ones_in_the_file() {
        let (shared, notes) = decode_body(&hex(BODY), 1, place().1).unwrap();
        let mut slots = example_slots();
        let later = at(DeviceId([0xff; 8]), T + 1_000_000);
        slots
            .set_recovery(
                &mut Machine::at(0),
                place().0,
                later,
                None,
                with_lock(example().key()),
            )
            .unwrap();
        let body = encode_body(&shared, &notes, place().1).unwrap();
        let env = &mut Machine::at(NOW);
        let mut vault = open(env, &saved(file(1, 1, slots, &body))).unwrap();
        let new = vault
            .new_kit(env, Approval::for_tests(&vault), KitKind::Normal)
            .unwrap();
        let Kit::Normal(code) = &new.kit else {
            panic!("a strict kit");
        };
        assert!(vault.slots.recovery().unwrap().stamp > later);
        assert_eq!(unlock(&mut vault, Credential::Recovery(code)), Ok(()));
        let other = RecoveryCode::from_bytes(&[7; 16]).unwrap();
        let refused = unlock(&mut vault, Credential::Recovery(&other));
        assert_eq!(refused, Err(Error::WrongCredential));
    }
}
