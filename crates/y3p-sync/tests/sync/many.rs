//! Many devices with one vault, at random: they edit, sync, join, move and are removed, while the
//! network fails and the server is killed. No value that somebody saved may go, unless somebody who saw
//! it erased or cleared it, or it was only on a device that was removed. After a rest, all have the
//! same. `MANY_SECONDS` and `MANY_SEED` in the environment. The same seed gives other timing each time.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use y3p_client::{Problem, Stopped};
use y3p_core::{Answer, Edit, EntryId, EntryType, HistoryField, Report, Vault};
use y3p_sync::{Error, Left, Made, Move, NewPlace, Stop, Synced, Syncing};

use crate::tools::{Clock, Device, Fault, Lab, NOW, Server, TYPED, Wire, done, hash_quickly, text};

const PASSWORDS: HistoryField = HistoryField::Password;
/// An entry can only have so many versions.
const MOST_EDITS: usize = 8;
const FAULTS: u64 = 20;

/// Gives the same numbers for the same seed.
struct Dice(AtomicU64);

impl Dice {
    fn roll(&self) -> u64 {
        // The usual "splitmix64"
        let step = 0x9E37_79B9_7F4A_7C15_u64;
        let mut mixed = self.0.fetch_add(step, Ordering::SeqCst).wrapping_add(step);
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn below(&self, limit: u64) -> u64 {
        self.roll() % limit
    }

    fn chance(&self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&self, from: &'a [T]) -> &'a T {
        &from[usize::try_from(self.below(from.len().try_into().unwrap())).unwrap()]
    }

    fn wait(&self, most: u64) -> Duration {
        Duration::from_millis(self.below(most))
    }
}

type Values = BTreeSet<String>;

/// A device with its number.
type Member = (usize, Arc<Device>);

#[derive(Default)]
struct Book {
    devices: Vec<Member>,
    /// Those that were removed and have not noticed it.
    removed: Vec<Member>,
    /// Values that may go.
    gone: Values,
    all: Values,
    /// How often each entry was changed.
    edits: BTreeMap<String, usize>,
    /// What each device has in the storage, with the file.
    uploaded: BTreeMap<usize, (Values, Vec<u8>)>,
    /// What was typed on each.
    own: BTreeMap<usize, Values>,
    count: usize,
    /// Where the vault is on S3.
    folder: String,
    is_moving: bool,
    /// A place before, where the files stayed.
    left: Option<String>,
    were_removed: bool,
}

impl Book {
    fn is_removed(&self, number: usize) -> bool {
        self.removed.iter().any(|(one, _)| *one == number)
    }

    /// What was there before and is not any more, although nobody wanted that.
    fn lost(&self, before: &Values, after: &Values) -> Values {
        let lost = before.difference(after);
        lost.filter(|value| !self.gone.contains(*value))
            .cloned()
            .collect()
    }
}

struct World<'a> {
    dice: Arc<Dice>,
    wire: Arc<Wire>,
    clock: Clock,
    is_rough: Arc<AtomicBool>,
    faults: Arc<AtomicU64>,
    lab: Option<&'a Lab>,
    server: Option<Mutex<Server>>,
    book: Mutex<Book>,
}

fn name(device: &Device) -> String {
    let mut name = y3p_sync::device_name(device.device());
    name.truncate(4);
    name
}

fn try_change<T>(
    device: &Device,
    work: impl FnOnce(&mut Vault, &mut Clock) -> Result<T, y3p_core::Error>,
) -> Result<T, y3p_client::Error> {
    let mut client = device.vaults.0.lock().unwrap();
    client.change(device.id, None, work)
}

/// All values that a vault can still show, and what everybody has to agree about.
fn look(device: &Device) -> (Values, String) {
    device.change(|vault, _| {
        let (mut values, mut lines) = (Values::new(), vec![]);
        for entry in vault.list() {
            let versions = vault.reveal(entry.id, PASSWORDS)?;
            let mut shown: Vec<_> = versions
                .iter()
                .map(|one| (one.value.to_string(), one.current, one.conflicting))
                .collect();
            shown.sort();
            values.extend(versions.iter().map(|one| one.value.to_string()));
            let is_trashed = entry.in_trash.is_some();
            lines.push(format!("{} {is_trashed} {shown:?}", *entry.name));
        }
        lines.sort();
        Ok((values, lines.join("\n")))
    })
}

fn is_storage(error: &Error) -> bool {
    matches!(error, Error::Storage { .. })
}

/// It changed between two steps, because somebody typed.
fn is_core(error: &Error, core: y3p_core::Error) -> bool {
    *error == Error::Client(y3p_client::Error::Core(core))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Do {
    Add,
    Edit,
    Choose,
    Trash,
    Restore,
    Erase,
    Clear,
    Sync,
    SyncTogether,
    Join,
    Remove,
    LoseFile,
    Kill,
    Move,
    Rest,
}

const STEPS: [(Do, u64); 15] = [
    (Do::Add, 10),
    (Do::Edit, 25),
    (Do::Choose, 4),
    (Do::Trash, 6),
    (Do::Restore, 3),
    (Do::Erase, 5),
    (Do::Clear, 3),
    (Do::Sync, 40),
    (Do::SyncTogether, 8),
    (Do::Join, 6),
    (Do::Remove, 4),
    (Do::LoseFile, 1),
    (Do::Kill, 1),
    (Do::Move, 2),
    (Do::Rest, 2),
];

impl World<'_> {
    fn rough(&self) -> bool {
        self.is_rough.load(Ordering::SeqCst)
    }

    /// Gives how it was.
    fn set_rough(&self, is_rough: bool) -> bool {
        self.is_rough.swap(is_rough, Ordering::SeqCst)
    }

    fn book(&self) -> std::sync::MutexGuard<'_, Book> {
        self.book.lock().unwrap()
    }

    fn devices(&self) -> Vec<Member> {
        self.book().devices.clone()
    }

    fn all(&self) -> Vec<Member> {
        let book = self.book();
        book.devices.iter().chain(&book.removed).cloned().collect()
    }

    fn step(&self, what: Do) -> Option<String> {
        match what {
            Do::Add => Some(self.add(self.dice.pick(&self.all())).unwrap()),
            Do::Sync => Some(self.sync()),
            Do::SyncTogether => self.sync_together(),
            Do::Join => self.join(),
            Do::Remove => self.remove(),
            Do::LoseFile => self.lose_file(),
            Do::Kill => self.kill(),
            Do::Move => self.relocate(),
            Do::Rest => Some(self.rest()),
            what => self.change(what),
        }
    }

    fn new_value(&self, number: usize) -> String {
        let mut book = self.book();
        book.count += 1;
        let value = format!("value-{}", book.count);
        book.all.insert(value.clone());
        if book.is_removed(number) {
            book.gone.insert(value.clone());
        }
        book.own.entry(number).or_default().insert(value.clone());
        value
    }

    fn add(&self, (number, device): &Member) -> Result<String, y3p_client::Error> {
        let value = self.new_value(*number);
        let edits = vec![
            Edit::Name(text(&format!("entry of {value}"))),
            Edit::Password(text(&value)),
        ];
        let added = try_change(device, |vault, env| {
            vault.add_entry(env, EntryType::Password, edits)
        });
        if added.is_err() {
            // Nobody has saved it.
            self.book().gone.insert(value.clone());
        }
        added.map(|_| format!("{} adds {value}", name(device)))
    }

    /// Something with an entry, after which only what the user wanted may be gone from this vault.
    fn change(&self, what: Do) -> Option<String> {
        let all = self.all();
        let (number, device) = self.dice.pick(&all);
        let entries = device.change(|vault, _| Ok(vault.list()));
        let edits = self.book().edits.clone();
        let fitting: Vec<(EntryId, String)> = entries
            .iter()
            .filter(|entry| {
                let has_room = edits
                    .get(&**entry.name)
                    .is_none_or(|count| *count < MOST_EDITS);
                match what {
                    Do::Restore | Do::Erase => entry.in_trash.is_some(),
                    Do::Edit | Do::Choose => entry.in_trash.is_none() && has_room,
                    _ => entry.in_trash.is_none(),
                }
            })
            .map(|entry| (entry.id, entry.name.to_string()))
            .collect();
        if fitting.is_empty() {
            return None;
        }
        let (id, entry) = self.dice.pick(&fitting);
        let id = *id;
        let (before, _) = look(device);
        let versions = device.change(|vault, _| vault.reveal(id, PASSWORDS));
        let may_go: Values = versions
            .iter()
            .filter(|one| {
                what == Do::Erase || (what == Do::Clear && !one.current && !one.conflicting)
            })
            .map(|one| one.value.to_string())
            .collect();
        let mut said = format!("{}: {what:?} {entry}", name(device));
        if matches!(what, Do::Edit | Do::Choose) {
            *self.book().edits.entry(entry.clone()).or_default() += 1;
        }
        match what {
            Do::Edit => {
                let value = self.new_value(*number);
                said += &format!(" to {value}");
                device.edit(id, &value);
            }
            Do::Choose => {
                let stamp = self.dice.pick(&versions).stamp;
                device.change(|vault, env| vault.choose_version(env, id, PASSWORDS, stamp));
            }
            Do::Clear => device.change(|vault, env| vault.clear_history(env, id, PASSWORDS)),
            Do::Trash => device.change(|vault, env| vault.trash(env, id)),
            Do::Restore => device.change(|vault, env| vault.restore(env, id)),
            _ => device.change(|vault, env| vault.erase(env, id)),
        }
        let (after, _) = look(device);
        let mut book = self.book();
        let missing = book.lost(&before, &after);
        assert!(missing.is_subset(&may_go), "{said} took away {missing:?}");
        book.gone.extend(missing);
        Some(said)
    }

    /// Syncs, and gives any answer to what is asked.
    fn answered(
        &self,
        syncing: &Syncing<'_, crate::tools::Vaults>,
        run: impl Fn(&Syncing<'_, crate::tools::Vaults>) -> Result<Synced, Error>,
    ) -> Result<Synced, Error> {
        let synced = run(syncing)?;
        if !matches!(synced, Synced::Ask { .. }) {
            return Ok(synced);
        }
        let mut question = syncing.take_question()?.expect("nobody else asks");
        let mut answers = vec![];
        loop {
            match syncing.answer(&mut question, answers)? {
                Synced::Ask { entries, .. } => {
                    let pick = || *self.dice.pick(&[Answer::Accept, Answer::Keep]);
                    let given = entries.iter().map(|(id, removal)| (*id, *removal, pick()));
                    answers = given.collect();
                }
                synced => return Ok(synced),
            }
        }
    }

    /// One sync, which can be cut off. Whatever comes of it, nothing may be gone.
    fn sync_one(&self, member: &Member) -> String {
        let (number, device) = member;
        let (before, _) = look(device);
        let stop = Stop::default();
        let cut = (self.rough() && self.dice.chance(10)).then(|| self.dice.wait(60));
        // Somebody types while it runs.
        let typing = (self.rough() && self.dice.chance(15)).then(|| self.dice.wait(30));
        let result = thread::scope(|scope| {
            if let Some(wait) = cut {
                let stop = stop.clone();
                scope.spawn(move || {
                    thread::sleep(wait);
                    stop.stop();
                });
            }
            if let Some(wait) = typing {
                scope.spawn(move || {
                    thread::sleep(wait);
                    let typed = self.add(member);
                    // This sync may have just told the device that it was removed: then it takes no more edits.
                    let read_only = y3p_client::Error::Core(y3p_core::Error::ReadOnly);
                    let is_over = typed.as_ref().is_err_and(|error| *error == read_only);
                    assert!(typed.is_ok() || (is_over && self.book().is_removed(*number)));
                });
            }
            hash_quickly();
            let syncing = Syncing::new(device.app(), device.id, &stop).unwrap();
            self.answered(&syncing, |syncing| syncing.sync(NOW))
        });
        let (after, _) = look(device);
        let mut book = self.book();
        let own = book.own.get(number).cloned().unwrap_or_default();
        let missing = book.lost(&before.union(&own).cloned().collect(), &after);
        assert!(
            missing.is_empty(),
            "a sync of {} took away {missing:?}",
            name(device)
        );
        match result {
            Ok(Synced::Synced { is_uploaded, .. }) => {
                if is_uploaded && typing.is_none() {
                    book.uploaded.insert(*number, (after, device.saved()));
                }
                "synced".to_owned()
            }
            Ok(Synced::Stopped { why, .. }) => {
                let is_moved = why == Stopped::Moved
                    && (book.is_moving || (self.lab.is_some() && self.rough()));
                if !is_moved {
                    assert!(
                        why == Stopped::Removed && book.is_removed(*number),
                        "{why:?}"
                    );
                    book.removed.retain(|(one, _)| one != number);
                }
                "stopped".to_owned()
            }
            Ok(synced) => panic!("{synced:?}"),
            Err(error) => {
                let is_refused =
                    error.problem() == Some(Problem::Refused) && book.is_removed(*number);
                let passes = self.rough() && (is_storage(&error) || error == Error::Stopped);
                assert!(is_refused || passes, "{} {error:?}", name(device));
                if is_refused {
                    "refused".to_owned()
                } else if error == Error::Stopped {
                    "cut off".to_owned()
                } else {
                    format!("{error}")
                }
            }
        }
    }

    fn sync(&self) -> String {
        let all = self.all();
        let member = self.dice.pick(&all);
        let who = name(&member.1);
        let was_removed = self.book().is_removed(member.0);
        let said = self.sync_one(member);
        if was_removed && self.server.is_some() {
            assert!(
                !["synced", "stopped"].contains(&&*said),
                "{who} still has access"
            );
            if said == "refused" {
                self.book().removed.retain(|(one, _)| *one != member.0);
            }
        }
        format!("{who} syncs: {said}")
    }

    fn sync_together(&self) -> Option<String> {
        let devices = self.devices();
        (devices.len() > 1).then(|| format!("together: {:?}", self.sync_all(&devices, || {})))
    }

    fn sync_all(&self, devices: &[Member], meanwhile: impl FnOnce()) -> Vec<String> {
        thread::scope(|scope| {
            let all = devices.iter();
            let all: Vec<_> = all.map(|one| scope.spawn(|| self.sync_one(one))).collect();
            meanwhile();
            all.into_iter().map(|one| one.join().unwrap()).collect()
        })
    }

    fn join(&self) -> Option<String> {
        let devices = self.devices();
        if devices.len() >= 5 {
            return None;
        }
        let (number, from) = self.dice.pick(&devices);
        // It asks many questions, and stops at the first that fails.
        self.faults.store(4, Ordering::SeqCst);
        let (before, _) = self
            .book()
            .uploaded
            .get(number)
            .cloned()
            .unwrap_or_default();
        let joined = from
            .on(|sync| {
                self.answered(sync, |sync| sync.sync(NOW))
                    .and_then(|_| sync.pairing(TYPED))
            })
            .and_then(|code| {
                let Made::Done(code) = code else {
                    return Err(Problem::Busy.into());
                };
                let from = y3p_sync::JoinFrom::Pairing {
                    code: &code.code,
                    password: &code.password,
                };
                Device::join(&self.wire, &self.clock, from, TYPED, "Next")
            });
        self.faults.store(FAULTS, Ordering::SeqCst);
        match joined {
            Ok(device) => {
                let (values, _) = look(&device);
                let mut book = self.book();
                let missing = book.lost(&before, &values);
                // A storage that gives old answers can hide something, until the next sync.
                assert!(
                    missing.is_empty() || self.lab.is_some(),
                    "joined without {missing:?}"
                );
                book.count += 1;
                let said = format!("{} joins through {}", name(&device), name(from));
                let number = book.count;
                book.devices.push((number, Arc::new(device)));
                Some(said)
            }
            Err(error) => {
                let is_known = is_storage(&error)
                    || matches!(error, Error::Unread(_))
                    || is_core(&error, y3p_core::Error::StorageChanged)
                    // Somebody typed after the upload.
                    || is_core(&error, y3p_core::Error::InvalidValue);
                assert!(self.rough() && is_known, "{error:?}");
                Some(format!("joining fails: {error}"))
            }
        }
    }

    fn remove(&self) -> Option<String> {
        let devices = self.devices();
        if devices.len() < 4 {
            return None;
        }
        let other = self.dice.pick(&devices).clone();
        let others: Vec<_> = devices.into_iter().filter(|one| one.0 != other.0).collect();
        let (_, by) = self.dice.pick(&others);
        let id = other.1.device();
        let in_vault = || {
            let devices = by.change(|vault, _| Ok(vault.devices()));
            devices.into_iter().find(|one| one.id == id)
        };
        let is_known = in_vault().is_some();
        // On S3 nobody sees a device that never saved there, so nobody can remove it.
        if !is_known && self.lab.is_some() {
            return None;
        }
        // It uploads something at the same time.
        let is_racing = self.dice.chance(60);
        if is_racing {
            self.add(&other).unwrap();
        }
        let (own, _) = look(&other.1);
        {
            let mut book = self.book();
            book.devices = others.clone();
            book.removed.push(other.clone());
            book.were_removed = true;
        }
        let everywhere = || {
            let all = others.iter().map(|(_, device)| look(device).0);
            all.fold(Values::new(), |all, one| &all | &one)
        };
        // Whatever reached one of these is not only there.
        let spread = everywhere();
        // An old answer would hide what is there now. That is not what this is about.
        let was_rough = self.set_rough(self.rough() && self.lab.is_none());
        // Without conditions, an upload from before could still take the place of a later one.
        while self.lab.is_some() && self.wire.late.load(Ordering::SeqCst) > 0 {
            thread::sleep(Duration::from_millis(5));
        }
        let mut is_changed = thread::scope(|scope| {
            if is_racing {
                let (wait, other) = (self.dice.wait(60), &other);
                scope.spawn(move || {
                    thread::sleep(wait);
                    self.sync_one(other);
                });
            }
            let removed = self.until_done(|| {
                by.on(|sync| {
                    self.answered(sync, |sync| sync.sync(NOW))?;
                    sync.remove_devices(&[id].into(), None)
                })
            });
            let removed = done(removed);
            assert!(removed.unread.is_empty());
            let has_changed = !removed.changed.is_empty();
            assert!(!has_changed || (is_racing && self.server.is_none()));
            has_changed
        });
        if is_racing && self.server.is_none() {
            // It can have come after all. Then the next sync says so.
            self.set_rough(false);
            let synced = by.on(|sync| self.answered(sync, |sync| sync.sync(NOW)));
            if let Ok(Synced::Synced { reports, .. }) = synced {
                let is_change = |report: &Report| matches!(report, Report::RemovedDeviceChanged(_));
                is_changed |= reports.iter().any(is_change);
            }
        }
        self.set_rough(was_rough);
        // On our server its access has ended, whether the vault knows it or not.
        assert!(in_vault().map_or(!is_known, |one| one.removed));
        let (values, _) = look(by);
        let known = everywhere();
        let mut book = self.book();
        if !is_changed {
            // The user is told about it otherwise, and decides.
            let (uploaded, file) = book.uploaded.get(&other.0).cloned().unwrap_or_default();
            // A storage without conditions can have taken a late upload over it.
            let is_there = self.lab.is_none_or(|lab| {
                let found = Self::file_of(lab, &book, &other.1);
                found.is_some_and(|name| lab.object(&name) == file)
            });
            let missing = book.lost(&uploaded, &values);
            assert!(
                missing.is_empty() || !is_there,
                "{} removed {} without its {missing:?}",
                name(by),
                name(&other.1)
            );
        }
        let lost = book.lost(&spread, &known);
        assert!(lost.is_empty(), "removing took away {lost:?}");
        // What it had not uploaded is only there.
        book.gone.extend(own.difference(&known).cloned());
        Some(format!("{} removes {}", name(by), name(&other.1)))
    }

    fn file_of(lab: &Lab, book: &Book, device: &Device) -> Option<String> {
        let own = format!("{}.y3p", y3p_sync::device_name(device.device()));
        let mut objects = lab.objects(&format!("{}/", book.folder)).into_iter();
        objects.find(|name| name.ends_with(&own))
    }

    /// The storage loses a file. Its device notices it.
    fn lose_file(&self) -> Option<String> {
        let lab = self.lab?;
        let devices = self.devices();
        let (number, device) = self.dice.pick(&devices);
        let file = Self::file_of(lab, &self.book(), device)?;
        assert!(lab.lose(&file));
        self.book().uploaded.remove(number);
        Some(format!("the storage loses the file of {}", name(device)))
    }

    fn kill(&self) -> Option<String> {
        let server = self.server.as_ref()?;
        let said = self.sync_all(&self.devices(), || {
            thread::sleep(self.dice.wait(40));
            let mut server = server.lock().unwrap();
            server.kill();
            thread::sleep(self.dice.wait(40));
            server.run();
        });
        Some(format!("the server is killed: {said:?}"))
    }

    /// Again after everything that a bad network does, and in the end without one.
    fn until_done<T>(&self, run: impl Fn() -> Result<T, Error>) -> T {
        let was_rough = self.rough();
        let mut tries = 0;
        loop {
            if tries == 10 {
                self.set_rough(false);
            }
            match run() {
                Ok(done) => {
                    self.set_rough(was_rough);
                    return done;
                }
                Err(error) => assert!(is_storage(&error) && tries < 13, "{error:?}"),
            }
            tries += 1;
        }
    }

    /// To another folder, while the others go on. Then they follow, and the old files go.
    fn relocate(&self) -> Option<String> {
        let lab = self.lab?;
        let devices = self.devices();
        let (number, mover) = self.dice.pick(&devices);
        let others: Vec<_> = devices.iter().filter(|one| one.0 != *number).collect();
        let (folder, before, were_removed, left) = {
            let mut book = self.book();
            book.count += 1;
            // They would only hear that the vault has moved.
            book.removed.clear();
            let folder = format!("folder-{}", book.count);
            (
                folder,
                book.folder.clone(),
                book.were_removed,
                book.left.clone(),
            )
        };
        let go = |folder: &str| {
            mover.on(|sync| {
                self.answered(sync, |sync| sync.sync(NOW))?;
                sync.move_to(NewPlace::S3(lab.settings(folder)), TYPED)
            })
        };
        // Not to where old files still are.
        if let Some(left) = left.filter(|_| self.dice.chance(30)) {
            let moved = self.until_done(|| go(&left));
            assert!(matches!(moved, Move::NotEmpty | Move::Here(_)), "{moved:?}");
        }
        self.book().is_moving = true;
        let is_there = |device: &Device| {
            let found = device.on(|sync| sync.view()).unwrap().unwrap();
            found.state.old.is_some()
        };
        thread::scope(|scope| {
            scope.spawn(|| {
                self.until_done(|| {
                    if is_there(mover) {
                        return Ok(());
                    }
                    match go(&folder)? {
                        Move::Moved(_) | Move::Not(Synced::Ask { .. }) if is_there(mover) => Ok(()),
                        _ => Err(Problem::Busy.into()),
                    }
                });
            });
            if self.dice.chance(70) {
                for member in &others {
                    self.add(member).unwrap();
                    self.sync_one(member);
                }
            }
        });
        for member in &others {
            let device = &member.1;
            if self.dice.chance(50) {
                self.add(member).unwrap();
            }
            let code = self.until_done(|| {
                mover.on(|sync| {
                    self.answered(sync, |sync| sync.sync(NOW))?;
                    sync.update_code(None, TYPED)
                })
            });
            let code = done(code);
            self.until_done(|| {
                device.on(|sync| {
                    let update = sync.read_update(&code.code, &code.password)?;
                    if update.is_same {
                        return Ok(());
                    }
                    self.answered(sync, |sync| sync.follow(&update)).map(drop)?;
                    let update = sync.read_update(&code.code, &code.password)?;
                    if update.is_same {
                        Ok(())
                    } else {
                        Err(Problem::Busy.into())
                    }
                })
            });
        }
        {
            let mut book = self.book();
            book.folder.clone_from(&folder);
            book.were_removed = false;
            book.uploaded.clear();
        }
        let was_rough = self.set_rough(false);
        // What was late has arrived.
        thread::sleep(Duration::from_millis(150));
        for member in others
            .iter()
            .copied()
            .chain([&(*number, Arc::clone(mover))])
        {
            self.sync_one(member);
        }
        let is_emptied = self.dice.chance(50);
        let result = mover.on(|sync| sync.leave_old(is_emptied, false));
        let Ok(Left::Left(left)) = result else {
            panic!("the old place: {result:?}");
        };
        if is_emptied {
            // What a removed device still wrote stays.
            let there = lab.objects(&format!("{before}/")).len();
            assert_eq!(left, Some(there));
            assert!(there == 0 || were_removed);
        }
        self.set_rough(was_rough);
        let mut book = self.book();
        if !is_emptied {
            book.left = Some(before);
        }
        book.is_moving = false;
        Some(format!("{} moves the vault to {folder}", name(mover)))
    }

    /// Nothing fails any more: all devices must agree soon, and have everything.
    fn rest(&self) -> String {
        self.set_rough(false);
        thread::sleep(Duration::from_millis(150));
        self.book().removed.clear();
        let devices = self.devices();
        for round in 1.. {
            for member in &devices {
                self.sync_one(member);
            }
            let looks: Vec<_> = devices.iter().map(|(_, device)| look(device)).collect();
            if looks.iter().all(|one| one.1 == looks[0].1) {
                let book = self.book();
                let missing = book.lost(&book.all, &looks[0].0);
                assert!(missing.is_empty(), "nobody has {missing:?} any more");
                break;
            }
            assert!(round < 10, "they do not agree: {looks:#?}");
        }
        self.set_rough(true);
        format!("they rest: {} devices", devices.len())
    }
}

/// Says what was done before it failed.
struct Log {
    seed: u64,
    lines: Vec<String>,
}

impl Drop for Log {
    fn drop(&mut self) {
        let last = self.lines.len().saturating_sub(40);
        let Self { seed, lines } = self;
        println!(
            "MANY_SEED={seed}, {} steps:\n{}",
            lines.len(),
            lines[last..].join("\n")
        );
    }
}

fn number(name: &str) -> Option<u64> {
    std::env::var(name).ok().map(|text| text.parse().unwrap())
}

fn play(lab: Option<&Lab>) {
    let seed = number("MANY_SEED").unwrap_or_else(|| y3p_core::Env::now_ms(&y3p_client::System));
    let length = Duration::from_secs(number("MANY_SECONDS").unwrap_or(15));
    let (dice, wire) = (Arc::new(Dice(AtomicU64::new(seed))), Arc::new(Wire::new()));
    let (is_rough, faults) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicU64::new(FAULTS)),
    );
    {
        let (dice, is_rough, faults) = (
            Arc::clone(&dice),
            Arc::clone(&is_rough),
            Arc::clone(&faults),
        );
        let gives_old = lab.is_some();
        wire.fault(move |_| {
            if !is_rough.load(Ordering::SeqCst) || !dice.chance(faults.load(Ordering::SeqCst)) {
                return Fault::None;
            }
            match dice.below(5) {
                0 => Fault::Busy,
                1 => Fault::CutBefore,
                2 => Fault::CutAfter,
                3 => Fault::Late(dice.wait(100)),
                _ if gives_old => Fault::Old,
                _ => Fault::None,
            }
        });
    }
    let clock = Clock::default();
    let server = lab.is_none().then(|| Server::start(&clock));
    let (first, _) = Device::first(&wire, &clock);
    let on_server = server.as_ref().map(Server::place);
    let place = on_server.or_else(|| Some(NewPlace::S3(lab?.settings("y3p"))));
    let place = place.unwrap();
    first.on(|sync| sync.connect(place, TYPED)).unwrap();
    let world = World {
        dice,
        wire,
        clock,
        is_rough,
        faults,
        lab,
        server: server.map(Mutex::new),
        book: Mutex::new(Book {
            devices: vec![(0, Arc::new(first))],
            folder: "y3p".to_owned(),
            ..Book::default()
        }),
    };
    world.join();
    world.join();
    world.set_rough(true);
    let mut log = Log {
        seed,
        lines: vec![],
    };
    let all: u64 = STEPS.iter().map(|(_, weight)| weight).sum();
    let start = Instant::now();
    while start.elapsed() < length {
        let mut at = world.dice.below(all);
        let (what, _) = STEPS
            .iter()
            .find(|(_, weight)| {
                let is_it = at < *weight;
                at = at.saturating_sub(*weight);
                is_it
            })
            .unwrap();
        log.lines.extend(world.step(*what));
    }
    log.lines.push(world.rest());
    assert!(log.lines.len() > 1);
}

#[test]
fn no_value_is_lost_on_our_server() {
    play(None);
}

#[test]
fn no_value_is_lost_on_s3() {
    play(Some(&Lab::start()));
}

#[test]
fn no_value_is_lost_on_an_s3_without_conditions() {
    let lab = Lab::start();
    lab.set(&serde_json::json!({ "conditions": false }));
    play(Some(&lab));
}
