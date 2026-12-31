//! What is around the devices: time, storage, disks, and chance. What a client does is in
//! `client`, and what must be true in `oracle`.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use y3p_core::crypto::{HashSetting, SecretKey, VaultKey};
use y3p_core::test_tools::take_shortcuts;
use y3p_core::{
    ClockCheck, ClockReport, Credential, DeviceId, Env, Error, NewVault, Report, Saved, Vault,
    VaultId, read_header,
};

use crate::fresh::OldVault;
use crate::locks::{Earlier, Keys};
use crate::moves::Files;
use crate::oracle::{Knowledge, Oracle, Tag, looks_wrong};
use crate::profiles::{Action, Profile};

pub const MINUTE: u64 = 60_000;
pub const HOUR: u64 = 60 * MINUTE;
pub const DAY: u64 = 24 * HOUR;

/// When every run starts: 2027-01-01.
pub const START: u64 = 1_798_761_600_000;

pub const PASSWORD: &str = "horse-battery";

/// The most that a clock is off, unless it is months ahead or behind.
const MOST_OFF: u64 = 2 * DAY;

/// Random numbers that are the same for the same seed (SplitMix64).
#[derive(Clone)]
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    pub fn percent(&mut self, chance: u32) -> bool {
        self.next() % 100 < u64::from(chance)
    }

    pub fn pick<T: Clone>(&mut self, from: &[T]) -> Option<T> {
        (!from.is_empty()).then(|| from[self.below(from.len())].clone())
    }
}

/// What the core gets from a device.
pub struct Machine {
    now: u64,
    random: Random,
}

impl Env for Machine {
    fn now_ms(&self) -> u64 {
        self.now
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        for chunk in out.chunks_mut(8) {
            let bytes = self.random.next().to_le_bytes();
            chunk.clone_from_slice(&bytes[..chunk.len()]);
        }
        Ok(())
    }
}

/// Remembers all random bytes that can be a key.
struct Written {
    machine: Machine,
    keys: Vec<[u8; 32]>,
}

impl Env for Written {
    fn now_ms(&self) -> u64 {
        self.machine.now
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        self.machine.fill_random(out)?;
        self.keys.extend(<[u8; 32]>::try_from(&*out));
        Ok(())
    }
}

/// The clock of a device, which can be off by 2 days, or sometimes by months.
#[derive(Clone, Copy, Default)]
pub struct Clock {
    pub off_by: i64,
    /// It stands still at this time.
    pub stopped: Option<u64>,
}

/// A browser tab, or another process with the same saved vault.
#[derive(Default)]
pub struct Tab {
    pub vault: Option<Vault>,
    /// What this vault has seen: kept here, outside the core.
    pub knows: Knowledge,
    /// It is in the middle of something.
    pub busy: bool,
    /// The clock and the true time at the last check that found the clock right.
    pub right: Option<(u64, u64)>,
    /// The own file in storage, or that there is none, if the last look at it was a true one.
    pub stored: Option<Option<Tag>>,
    /// The time of storage at the last check of the clock, if this device gets it.
    pub storage_ms: Option<u64>,
}

/// What a device has on its disk, and the device id under which it finds it.
#[derive(Clone)]
pub struct Disk {
    pub saved: Saved,
    pub place: DeviceId,
}

/// One computer or phone. A copy of it is another one, with the same device id.
pub struct Device {
    pub name: String,
    /// Another one for each copy, and when the disk goes back to an earlier state.
    pub identity: u64,
    pub disk: Option<Disk>,
    pub tabs: Vec<Tab>,
    /// The tab that holds the upload lock.
    pub lock: Option<usize>,
    /// The tab that has asked about a large removal, and has no answer yet.
    pub question: Option<usize>,
    pub clock: Clock,
    /// Whether it learns the time of storage.
    pub storage_time: bool,
    /// Lost, or never used again.
    pub gone: bool,
    /// Which storage it uses: see `World::epoch`.
    pub epoch: u32,
    /// It moved, and has not left a notice yet.
    pub notice_due: bool,
    /// Earlier files that the client keeps, the newest one first.
    pub copies: Vec<Earlier>,
}

/// An upload that is still on its way.
pub struct Late {
    epoch: u32,
    place: DeviceId,
    file: Rc<[u8]>,
    /// The file that it may replace, if storage obeys conditions.
    expected: Option<Option<Tag>>,
}

/// A tab of a device, by their numbers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct At {
    pub device: usize,
    pub tab: usize,
}

/// What a client asks of a disk or of storage.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Save,
    /// The own file, before an upload.
    Read,
    Upload,
}

/// What became of a request.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Worked,
    Failed,
    /// It worked, but the client never learns that.
    ReplyLost,
    /// The same, and it works only later.
    Late,
}

pub struct World {
    pub profile: &'static Profile,
    pub random: Random,
    /// The true time, which nobody knows.
    pub time: u64,
    pub key: VaultKey,
    /// What the first device stored beside its new vault. The last password must still open
    /// every vault with it.
    pub secret: SecretKey,
    pub vault: VaultId,
    pub storage: Files,
    /// The one before a move, until somebody has finished that.
    pub old_storage: Option<Files>,
    /// Only the device that finishes the move can still read it.
    pub is_old_closed: bool,
    /// How often the vault has moved.
    pub epoch: u32,
    /// Whether storage obeys `If-Match`.
    pub conditions: bool,
    /// The same of the one before.
    pub old_conditions: bool,
    /// Every file that was ever in a storage.
    pub stored_before: BTreeMap<(u32, DeviceId), Vec<Rc<[u8]>>>,
    /// Uploads that are still on their way.
    pub late: Vec<Late>,
    pub devices: Vec<Device>,
    pub backups: Vec<Rc<[u8]>>,
    /// What devices had saved when they learned that they were removed.
    pub old_vaults: Vec<Rc<[u8]>>,
    /// What the devices had before fresh keys.
    pub old_ones: Vec<OldVault>,
    /// Earlier states of disks: the number of the device, and what it had.
    pub images: Vec<(usize, Disk)>,
    pub oracle: Oracle,
    /// Nothing goes wrong any more, and nobody edits.
    pub calm: bool,
    /// Every report so far, with the number of the device that got it.
    pub reports: BTreeSet<(usize, Report)>,
    /// What becomes of the next request of this kind, in a directed sequence.
    pub next_fate: Option<(Request, Fate)>,
    /// How many tabs are in the middle of something.
    nested: u32,
    pub seed: u64,
    pub steps: Vec<String>,
}

/// The first saved vault, with its keys and its place.
type First = (Saved, [u8; 32], [u8; 32], [u8; 16], VaultId, DeviceId);

/// The same for all runs: Argon2id is slow. The second one is for fresh keys.
fn first_vault(number: usize) -> &'static First {
    static FIRST: [OnceLock<First>; 2] = [const { OnceLock::new() }; 2];
    take_shortcuts();
    FIRST[number].get_or_init(|| {
        let mut env = Written {
            machine: Machine {
                now: START,
                random: Random(number as u64),
            },
            keys: vec![],
        };
        let new = NewVault {
            password: PASSWORD,
            setting: HashSetting::LowMemory,
            vault_name: "Home",
            device_name: "A",
            kit: None,
        };
        let (mut vault, _) = Vault::create(&mut env, &new, ClockReport::default()).unwrap();
        // Nothing gives the lock key as bytes, so it is found among the random ones.
        let credential = Credential::Password {
            password: PASSWORD,
            secret: &vault.secret(),
        };
        let lock = vault.open_lock(credential, None).unwrap();
        let mut keys = env.keys.iter().copied();
        let key = *vault.key().as_bytes();
        let lock = keys.find(|found| Keys::new(vault.id(), key, *found).is(&lock));
        let saved = vault.seal(&mut env, None).unwrap();
        let secret = *vault.secret().as_bytes();
        (
            saved,
            key,
            lock.unwrap(),
            secret,
            vault.id(),
            vault.device(),
        )
    })
}

/// A file, by the start of its fingerprint.
pub fn tag(file: &[u8]) -> [u8; 8] {
    let fingerprint = y3p_core::fingerprint(file);
    std::array::from_fn(|at| fingerprint[at])
}

impl World {
    /// One device, A, with an empty vault that is saved but not uploaded.
    pub fn new(profile: &'static Profile, seed: u64) -> Self {
        Self::with(profile, seed, first_vault(0))
    }

    /// The same with another vault.
    pub fn second(profile: &'static Profile, seed: u64) -> Self {
        Self::with(profile, seed, first_vault(1))
    }

    fn with(profile: &'static Profile, seed: u64, first: &First) -> Self {
        let random = Random(seed);
        let (saved, key, lock, secret, vault, place) = first;
        let mut world = Self {
            profile,
            random,
            time: START + DAY,
            key: VaultKey::from_bytes(key).unwrap(),
            secret: SecretKey::from_bytes(secret).unwrap(),
            vault: *vault,
            storage: BTreeMap::new(),
            old_storage: None,
            is_old_closed: false,
            epoch: 0,
            conditions: false,
            old_conditions: false,
            stored_before: BTreeMap::new(),
            late: vec![],
            devices: vec![],
            backups: vec![],
            old_vaults: vec![],
            old_ones: vec![],
            images: vec![],
            oracle: Oracle::new(saved, *place, Keys::new(*vault, *key, *lock)),
            calm: true,
            reports: BTreeSet::new(),
            next_fate: None,
            nested: 0,
            seed,
            steps: vec![],
        };
        world.choose_conditions();
        let first = world.add_device("A".to_owned());
        world.devices[first.device].disk = Some(Disk {
            saved: saved.clone(),
            place: *place,
        });
        world
    }

    /// A computer that does not have the vault yet.
    pub fn add_device(&mut self, name: String) -> At {
        let tabs = self.profile.tabs;
        let identity = self.random.next();
        let storage_time = self.random.percent(50);
        let epoch = self.epoch;
        self.devices.push(Device {
            name,
            identity,
            disk: None,
            tabs: (0..tabs).map(|_| Tab::default()).collect(),
            lock: None,
            question: None,
            clock: Clock::default(),
            storage_time,
            gone: false,
            epoch,
            notice_due: false,
            copies: vec![],
        });
        At {
            device: self.devices.len() - 1,
            tab: 0,
        }
    }

    /// A letter that no device has yet.
    pub fn new_name(&self) -> String {
        let letters = ('A'..='Z').map(String::from);
        let is_new = |name: &String| !self.devices.iter().any(|device| device.name == *name);
        letters.into_iter().find(is_new).unwrap()
    }

    pub fn device(&mut self, at: At) -> &mut Device {
        &mut self.devices[at.device]
    }

    pub fn tab(&mut self, at: At) -> &mut Tab {
        &mut self.devices[at.device].tabs[at.tab]
    }

    pub fn vault(&mut self, at: At) -> &mut Vault {
        self.tab(at).vault.as_mut().unwrap()
    }

    pub fn disk(&self, at: At) -> Option<&Disk> {
        self.devices[at.device].disk.as_ref()
    }

    // Time.

    pub fn now(&self, device: usize) -> u64 {
        let clock = self.devices[device].clock;
        match clock.stopped {
            Some(at) => at.clamp(self.time - MOST_OFF, self.time + MOST_OFF),
            None => self.time.checked_add_signed(clock.off_by).unwrap(),
        }
    }

    pub fn machine(&mut self, device: usize) -> Machine {
        Machine {
            now: self.now(device),
            random: Random(self.random.next()),
        }
    }

    /// What the client of this tab knows about its clock.
    pub fn clock_report(&self, at: At) -> ClockReport {
        let device = &self.devices[at.device];
        let right = device.tabs[at.tab].right;
        ClockReport {
            storage_ms: device.storage_time.then_some(self.time),
            jumped_ms: right.map_or(0, |(clock, time)| {
                (clock + (self.time - time)).abs_diff(self.now(at.device))
            }),
        }
    }

    /// After a check of the clock.
    pub fn note_clock(&mut self, at: At) {
        self.tab(at).storage_ms = self.clock_report(at).storage_ms;
        if self.vault(at).clock() == ClockCheck::Fine {
            self.tab(at).right = Some((self.now(at.device), self.time));
        }
    }

    pub fn check_clock(&mut self, at: At) {
        let (env, report) = (self.machine(at.device), self.clock_report(at));
        let found = self.vault(at).check_clock(&env, report);
        if looks_wrong(report, self.now(at.device)) && found == ClockCheck::Fine {
            self.must(Err("a wrong clock is not noticed".to_owned()));
        }
        self.note_clock(at);
    }

    /// Changes the clock of a device: it is off by up to 2 days, right again, stands still,
    /// or is months ahead or behind.
    pub fn change_clock(&mut self, device: usize) {
        let off_by = self.random.below(4 * DAY as usize) as i64 - MOST_OFF as i64;
        let months = ((60 + self.random.next() % 200) * DAY) as i64;
        let clock = match self.random.below(8) {
            0 => {
                self.oracle.count("clock months ahead");
                Clock {
                    off_by: months,
                    stopped: None,
                }
            }
            1 => {
                self.oracle.count("clock months behind");
                Clock {
                    off_by: -months,
                    stopped: None,
                }
            }
            2 | 3 => Clock {
                off_by,
                stopped: None,
            },
            4 | 5 => Clock::default(),
            _ => Clock {
                off_by: 0,
                stopped: Some(self.now(device)),
            },
        };
        self.devices[device].clock = clock;
        let now = self.now(device);
        let hours = now.abs_diff(self.time) / HOUR;
        let way = if now < self.time { "behind" } else { "ahead" };
        let stopped = clock.stopped.is_some();
        self.say(
            device,
            format!("clock is {hours} h {way}, stopped: {stopped}"),
        );
    }

    // Chance.

    pub fn fate(&mut self, request: Request) -> Fate {
        if let Some((_, fate)) = self.next_fate.take_if(|(next, _)| *next == request) {
            return fate;
        }
        let chance = match request {
            Request::Save => self.profile.failed_saves,
            Request::Read | Request::Upload => self.profile.failed_uploads,
        };
        if self.calm || !self.random.percent(chance) {
            return Fate::Worked;
        }
        [Fate::Failed, Fate::ReplyLost, Fate::Late][self.random.below(3)]
    }

    /// Between any two steps of a client, other tabs and devices can do something, or this
    /// tab is closed. Then this gives `None`, and the client stops where it is.
    pub fn pause(&mut self, at: At) -> Option<()> {
        if self.calm {
            return Some(());
        }
        self.others_act();
        if self.random.percent(self.profile.crash) {
            self.oracle.count("tab closed in the middle");
            self.say(
                at.device,
                format!("tab {} is closed in the middle", at.tab + 1),
            );
            *self.tab(at) = Tab {
                busy: true,
                ..Tab::default()
            };
            return None;
        }
        // The device can have been set back to an older image, or lost.
        self.tab(at).vault.as_ref().map(|_| ())
    }

    /// Between two steps, some other tab or device can do something.
    pub fn others_act(&mut self) {
        if !self.calm && self.nested < 2 && self.random.percent(self.profile.pause) {
            self.nested += 1;
            self.act();
            self.nested -= 1;
        }
    }

    /// Some tab does something.
    pub fn act(&mut self) {
        let device = self.random.below(self.devices.len());
        let tab = self.random.below(self.devices[device].tabs.len());
        let at = At { device, tab };
        if self.devices[device].gone || self.tab(at).busy {
            return;
        }
        let weights = self.profile.actions;
        let all: u32 = weights.iter().map(|(_, weight)| weight).sum();
        let mut left = self.random.below(all as usize) as u32;
        let mut action = Action::Sync;
        for (each, weight) in weights {
            if left < *weight {
                action = *each;
                break;
            }
            left -= weight;
        }
        if self.random.percent(self.profile.time) {
            self.pass_time();
        }
        self.tab(at).busy = true;
        self.perform(at, action);
        self.tab(at).busy = false;
    }

    pub fn pass_time(&mut self) {
        self.time += match self.random.below(10) {
            0..=4 => self.random.next() % MINUTE,
            5..=7 => self.random.next() % HOUR,
            8 => self.random.next() % (3 * DAY),
            _ if self.profile.long_waits => self.random.next() % (20 * DAY),
            _ => self.random.next() % DAY,
        };
    }

    // Storage.

    pub fn choose_conditions(&mut self) {
        let chance = self.profile.conditions;
        self.conditions = chance > 0 && self.random.percent(chance);
    }

    /// An upload to the storage with this number. `own` is the file that the client has looked
    /// at before. Gives whether the file is there now.
    pub fn send(
        &mut self,
        fate: Fate,
        epoch: u32,
        place: DeviceId,
        file: Rc<[u8]>,
        own: Option<&[u8]>,
    ) -> bool {
        let conditions = if epoch == self.epoch {
            self.conditions
        } else {
            self.old_conditions
        };
        let expected = conditions.then(|| own.map(tag));
        let late = Late {
            epoch,
            place,
            file,
            expected,
        };
        match fate {
            Fate::Worked | Fate::ReplyLost => self.arrive(late),
            Fate::Late => {
                self.late.push(late);
                false
            }
            Fate::Failed => false,
        }
    }

    /// An upload reaches storage. Gives whether that takes it.
    fn arrive(&mut self, upload: Late) -> bool {
        let Late {
            epoch,
            place,
            file,
            expected,
        } = upload;
        let files = match self.epoch - epoch {
            0 => Some(&mut self.storage),
            1 if !self.is_old_closed => self.old_storage.as_mut(),
            _ => None,
        };
        let Some(files) = files else {
            self.oracle.count("upload to a storage that is closed");
            return false;
        };
        let before = files.get(&place).cloned();
        let stored = before.as_deref().map(tag);
        if stored == Some(tag(&file)) {
            return true;
        }
        if expected.is_some_and(|expected| expected != stored) {
            self.oracle.count("upload refused by its condition");
            return false;
        }
        files.insert(place, file.clone());
        let overwritten = self.oracle.overwritten.len();
        let result = self.oracle.arrives(place, &file, before.as_deref());
        self.must(result);
        if expected.is_some() && self.oracle.overwritten.len() > overwritten {
            self.must(Err(
                "an upload with a condition overwrites a file unseen".to_owned()
            ));
        }
        // Also what a late upload of a lost device brings has to be there at the end.
        self.stored_files_changed();
        let before = self.stored_before.entry((epoch, place)).or_default();
        before.push(file);
        true
    }

    /// Storage has another file, or one less, or nobody has to merge one any more. What a lost
    /// device had is expected as long as it is there.
    pub fn stored_files_changed(&mut self) {
        if !self.oracle.lost_disks.is_empty() {
            self.forget_lost();
        }
    }

    /// Storage loses one of its files, or damages it for good.
    pub fn spoil_any_file(&mut self) {
        let files = self.storage.iter();
        let whole = files.filter(|(_, file)| self.oracle.files.contains_key(&tag(file)));
        let places: Vec<_> = whole.map(|(place, _)| *place).collect();
        if let Some(place) = self.random.pick(&places) {
            let is_lost = self.random.percent(50);
            self.spoil_file(place, is_lost);
        }
    }

    /// The device of this file can find that out, and uploads again.
    pub fn spoil_file(&mut self, place: DeviceId, is_lost: bool) {
        self.oracle.count("file in storage spoiled");
        let file = self.storage.remove(&place).unwrap();
        self.oracle.spoiled(&file);
        self.stored_files_changed();
        if !is_lost {
            let damaged = self.damage(&file);
            self.storage.insert(place, damaged);
        }
        let what = if is_lost { "loses" } else { "damages" };
        let place = self.oracle.name(place);
        self.steps
            .push(format!("storage {what} the file of {place}"));
    }

    /// Cut off, or with one other bit. It still says that it is of this format version, or
    /// too little is left to say anything: this version can upload over it.
    pub fn damage(&mut self, file: &[u8]) -> Rc<[u8]> {
        let mut file = file.to_vec();
        if self.random.percent(25) || file.len() <= 7 {
            file.truncate(self.random.below(file.len().max(1)));
        } else {
            let at = self.random.below(file.len() - 7) + 7;
            file[at] ^= 1 << self.random.below(8);
        }
        // The same bit as the last time: it would be whole again.
        if self.oracle.files.contains_key(&tag(&file)) {
            file.pop();
        }
        file.into()
    }

    /// One of the uploads that are still on their way arrives.
    pub fn arrive_late(&mut self) {
        if self.late.is_empty() {
            return;
        }
        let at = self.random.below(self.late.len());
        let late = self.late.remove(at);
        let place = late.place;
        self.oracle.count("late upload");
        let sequence = read_header(&late.file).unwrap().sequence;
        let place_name = self.oracle.name(place);
        self.steps.push(format!(
            "the late upload of file {sequence} of {place_name} arrives"
        ));
        self.arrive(late);
    }

    // The list of steps, which is printed if a run fails.

    pub fn say(&mut self, device: usize, step: impl Into<String>) {
        let name = &self.devices[device].name;
        self.steps.push(format!("{name}: {}", step.into()));
    }

    /// Ends the run if something is wrong.
    pub fn must(&self, result: Result<(), String>) {
        if let Err(problem) = result {
            panic!("{}, seed {}: {problem}", self.profile.name, self.seed);
        }
    }
}

/// Prints how to run a seed again, and its steps, if it fails.
impl Drop for World {
    fn drop(&mut self) {
        static PRINTED: AtomicU32 = AtomicU32::new(0);
        if !std::thread::panicking() || PRINTED.fetch_add(1, Ordering::Relaxed) >= 3 {
            return;
        }
        let Self { seed, steps, .. } = self;
        let name = self.profile.name;
        // Printed at once, because other threads can fail at the same time.
        let mut text = format!("{name}, seed {seed}:\n");
        for (number, step) in steps.iter().enumerate() {
            text += &format!("  {number:3}  {step}\n");
        }
        println!(
            "{text}Again: Y3P_SIM={seed}:1 cargo nextest run -p y3p-core --test simulator {name}\n"
        );
    }
}
