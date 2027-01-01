//! What people do with their devices, and how a run goes.

use std::collections::BTreeMap;
use std::rc::Rc;

use y3p_core::crypto::HashSetting;
use y3p_core::test_tools::test_snapshot;
use y3p_core::{
    Algorithm, ClockCheck, Difference, Edit, EntryId, EntrySummary, EntryType, Error, Here,
    HistoryField, Kit, KitKind, Lock, Locks, OtherCopy, OtpSettings, Pick, RevealedVersion,
    SitePasskey, SiteRecoveryCode, Vault, fingerprint,
};

use crate::client::{NOW, Sync};
use crate::locks::{Earlier, Key, is_copied_locked, is_locked};
use crate::profiles::{Action, Profile};
use crate::world::{At, DAY, Device, Disk, HOUR, Machine, Random, Tab, World, tag};

/// The passkey of a website. Beside it, field 257 says which one it is.
pub const PASSKEY: u64 = 17;
pub const PASSKEY_INFO: u64 = 257;

/// The recovery codes of a website. Field 258 says which were used.
pub const CODES: u64 = 18;

/// The histories, with the number of the field, and the only type that has it. A passkey is only
/// written into a password entry, and recovery codes not into a token, but both count for the lock
/// of every type.
pub const FIELDS: [(HistoryField, u64, Option<u64>); 6] = [
    (HistoryField::Notes, 5, None),
    (HistoryField::Otp, 6, Some(1)),
    (HistoryField::Password, 7, Some(2)),
    (HistoryField::Token, 8, Some(3)),
    (HistoryField::SitePasskey, PASSKEY, None),
    (HistoryField::SiteRecoveryCodes, CODES, None),
];

/// One whole run.
pub fn run(profile: &'static Profile, seed: u64) -> World {
    let mut world = World::new(profile, seed);
    world.start();
    for _ in 0..profile.steps {
        world.act();
    }
    world.settle();
    world.check_end();
    world
}

impl World {
    /// The first devices have the same entries, and everything is in storage.
    pub fn start(&mut self) {
        self.calm = true;
        let first = At { device: 0, tab: 0 };
        for _ in 0..self.profile.entries {
            self.add_entry(first);
        }
        self.save(first);
        self.sync(first, NOW);
        while self.devices.len() < self.profile.devices {
            let new = self.add_device(self.new_name());
            self.join(new, None);
            self.sync(new, NOW);
        }
        self.sync(first, NOW);
        for _ in 0..self.profile.copies {
            self.copy(first.device);
        }
        self.calm = false;
    }

    pub fn perform(&mut self, at: At, action: Action) -> Option<()> {
        // On a device that has no vault yet, there is nothing else to do.
        if self.tab(at).vault.is_none() && self.disk(at).is_none() {
            return self.join(at, None);
        }
        self.open(at)?;
        // Tabs can tell each other what they saved, but nothing depends on it.
        if self.random.percent(60) && !self.vault(at).needs_saving() {
            self.close(at);
            self.open(at)?;
        }
        self.check_clock(at);
        if self.vault(at).clock() == ClockCheck::Wrong {
            self.oracle.count("clock looks wrong");
        }
        if action.is_edit() && self.vault(at).is_removed() {
            return Some(());
        }
        match action {
            Action::Edit => {
                let id = self.pick(at, false)?;
                self.edit(at, id);
            }
            Action::AddEntry => {
                self.add_entry(at);
            }
            Action::Trash => {
                let id = self.pick(at, false)?;
                self.trash(at, id);
            }
            Action::TrashMany => {
                for _ in 0..11 {
                    let id = self.pick(at, false)?;
                    self.trash(at, id);
                }
            }
            Action::Restore => {
                let id = self.pick(at, true)?;
                let what = format!("restores {}", self.entry_name(id));
                self.change(at, what, |vault, env| vault.restore(env, id));
            }
            Action::Erase => {
                let id = match self.pick(at, true) {
                    Some(id) => id,
                    None => {
                        let id = self.pick(at, false)?;
                        self.trash(at, id);
                        id
                    }
                };
                self.erase(at, id);
            }
            Action::ClearHistory => {
                let (id, field, _) = self.pick_version(at)?;
                let what = format!("clears {field:?} of {}", self.entry_name(id));
                self.change(at, what, |vault, env| vault.clear_history(env, id, field));
            }
            Action::ChooseVersion => {
                let (id, field, version) = self.pick_version(at)?;
                self.choose(at, id, field, version.stamp);
            }
            Action::BringBack => {
                let copies = self.backups.iter().chain(&self.old_vaults);
                let copies = copies.map(|file| self.earlier(file));
                let ours = self.devices[at.device].copies.iter().cloned();
                let copies: Vec<_> = copies.chain(ours).collect();
                let copy = self.random.pick(&copies)?;
                self.bring_back_some(at, &copy, Self::pick_some);
            }
            Action::Rename => self.rename(at),
            Action::NewKit => self.new_kit(at),
            Action::NewPassword => {
                let password = format!("password {}", self.oracle.edits.len());
                let setting = HashSetting::LowMemory;
                let approval = self.approve(at, false);
                self.change(at, "has a new master password".to_owned(), |vault, env| {
                    vault.change_password(env, approval, &password, setting)
                });
                self.oracle.count("new master password");
                self.oracle.passwords.push(password);
                self.rewrite_copies(at);
            }
            Action::Sync | Action::Upload => {
                let how = Sync {
                    by_user: self.random.percent(30),
                    upload_only: action == Action::Upload,
                };
                return self.sync(at, how);
            }
            Action::ManyUploads => return self.upload_often(at),
            Action::Save => {}
            Action::LockEntry => {
                let id = self.pick(at, false)?;
                self.lock_entry(at, id);
            }
            Action::UnlockEntry => {
                let id = self.pick(at, false)?;
                self.unlock_entry(at, id);
            }
            Action::Forge => {
                let id = self.pick(at, false)?;
                // Only what is saved.
                if self.vault(at).needs_saving() {
                    return Some(());
                }
                self.forge_something(at, id)?;
            }
            Action::KeepCopy => return self.keep_copy(at),
            Action::Close => {
                self.say(at.device, format!("closes tab {}", at.tab + 1));
                self.close(at);
                return Some(());
            }
            Action::JoinAgain => return self.join_again(at),
            Action::BringFromOld => {
                let is_all = self.random.percent(30);
                self.bring_from_old(at, is_all);
            }
            Action::Move => return self.begin_move(at),
            Action::Follow => return self.follow(at),
            Action::LookAtOld => return self.look_at_old(at),
            Action::FinishMove => return self.finish_move(at),
            Action::Remove => {
                let devices = self.vault(at).devices().into_iter();
                let others = devices.filter(|device| !device.this && !device.removed);
                let others: Vec<_> = others.map(|device| device.id).collect();
                let target = self.random.pick(&others)?;
                return self.remove(at, target);
            }
            Action::Export => return self.export(at),
            Action::ChangeClock => {
                self.change_clock(at.device);
                return Some(());
            }
            Action::LateUpload => {
                self.arrive_late();
                return Some(());
            }
            Action::SpoilFile => {
                self.spoil_any_file();
                return Some(());
            }
            Action::Lose => {
                self.lose(at.device);
                return Some(());
            }
            Action::Join
            | Action::Copy
            | Action::EditOnBothCopies
            | Action::CopyFile
            | Action::RestoreBackup
            | Action::Image => return self.perform_with_devices(at, action),
        }
        // Mostly saved at once. Otherwise another tab can save something else first.
        if self.random.percent(85) && self.vault(at).needs_saving() {
            self.pause(at)?;
            self.save(at);
        }
        Some(())
    }

    /// What needs more than one device, or a new one.
    fn perform_with_devices(&mut self, at: At, action: Action) -> Option<()> {
        let is_full = self.devices.len() >= self.profile.most_devices;
        match action {
            Action::EditOnBothCopies => {
                let place = self.disk(at)?.place;
                let devices = 0..self.devices.len();
                let is_other = |device: &usize| {
                    let other = &self.devices[*device];
                    let disk = other.disk.as_ref();
                    *device != at.device
                        && !other.gone
                        && !other.tabs[0].busy
                        && disk.is_some_and(|disk| disk.place == place)
                };
                let others: Vec<_> = devices.filter(is_other).collect();
                let device = self.random.pick(&others)?;
                let other = At { device, tab: 0 };
                self.open(other)?;
                self.devices[device].clock = self.devices[at.device].clock;
                for at in [at, other] {
                    if self.vault(at).is_removed() {
                        continue;
                    }
                    if let Some(id) = self.pick(at, false) {
                        self.edit(at, id);
                        self.save(at);
                    }
                }
            }
            Action::Image => {
                let ours = self
                    .images
                    .iter()
                    .position(|(device, _)| *device == at.device);
                match ours {
                    None => {
                        let disk = self.disk(at)?.clone();
                        self.say(at.device, "makes an image of its disk");
                        self.images.push((at.device, disk));
                    }
                    Some(number) => {
                        let (_, disk) = self.images.remove(number);
                        self.go_back(at, disk);
                    }
                }
            }
            Action::CopyFile => {
                let file = self.disk(at)?.saved.file.clone();
                self.oracle.copies_by_hand(&file);
                self.backups.push(file.into());
                let number = self.backups.len();
                self.say(at.device, format!("backup {number} is copied by hand"));
            }
            _ if is_full => {}
            Action::Join => self.add_joining_device(at)?,
            Action::Copy => {
                self.copy(at.device);
            }
            Action::RestoreBackup => {
                let number = self.random.below(self.backups.len().max(1));
                let file = self.backups.get(number)?.clone();
                let new = self.add_device(self.new_name());
                self.oracle.count("backup restored");
                self.say(new.device, format!("restores backup {}", number + 1));
                self.tab(new).busy = true;
                self.restore_backup(new, file);
                self.tab(new).busy = false;
            }
            _ => {}
        }
        Some(())
    }

    /// A new device, with a pairing code of this one or without.
    fn add_joining_device(&mut self, at: At) -> Option<()> {
        let pairing = if self.random.percent(50) {
            self.pairing(at)
        } else {
            None
        };
        let new = self.add_device(self.new_name());
        self.say(new.device, "joins");
        self.tab(new).busy = true;
        self.join(new, pairing.as_ref());
        self.tab(new).busy = false;
        if self.disk(new).is_some() {
            self.oracle.count("device joined");
            if pairing.is_some() {
                self.oracle.count("device joined with a pairing code");
            }
        }
        Some(())
    }

    // Edits.

    /// Changes the vault, and tells the oracle. Nothing here may fail.
    pub fn change<T>(
        &mut self,
        at: At,
        what: String,
        change: impl FnOnce(&mut Vault, &mut Machine) -> Result<T, Error>,
    ) -> T {
        self.change_with(at, what, &Key::None, change)
    }

    /// The same with a key for the extra lock.
    pub fn change_with<T>(
        &mut self,
        at: At,
        what: String,
        key: &Key,
        change: impl FnOnce(&mut Vault, &mut Machine) -> Result<T, Error>,
    ) -> T {
        let mut env = self.machine(at.device);
        let (raw_before, before) = self.look(at);
        let result = change(self.vault(at), &mut env);
        let result = result.unwrap_or_else(|error| panic!("{what}: {error:?}"));
        let (raw_after, after) = self.look(at);
        let (device, now) = (self.vault(at).device(), self.now(at.device));
        let Tab {
            knows, storage_ms, ..
        } = &mut self.devices[at.device].tabs[at.tab];
        let changed = self
            .oracle
            .changed(knows, device, &before, &after, (now, *storage_ms));
        self.say(at.device, format!("tab {} {what}", at.tab + 1));
        self.must(changed);
        let edited = self.oracle.edited(&raw_before.0, &raw_after.0, key);
        self.must(edited);
        let list = self.vault(at).list();
        let shown = self.oracle.shows_locks(&raw_after.0, &list);
        self.must(shown);
        result
    }

    pub fn entry_name(&mut self, id: EntryId) -> String {
        self.oracle.entry_name(id)
    }

    fn list(&mut self, at: At, in_trash: bool) -> Vec<EntrySummary> {
        let mut list = self.vault(at).list();
        list.retain(|entry| entry.in_trash.is_some() == in_trash);
        list
    }

    /// Some entry that is visible, or in the trash.
    fn pick(&mut self, at: At, in_trash: bool) -> Option<EntryId> {
        let list = self.list(at, in_trash);
        self.random.pick(&list).map(|entry| entry.id)
    }

    fn pick_version(&mut self, at: At) -> Option<(EntryId, HistoryField, RevealedVersion)> {
        let id = self.pick(at, false)?;
        let kind = self.kind(at, id);
        let mut all = vec![];
        for (field, _, only) in FIELDS {
            if only.is_none_or(|only| only == kind) {
                let versions = self.reveal(at, id, field);
                all.extend(versions.into_iter().map(|version| (id, field, version)));
            }
        }
        self.random.pick(&all)
    }

    /// The versions of a secret, with the key if one of them is sealed.
    pub fn reveal(&mut self, at: At, id: EntryId, field: HistoryField) -> Vec<RevealedVersion> {
        self.look_without_key(at, id);
        let versions = self.vault(at).reveal(id, field).unwrap();
        if versions.iter().any(|version| version.locked) {
            let key = self.lock_key(at).entry(id);
            return self.vault(at).reveal_locked(&key, field).unwrap();
        }
        versions
    }

    fn kind(&mut self, at: At, id: EntryId) -> u64 {
        let list = self.vault(at).list();
        list.iter().find(|entry| entry.id == id).unwrap().kind
    }

    /// A text that nobody wrote yet, or sometimes one that somebody did.
    fn text(&mut self) -> String {
        let next = self.oracle.edits.len();
        let number = if self.random.percent(8) {
            next - self.random.below(next.min(5) + 1)
        } else {
            next
        };
        format!("text {number}")
    }

    fn main_edit(&mut self, kind: u64) -> Edit {
        let text = self.text();
        match kind {
            1 => Edit::Otp(OtpSettings {
                secret: text.into_bytes().into(),
                algorithm: Algorithm::Sha1,
                digits: 6,
                period: 30,
            }),
            2 => Edit::Password(text.into()),
            _ => Edit::Token(text.into()),
        }
    }

    pub fn add_entry(&mut self, at: At) -> Option<EntryId> {
        self.open(at)?;
        let kind = match self.random.below(6) {
            0 => EntryType::Code,
            1 => EntryType::Token,
            _ => EntryType::Password,
        };
        let mut edits = vec![Edit::Name(self.text().into()), self.main_edit(kind as u64)];
        if kind == EntryType::Password && self.random.percent(50) {
            if self.random.percent(70) {
                edits.pop();
            }
            edits.push(Edit::SitePasskey(self.passkey("alex")));
            self.oracle.count("passkey added");
        }
        let what = "adds an entry".to_owned();
        let id = self.change(at, what, |vault, env| vault.add_entry(env, kind, edits));
        let name = self.entry_name(id);
        self.say(at.device, format!("the new entry is {name}"));
        Some(id)
    }

    /// A new one. No other has its credential id.
    fn passkey(&mut self, user: &str) -> SitePasskey {
        let credential_id = format!("credential {}", self.oracle.edits.len()).into_bytes();
        SitePasskey {
            algorithm: 1,
            private_key: fingerprint(&credential_id).to_vec().into(),
            prf_secret: self.random.percent(50).then(|| vec![7; 32].into()),
            counts_by_time: self.random.percent(50),
            rp_id: "login.example".to_owned(),
            user_handle: user.as_bytes().to_vec(),
            user_name: user.to_owned().into(),
            display_name: String::new().into(),
            created_ms: 1_798_761_600_000,
            credential_id,
        }
    }

    /// Adds an entry that has only a passkey, and gives its credential id.
    pub fn add_passkey(&mut self, at: At, user: &str) -> (EntryId, Vec<u8>) {
        self.open(at);
        let passkey = self.passkey(user);
        let credential_id = passkey.credential_id.clone();
        let edits = vec![Edit::SitePasskey(passkey)];
        let id = self.change(at, "adds a passkey".to_owned(), |vault, env| {
            vault.add_entry(env, EntryType::Password, edits)
        });
        (id, credential_id)
    }

    pub fn add_password(&mut self, at: At, password: &str) -> EntryId {
        self.open(at);
        let edits = vec![Edit::Password(password.to_owned().into())];
        self.change(at, "adds a password".to_owned(), |vault, env| {
            vault.add_entry(env, EntryType::Password, edits)
        })
    }

    pub fn edit(&mut self, at: At, id: EntryId) {
        let kind = self.kind(at, id);
        let text = self.text();
        let site = |number: usize| format!("https://{number}.example").into();
        let edit = match self.random.below(24) {
            0..=9 | 22.. => self.main_edit(kind),
            10..=12 => Edit::Notes(text.into()),
            13 | 14 => Edit::Name(text.into()),
            15 => Edit::Account(Some(text.into())),
            16 => Edit::IconHue(Some(self.random.below(360) as u16)),
            17 if kind == 3 => Edit::TokenExpiry(Some(self.random.below(30_000) as u64)),
            17 | 18 if kind != 3 => Edit::AddWebsite {
                address: site(self.random.below(2)),
                subdomains: self.random.percent(50),
            },
            20 if kind != 3 => Edit::SiteRecoveryCodeUsed([self.random.below(4) as u8; 16]),
            21 if kind != 3 => {
                self.oracle.count("recovery codes written");
                // Few ids, so that devices often mean the same code.
                let codes = (0..3).map(|number| SiteRecoveryCode {
                    id: [number; 16],
                    text: text.clone().into(),
                    used: self.random.percent(20),
                });
                Edit::SiteRecoveryCodes(codes.collect())
            }
            _ => {
                let list = self.vault(at).list();
                let entry = list.iter().find(|entry| entry.id == id).unwrap();
                match entry.websites.first() {
                    Some((address, _)) if kind != 3 => Edit::RemoveWebsite(address.clone()),
                    _ => Edit::Icon(None),
                }
            }
        };
        self.write_edit(at, id, edit);
    }

    pub fn write_edit(&mut self, at: At, id: EntryId, edit: Edit) {
        let number = self.oracle.edits.len();
        let what = format!("writes {edit:?} of {}: edit {number}", self.entry_name(id));
        self.edit_with_key(at, id, what, edit);
    }

    pub fn pick_some(random: &mut Random, difference: &Difference) -> Option<Pick> {
        if random.percent(40) {
            return None;
        }
        let mut fields = difference.fields.clone();
        fields.retain(|_| random.percent(60));
        let can_be_empty = difference.here == Here::InTrash;
        let is_whole = random.percent(60) || fields.is_empty() && !can_be_empty;
        let fields = fields.into_iter().map(|field| (field.field, field.version));
        Some(Pick {
            id: difference.id,
            fields: (!is_whole).then(|| fields.collect()),
        })
    }

    pub fn pick_all(_: &mut Random, difference: &Difference) -> Option<Pick> {
        Some(Pick {
            id: difference.id,
            fields: None,
        })
    }

    pub fn bring_all_back(&mut self, at: At, file: &Rc<[u8]>) {
        let copy = self.earlier(file);
        self.bring_back_some(at, &copy, Self::pick_all);
    }

    /// Compares the vault with another copy of it, and brings some of the differences back.
    pub fn bring_back_some(
        &mut self,
        at: At,
        from: &Earlier,
        pick: impl Fn(&mut Random, &Difference) -> Option<Pick>,
    ) {
        let copy = self.vault(at).open_copy(&from.file).unwrap();
        let lock = self.lock_key(at);
        self.bring_back_from(at, (&copy, from, &lock), pick);
    }

    /// The same with an open copy, and the lock key of its vault.
    pub fn bring_back_from(
        &mut self,
        at: At,
        (copy, from, there_key): (&OtherCopy, &Earlier, &Lock),
        pick: impl Fn(&mut Random, &Difference) -> Option<Pick>,
    ) {
        let here_key = self.lock_key(at);
        let locks = Locks {
            here: Some(&here_key),
            there: Some(there_key),
        };
        let (raw, here) = self.look(at);
        let (raw, here, there) = (raw.0, here.0, &*from.shared);
        let needs_locks = Self::needs_locks(&raw, &from.raw);
        if needs_locks {
            self.refused(at, Error::Locked, |vault, _| {
                vault.compare(copy, Locks::default())
            });
        }
        let found = self.vault(at).compare(copy, locks).unwrap();
        let result = self.oracle.compared(&here, there, &found);
        self.must(result);

        let mut picked = vec![];
        for difference in found {
            if let Some(pick) = pick(&mut self.random, &difference) {
                picked.push((pick, difference));
            }
        }
        if picked.is_empty() {
            return;
        }
        let picks: Vec<_> = picked.iter().map(|(pick, _)| pick.clone()).collect();
        let first = self.oracle.edits.len();
        let what = format!("brings back {picks:?}: edits from {first}");
        // Without the keys nothing comes into a locked entry, or out of one.
        let mut ids = picks.iter().map(|pick| &pick.id);
        let is_any_locked = ids.any(|id| {
            let entries = [&raw, &*from.raw].map(|vault| vault.entries.get(id));
            entries.into_iter().flatten().any(is_locked)
        });
        if needs_locks || is_any_locked {
            self.refused(at, Error::Locked, |vault, env| {
                vault.bring_back(env, copy, &picks, Locks::default())
            });
        }
        let theirs = picks
            .iter()
            .map(|pick| (pick.id, from.raw.entries[&pick.id].clone()));
        let theirs: BTreeMap<_, _> = theirs.collect();
        for (id, theirs) in &theirs {
            let was_locked = raw.entries.get(id).is_some_and(is_locked);
            match (was_locked, is_copied_locked(theirs)) {
                (true, _) => self.oracle.count("value brought back into a locked entry"),
                (false, true) => self.oracle.count("entry locked by bringing it back"),
                (false, false) => {}
            }
        }
        self.change_with(at, what, &Key::BringBack(theirs), |vault, env| {
            vault.bring_back(env, copy, &picks, locks)
        });
        let after = self.look(at).1.0;
        let there = (there, from.knows.as_ref());
        let result = self
            .oracle
            .brought_back(there, first, (&here, &after), &picked);
        self.must(result);
    }

    pub fn trash(&mut self, at: At, id: EntryId) {
        let what = format!("puts {} in the trash", self.entry_name(id));
        self.change(at, what, |vault, env| vault.trash(env, id));
    }

    pub fn erase(&mut self, at: At, id: EntryId) {
        let what = format!("erases {}", self.entry_name(id));
        self.change(at, what, |vault, env| vault.erase(env, id));
    }

    fn rename(&mut self, at: At) {
        let name = self.text();
        if self.random.percent(70) {
            let what = format!("names the vault {name}");
            self.change(at, what, |vault, env| vault.rename_vault(env, &name));
        } else {
            let what = format!("names itself {name}");
            self.change(at, what, |vault, env| vault.rename_device(env, &name));
        }
    }

    fn new_kit(&mut self, at: At) {
        let kind = if self.random.percent(70) {
            KitKind::Normal
        } else {
            KitKind::Strict
        };
        let what = format!("makes a kit: {kind:?}");
        // A strict kit needs the master password.
        let approval = self.approve(at, kind == KitKind::Strict);
        let kit = self.change(at, what, |vault, env| vault.new_kit(env, approval, kind));
        let code = match kit.kit {
            Kit::Normal(code) => Some(*code.as_bytes()),
            Kit::Strict(_) => None,
        };
        let (_, slots, _) = test_snapshot(self.vault(at));
        let slot = slots.recovery().unwrap().contents.clone();
        self.oracle.kits.push((slot, kit.id.to_string(), code));
        self.rewrite_copies(at);
    }

    fn upload_often(&mut self, at: At) -> Option<()> {
        self.oracle.count("more than 20 uploads");
        self.say(at.device, "makes 22 uploads");
        for number in 0..22 {
            if self.vault(at).is_removed() {
                break;
            }
            let name = format!("name {number}");
            let what = format!("names the vault {name}");
            self.change(at, what, |vault, env| vault.rename_vault(env, &name));
            self.time += 1000;
            let how = Sync {
                by_user: true,
                upload_only: true,
            };
            self.sync(at, how)?;
        }
        Some(())
    }

    // Devices.

    fn close(&mut self, at: At) {
        let busy = self.tab(at).busy;
        *self.tab(at) = Tab {
            busy,
            ..Tab::default()
        };
    }

    fn close_all(&mut self, device: usize) {
        for tab in 0..self.devices[device].tabs.len() {
            self.close(At { device, tab });
        }
        self.devices[device].lock = None;
        self.devices[device].question = None;
    }

    /// Another computer with the same disk.
    pub fn copy(&mut self, device: usize) -> Option<At> {
        let disk = self.devices[device].disk.clone()?;
        let copies = self.devices[device].copies.clone();
        let Device {
            clock,
            epoch,
            notice_due,
            ..
        } = self.devices[device];
        let name = self.new_name();
        self.say(device, format!("is copied to {name}"));
        self.oracle.count("device copied");
        self.oracle.copies(disk.place);
        let new = self.add_device(name);
        let copy = self.device(new);
        (copy.disk, copy.clock) = (Some(disk), clock);
        copy.copies = copies;
        (copy.epoch, copy.notice_due) = (epoch, notice_due);
        Some(new)
    }

    /// The disk is as it was before: what was saved since then is lost, unless somebody
    /// else has it.
    pub fn go_back(&mut self, at: At, disk: Disk) {
        self.say(at.device, "goes back to an image of its disk");
        self.oracle.count("disk set back");
        self.oracle.copies(disk.place);
        // The state before this is gone for good.
        let gone = self.disk(at).map(|disk| tag(&disk.saved.file));
        self.oracle.lost_disks.extend(gone);
        self.close_all(at.device);
        self.device(at).disk = Some(disk);
        self.device(at).identity = self.random.next();
        self.forget_lost();
    }

    pub fn lose(&mut self, device: usize) {
        let left = self.devices.iter().filter(|device| !device.gone).count();
        if left < 3 {
            return;
        }
        self.say(device, "is lost");
        self.oracle.count("device lost");
        self.devices[device].gone = true;
        self.put_aside(device);
    }

    /// Nobody goes on with the saved vault of this device. What is only in it does not reach
    /// the others.
    pub fn put_aside(&mut self, device: usize) {
        self.close_all(device);
        let old = self.devices[device].disk.take();
        let old = old.map(|disk| tag(&disk.saved.file));
        self.oracle.lost_disks.extend(old);
        self.forget_lost();
    }

    /// Edits that are on no disk and in no storage any more need not be there at the end.
    pub fn forget_lost(&mut self) {
        let devices = self.devices.iter().filter(|device| !device.gone);
        let disks = devices.filter_map(|device| device.disk.as_ref());
        let disks: Vec<_> = disks.map(|disk| tag(&disk.saved.file)).collect();
        // Nobody has to merge what a removed device wrote last.
        let stored = self.storage.iter().chain(self.old_storage.iter().flatten());
        let stored = stored.filter(|(place, _)| !self.oracle.removed_devices.contains(place));
        let stored: Vec<_> = stored.map(|(_, file)| tag(file)).collect();
        self.oracle.only_kept_in(&disks, &stored);
    }

    // The end.

    /// Nothing goes wrong any more: all devices exchange their files until nothing changes.
    pub fn settle(&mut self) {
        self.calm = true;
        self.stop();
        while !self.late.is_empty() {
            self.arrive_late();
        }
        self.end_move();
        self.exchange();
        if self.edit_on_copies() {
            self.exchange();
        }
    }

    pub fn exchange(&mut self) {
        for _ in 0..25 {
            let before = self.state();
            for device in 0..self.devices.len() {
                let at = At { device, tab: 0 };
                if self.devices[device].gone {
                    continue;
                }
                // What other tabs have not saved yet.
                for tab in 1..self.devices[device].tabs.len() {
                    let at = At { device, tab };
                    if self.tab(at).vault.is_some() && self.vault(at).needs_saving() {
                        self.save(at);
                    }
                }
                self.device(at).question = None;
                self.sync(at, NOW);
                self.join_again(at);
                // Joining with a kit can fail.
                for _ in 0..10 {
                    if self.disk(at).is_none() && self.tab(at).vault.is_none() {
                        self.join(at, None);
                    }
                }
                self.time += HOUR + self.random.next() % 1000;
            }
            if self.state() == before {
                return;
            }
        }
        panic!("the devices do not agree after 25 rounds");
    }

    /// What is saved and in storage.
    fn state(&self) -> Vec<[u8; 8]> {
        let disks = self
            .devices
            .iter()
            .filter_map(|device| device.disk.as_ref());
        let disks = disks.map(|disk| tag(&disk.saved.file));
        let stored = self.storage.values().map(|file| tag(file));
        disks.chain(stored).collect()
    }

    /// Copies that never made different edits still have the same id. Each makes one with
    /// the same stamp: now they must notice. Gives whether there were any.
    fn edit_on_copies(&mut self) -> bool {
        let mut copies = vec![];
        for device in 0..self.devices.len() {
            let place = |device: usize| {
                let device = &self.devices[device];
                let disk = device.disk.as_ref().filter(|_| !device.gone);
                disk.map(|disk| disk.place)
            };
            let own = place(device);
            let mut others = (0..self.devices.len()).filter(|other| *other != device);
            if own.is_some() && others.any(|other| place(other) == own) {
                copies.push(At { device, tab: 0 });
            }
        }
        for at in &copies {
            self.device(*at).clock = Default::default();
            if self.pick(*at, false).is_none() {
                self.add_entry(*at);
            } else {
                let first = self.list(*at, false)[0].id;
                let text = self.text();
                self.write_edit(*at, first, Edit::Notes(text.into()));
            }
            self.save(*at);
        }
        !copies.is_empty()
    }

    fn stop(&mut self) {
        for device in 0..self.devices.len() {
            self.devices[device].lock = None;
        }
        self.time += DAY;
        self.say(0, "from here on, nothing goes wrong");
    }
}
