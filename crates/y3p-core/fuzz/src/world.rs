//! Two devices that sync one small vault, always the same, and what can be in storage after
//! that.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use y3p_core::crypto::{HashSetting, SecretKey};
use y3p_core::test_tools::skip_argon2id;
use y3p_core::{
    Algorithm, Answers, Approval, ClockReport, Credential, DeviceId, Edit, EntryId, EntryType,
    HistoryField, Join, KitKind, NewVault, OtpSettings, Saved, StoredFile, ToSave, UploadCheck,
    UploadStart, Vault, VaultId,
};

use crate::Machine;
use crate::files::key;

pub(crate) const PASSWORD: &str = "horse-battery";
pub(crate) const VAULT: VaultId = VaultId([1; 16]);
/// The key of the files in `vectors/`, so that they open.
pub(crate) const KEY: [u8; 32] = *b" !\"#$%&'()*+,-./0123456789:;<=>?";
pub(crate) const CODE: [u8; 16] = [0x50; 16];

/// The devices, by the number that an input has for them: the two that sync, one that joins
/// later, and one that nobody knows.
pub(crate) const DEVICES: [DeviceId; 4] = [
    DeviceId([0xa1; 8]),
    DeviceId([0xb1; 8]),
    DeviceId([0xc1; 8]),
    DeviceId([0x11; 8]),
];

/// More than 10, so that a round can ask about a large removal.
const ENTRIES: u8 = 12;

pub(crate) type Stored = BTreeMap<DeviceId, Vec<u8>>;

/// One device with its open vault and what it has saved.
pub(crate) struct Client {
    pub vault: Vault,
    pub saved: Saved,
}

impl Client {
    /// Salts and nonces are zero, so that a file with the same contents is the same file
    /// when a target seals it.
    fn first(mut vault: Vault) -> Self {
        let saved = vault.seal(&mut zeros(), None).unwrap();
        vault.confirm_saved(&saved).unwrap();
        Self { vault, saved }
    }

    pub fn open(saved: &Saved, device: DeviceId, clock: ClockReport) -> Self {
        let key = key();
        let (env, credential) = (&zeros(), Credential::Key(&key));
        let vault = Vault::unlock(env, saved, (VAULT, device), credential, clock);
        Self {
            vault: vault.expect("a saved vault opens"),
            saved: saved.clone(),
        }
    }

    pub fn save(&mut self) {
        let saved = self.vault.seal(&mut zeros(), Some(&self.saved)).unwrap();
        self.vault.confirm_saved(&saved).unwrap();
        self.saved = saved;
    }

    /// What a client does after a round.
    pub fn save_round(&mut self, to_save: ToSave) {
        match to_save {
            ToSave::Nothing => {}
            ToSave::State(state) => {
                self.saved.state = state;
                self.vault.confirm_saved(&self.saved).unwrap();
            }
            ToSave::File | ToSave::AsNewDevice { .. } => self.save(),
        }
        assert!(!self.vault.needs_saving());
    }

    /// Saves what changed, and uploads it.
    fn upload(&mut self, stored: &mut Stored) {
        if self.vault.needs_saving() {
            self.save();
        }
        let device = self.vault.device();
        let own = stored.get(&device).map(|file| &file[..]);
        let Ok(UploadCheck::Continue(ready)) = self.vault.check_before_upload(own) else {
            panic!("another file is in the way");
        };
        let started = self.vault.upload_started(&self.saved, ready);
        let Ok(UploadStart::Upload(state, upload)) = started else {
            panic!("the upload did not start");
        };
        self.saved.state = state;
        self.vault.confirm_saved(&self.saved).unwrap();
        stored.insert(device, self.saved.file.clone());
        let finished = self.vault.upload_finished(&zeros(), &self.saved, &upload);
        self.saved.state = finished.unwrap().unwrap();
        self.vault.confirm_saved(&self.saved).unwrap();
    }

    fn round(&mut self, stored: &Stored) {
        let files = files(stored);
        let round = self
            .vault
            .prepare_round(&mut zeros(), &files, None, Answers::default());
        let to_save = self
            .vault
            .finish_round(&mut round.unwrap(), Some(&self.saved));
        self.save_round(to_save.unwrap());
    }

    fn sync(&mut self, stored: &mut Stored) {
        self.round(stored);
        self.upload(stored);
    }

    /// The same device again, as it was saved last.
    fn copy(&self) -> Self {
        Self::open(&self.saved, self.vault.device(), ClockReport::default())
    }

    fn type_password(&mut self, entry: EntryId, text: &str) {
        let edit = Edit::Password(text.to_owned().into());
        self.vault.edit(&zeros(), entry, vec![edit]).unwrap();
    }

    fn trash(&mut self, entries: &[EntryId]) {
        for entry in entries {
            self.vault.trash(&zeros(), *entry).unwrap();
        }
    }

    fn erase(&mut self, entries: &[EntryId]) {
        for entry in entries {
            self.vault.erase(&zeros(), *entry).unwrap();
        }
    }
}

fn zeros() -> Machine {
    Machine::giving(&[0; 32 + 24])
}

fn files(stored: &Stored) -> Vec<StoredFile<'_>> {
    let files = stored.iter();
    files
        .map(|(device, bytes)| StoredFile {
            device: *device,
            bytes,
        })
        .collect()
}

/// A round that starts from what one of the two devices has saved.
pub(crate) struct Story {
    pub name: &'static str,
    /// A place in the saved vaults of the world.
    pub ours: usize,
    pub stored: Stored,
}

pub(crate) struct World {
    /// What the first two of [`DEVICES`] have saved, then the first one with an edit that it
    /// did not upload.
    pub saved: [Saved; 3],
    /// The slots after the password was changed.
    pub newer_slots: Vec<u8>,
    pub stories: Vec<Story>,
}

/// It is made once.
pub(crate) fn world() -> &'static World {
    static WORLD: OnceLock<World> = OnceLock::new();
    WORLD.get_or_init(|| {
        skip_argon2id(true);
        make_world()
    })
}

fn make_world() -> World {
    let [a, b, c, _] = DEVICES;
    let clock = ClockReport::default();
    let new = NewVault {
        password: PASSWORD,
        setting: HashSetting::Standard,
        vault_name: "Home",
        device_name: "A",
        kit: Some(KitKind::Normal),
    };
    let ids = [&VAULT.0[..], &a.0, &KEY].concat();
    // Of the password slot, then the recovery code.
    let env = &mut Machine::giving(&[&ids[..], &[0; 72], &CODE].concat());
    let (vault, _) = Vault::create(env, &new, clock).unwrap();
    let mut first = Client::first(vault);
    let mut entries = vec![];
    for number in 0..ENTRIES {
        let name = Edit::Name(char::from(b'a' + number).to_string().into());
        let env = &mut Machine::giving(&[number; 16]);
        let (kind, secrets) = match number {
            0 => {
                let otp = OtpSettings {
                    secret: vec![7; 10].into(),
                    algorithm: Algorithm::Sha1,
                    digits: 6,
                    period: 30,
                };
                (EntryType::Code, vec![Edit::Otp(otp)])
            }
            1 => {
                let token = Edit::Token("x".to_owned().into());
                let more = [Edit::TokenExpiry(Some(1)), Edit::IconHue(Some(2))];
                (EntryType::Token, [token].into_iter().chain(more).collect())
            }
            _ => {
                let website = Edit::AddWebsite {
                    address: "y".to_owned().into(),
                    subdomains: true,
                };
                let password = Edit::Password("x".to_owned().into());
                (EntryType::Password, vec![password, website])
            }
        };
        let edits = [name].into_iter().chain(secrets).collect();
        let entry = first.vault.add_entry(env, kind, edits);
        entries.push(entry.unwrap());
    }
    let stored = &mut Stored::new();
    first.upload(stored);

    let join = |device: DeviceId, stored: &Stored| {
        let secret = SecretKey::of(VAULT, &key());
        let join = Join {
            vault: VAULT,
            device: None,
            files: &files(stored),
            listed: None,
            credential: Credential::Password {
                password: PASSWORD,
                secret: &secret,
            },
            device_name: "B",
            pairing: None,
        };
        let new = Vault::join(&mut Machine::giving(&device.0), &join, clock);
        Client::first(new.unwrap().vault)
    };
    let mut second = join(b, stored);
    second.upload(stored);
    let old = stored.clone();
    first.sync(stored);
    second.sync(stored);
    first.round(stored);
    let mut unsent = first.copy();
    unsent.type_password(entries[5], "unsent");
    unsent.save();
    let saved = [&first, &second, &unsent].map(|client| client.saved.clone());

    // Each story starts from here again.
    let start = || (first.copy(), second.copy(), stored.clone());
    let mut stories = vec![];
    let mut tell = |name, ours: usize, stored: Stored| stories.push(Story { name, ours, stored });

    let (.., stored) = start();
    tell("nothing_new", 0, stored);
    tell("older_files", 0, old);

    let (_, mut two, mut stored) = start();
    two.type_password(entries[2], "new");
    let (env, field) = (&zeros(), HistoryField::Password);
    two.vault.clear_history(env, entries[2], field).unwrap();
    two.upload(&mut stored);
    tell("other_edited", 0, stored.clone());
    let mut three = join(c, &stored);
    three.upload(&mut stored);
    tell("third_joined", 1, stored);

    let (_, mut two, mut stored) = start();
    let changed = &mut Machine::new(b"change");
    let low = HashSetting::LowMemory;
    two.vault
        .change_password(changed, Approval::for_tests(&two.vault), "another", low)
        .unwrap();
    two.vault
        .new_kit(changed, Approval::for_tests(&two.vault), KitKind::Strict)
        .unwrap();
    two.upload(&mut stored);
    let file = y3p_core::read_header(&stored[&b]);
    let newer_slots = file.unwrap().slots.to_bytes();
    tell("password_changed", 0, stored);

    let (_, mut two, mut stored) = start();
    two.trash(&entries);
    two.upload(&mut stored);
    tell("all_trashed", 0, stored.clone());
    two.erase(&entries);
    two.upload(&mut stored);
    tell("all_erased", 0, stored);

    let (_, mut two, mut stored) = start();
    let mut three = join(c, &stored);
    three.type_password(entries[2], "unseen");
    three.upload(&mut stored);
    two.trash(&entries[..3]);
    two.erase(&entries[..3]);
    two.upload(&mut stored);
    tell("unseen_edit", 0, stored);

    // The first device was copied, and the copy edited the same entry as the second one.
    let (mut one, mut two, mut stored) = start();
    one.type_password(entries[3], "copy");
    one.upload(&mut stored);
    two.type_password(entries[3], "other");
    two.sync(&mut stored);
    one.type_password(entries[3], "again");
    one.upload(&mut stored);
    tell("copied", 0, stored);

    // A copy uploaded exactly the file that is saved here.
    let (.., mut stored) = start();
    unsent.upload(&mut stored);
    tell("sent_by_a_copy", 2, stored);

    let (_, mut two, mut stored) = start();
    two.vault.remove_device(&zeros(), a, None).unwrap();
    two.upload(&mut stored);
    tell("removed", 0, stored);

    let (mut one, mut two, mut stored) = start();
    one.vault.remove_device(&zeros(), b, None).unwrap();
    one.save();
    two.type_password(entries[4], "late");
    two.upload(&mut stored);
    stored.insert(a, one.saved.file);
    tell("other_removed", 0, stored);

    World {
        saved,
        newer_slots,
        stories,
    }
}
