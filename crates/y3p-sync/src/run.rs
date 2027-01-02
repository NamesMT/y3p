//! Rounds and uploads: `spec/sync.md`, section 5, and `spec/merging.md`, sections 7 to 9.

use std::collections::{BTreeMap, BTreeSet};

use y3p_client::{KnownFile, Outcome, Place, Problem, Stopped};
use y3p_core::{Answer, DeviceId, EntryId, EntryRemoval, Env, RemovedEntries, Report};

use crate::http::{MAX_FILE, Result, hex, sum};
use crate::lock::{Lock, What, try_lock};
use crate::merge::{
    Given, Merged, ReadFile, Round, Start, Upload, finish_upload, merge_files, old_now, set_login,
    start, start_upload, sync_now,
};
use crate::place::{ask_for_access, is_server, server_of, storage_of};
use crate::storage::{Expected, Info, Storage};
use crate::time::{DAY, HOUR};
use crate::{Devices, Error, Syncing, Vaults, notes};

/// Of one round. The next one takes the rest. Merging holds up everybody who wants the open vaults.
const MOST_AT_ONCE: usize = 8 * 1024 * 1024;

/// What a sync came to.
#[derive(Debug)]
pub enum Synced {
    /// The vault is not synced.
    Off,
    Synced {
        /// The storage has all that is here. Otherwise it lacks only what others have uploaded already, or
        /// it does not keep what it gets, and a later sync tries again.
        is_uploaded: bool,
        /// The storage lost the file of this device, again.
        is_lost: bool,
        /// The devices whose files could not be downloaded. All others are merged.
        unread: BTreeSet<DeviceId>,
        reports: Vec<Report>,
    },
    /// The user has to say which of these entries stay: see [`Syncing::take_question`]. None if
    /// somebody asks the user already, whom nobody may get ahead of.
    Ask {
        entries: RemovedEntries,
        /// The ones that the user wants to keep do not fit. Their removal has to be accepted, or this goes
        /// no further.
        too_large: bool,
    },
    Stopped {
        why: Stopped,
        reports: Vec<Report>,
    },
}

/// What a sync is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wish {
    /// The user asked, or an edit was saved. Otherwise changes that only came from others wait.
    pub upload: bool,
    /// What is not uploaded yet only came from others: known from the last sync.
    pub only_others: bool,
}

/// While the user is asked which entries stay, or whether a removed device is trusted. No other round of
/// this vault ends before this is dropped. It has all answers until then.
pub struct Question {
    _lock: Lock,
    database: std::path::PathBuf,
    vault: y3p_core::VaultId,
    given: Given,
}

/// How a sync differs from a usual one.
#[derive(Clone, Copy, Default)]
struct How<'a> {
    wish: Wish,
    /// Only from who asks the user. It also reads the place that the vault has left, because the question
    /// can be about that.
    given: Option<&'a Given>,
    /// Reads that place now, and gives an error if not all of it can be merged.
    old: bool,
}

impl<V: Vaults> Syncing<'_, V> {
    /// One sync: rounds until all files are merged, and then an upload if there is something to upload.
    ///
    /// # Errors
    ///
    /// Why it could not go on. What was merged until then is saved.
    pub fn sync(&self, wish: Wish) -> Result<Synced> {
        self.run(How {
            wish,
            ..How::default()
        })
    }

    /// The same for what the user has asked for. `old`: it also reads all of the place that the vault has
    /// left, or gives an error.
    pub(crate) fn sync_now(&self, old: bool) -> Result<Synced> {
        let wish = Wish {
            upload: true,
            only_others: false,
        };
        self.run(How {
            wish,
            given: None,
            old,
        })
    }

    /// Syncs until the storage has given back what it got.
    pub(crate) fn read_back(&self) -> Result<Synced> {
        let mut all = vec![];
        for _ in 0..4 {
            // The second one reads the own file back.
            let mut synced = self.sync_now(false)?;
            let Synced::Synced { reports, .. } = &mut synced else {
                return Ok(synced);
            };
            all.append(reports);
            let is_read_back = self
                .save(|saving| Ok(saving.sync.as_ref().is_some_and(|sync| sync.is_read_back())))?;
            if is_read_back {
                *reports = all;
                return Ok(synced);
            }
        }
        // The storage does not keep what it gets.
        Err(Problem::Busy.into())
    }

    /// Before the user is asked. Then [`Syncing::answer`] says what about. `None` if somebody asks already:
    /// a new round would not have to ask again, and the entries would go.
    ///
    /// # Errors
    ///
    /// Those of the system.
    pub fn take_question(&self) -> Result<Option<Question>> {
        let lock = try_lock(&self.database, self.id, What::Question)?;
        Ok(lock.map(|lock| Question {
            _lock: lock,
            database: self.database.clone(),
            vault: self.id,
            given: Given::default(),
        }))
    }

    /// A sync with these answers, and all from before. Without one, it gives the entries to ask about.
    ///
    /// # Errors
    ///
    /// As [`Syncing::sync`]. The answers stay.
    pub fn answer(
        &self,
        question: &mut Question,
        answers: impl IntoIterator<Item = (EntryId, EntryRemoval, Answer)>,
    ) -> Result<Synced> {
        self.check_question(question)?;
        let answers = answers.into_iter();
        let answers = answers.map(|(id, removal, answer)| (id, (removal, answer)));
        question.given.entries.extend(answers);
        self.answered(question)
    }

    /// Takes over what these removed devices saved after they were removed.
    ///
    /// # Errors
    ///
    /// As [`Syncing::sync`].
    pub fn trust(
        &self,
        question: &mut Question,
        devices: impl IntoIterator<Item = DeviceId>,
    ) -> Result<Synced> {
        self.check_question(question)?;
        question.given.trusted.extend(devices);
        self.answered(question)
    }

    fn check_question(&self, question: &Question) -> Result<()> {
        if question.vault != self.id || question.database != self.database {
            return Err(Error::Changed);
        }
        Ok(())
    }

    fn answered(&self, question: &Question) -> Result<Synced> {
        self.run(How {
            wish: Wish {
                upload: true,
                only_others: false,
            },
            given: Some(&question.given),
            old: false,
        })
    }

    fn run(&self, how: How<'_>) -> Result<Synced> {
        let _lock = self.lock()?;
        let is_asked =
            || Ok::<_, Error>(try_lock(&self.database, self.id, What::Question)?.is_none());
        let synced = if how.given.is_none() && is_asked()? {
            Ok(Synced::Ask {
                entries: RemovedEntries::new(),
                too_large: false,
            })
        } else {
            self.save(start)?.map_or(Ok(Synced::Off), |start| {
                Run {
                    syncing: self,
                    how,
                    start,
                    unread: Devices::new(),
                    reports: vec![],
                    lacks_own: false,
                    lacks_others: false,
                    has_old: false,
                }
                .run()
            })
        };
        self.remember(&synced)?;
        synced
    }

    /// For the screens.
    fn remember(&self, synced: &Result<Synced>) -> Result<()> {
        let outcome = match synced {
            Ok(Synced::Off) => return Ok(()),
            Ok(Synced::Synced { is_lost: true, .. }) => Outcome::Waiting,
            Ok(Synced::Synced { unread, .. }) if !unread.is_empty() => {
                Outcome::Partly(unread.clone())
            }
            Ok(Synced::Synced { .. }) => Outcome::Synced,
            Ok(Synced::Ask { .. }) => Outcome::Asks,
            Ok(Synced::Stopped { why, .. }) => Outcome::Stopped(*why),
            Err(Error::Storage { problem, .. }) => Outcome::Failed(*problem),
            // That says nothing about the storage, and the vault can be locked.
            Err(_) => return Ok(()),
        };
        self.save(|saving| {
            let (own, now) = (saving.vault.device(), saving.env.now_ms());
            let Some(sync) = &mut saving.sync else {
                return Ok(());
            };
            if let Ok(Synced::Synced {
                reports, unread, ..
            }) = synced
            {
                notes::add(&mut sync.notes, reports, Some(unread), own);
            }
            if outcome == Outcome::Synced {
                sync.synced_at_ms = Some(now);
            }
            sync.last = Some(outcome);
            Ok(())
        })
    }
}

fn is_about_loss(report: &Report) -> bool {
    matches!(
        report,
        Report::Missing(_)
            | Report::OlderThanKnown(_)
            | Report::DifferentThanKnown(_)
            | Report::Unreadable(_)
    )
}

/// The device whose file a report is about.
fn about(report: &Report) -> Option<DeviceId> {
    match *report {
        Report::Unreadable(device)
        | Report::NotRecognised(device)
        | Report::NeedsNewerVersion(device)
        | Report::OlderThanKnown(device)
        | Report::DifferentThanKnown(device)
        | Report::Missing(device)
        | Report::RemovedDeviceChanged(device)
        | Report::Moved { device, .. } => Some(device),
        _ => None,
    }
}

/// A day later it is read again, whatever the storage says.
fn is_known(known: &BTreeMap<DeviceId, KnownFile>, file: &Info, now: u64) -> bool {
    known.get(&file.device).is_some_and(|known| {
        let age = now.checked_sub(known.at_ms);
        !file.tag.is_empty() && known.tag == file.tag && age.is_some_and(|age| age < DAY)
    })
}

/// A time that was planned for within an hour. A clock that was set back does not make it later.
pub(crate) fn is_due(due: u64, now: u64) -> bool {
    due <= now || due > now.saturating_add(HOUR)
}

/// What the rounds of a sync have read so far.
#[derive(Default)]
struct Seen {
    /// The tag in the list of each file that was read. So each is read once, whatever the storage says
    /// about it.
    tags: BTreeMap<DeviceId, String>,
    /// Listed, but not there. That can be a coincidence, but only once.
    gone: Devices,
    /// Could not be downloaded.
    unread: Devices,
}

/// One sync.
struct Run<'a, V: Vaults> {
    syncing: &'a Syncing<'a, V>,
    how: How<'a>,
    /// As of the last step
    start: Start,
    /// Files of other devices that could not be downloaded.
    unread: Devices,
    /// What was found out in all rounds of this sync.
    reports: Vec<Report>,
    lacks_own: bool,
    /// Files of others are not in the list.
    lacks_others: bool,
    /// Something came from the place that the vault has left. Nobody may have that here yet.
    has_old: bool,
}

/// What ends a sync before it is through.
type End = Option<Synced>;

impl<V: Vaults> Run<'_, V> {
    fn run(mut self) -> Result<Synced> {
        self.ask_for_access()?;
        // For good. Nobody needs what the others save.
        if self.start.is_removed {
            return Ok(Synced::Stopped {
                why: Stopped::Removed,
                reports: vec![],
            });
        }
        if let Some(end) = self.visit_old()? {
            return Ok(end);
        }
        let needed = self.start.needs_upload;
        let of_old = self.reports.len();
        if let Some(end) = self.rounds()? {
            return Ok(end);
        }
        self.end_old_access()?;
        let own = self.start.device;
        let of_own = self.reports.iter().skip(of_old);
        let of_own: Vec<_> = of_own
            .filter(|report| **report == Report::StorageWentBack || about(report) == Some(own))
            .collect();
        // Nobody but this device may write over it, and it does not know what is in it.
        if of_own.iter().any(|report| {
            matches!(
                report,
                Report::NeedsNewerVersion(_) | Report::NotRecognised(_)
            )
        }) {
            return Ok(self.stop(Stopped::NewerVersion));
        }
        let is_lost = self.lacks_own || !of_own.is_empty();
        // Nothing was missing in the storage before, so what is new came from there. But not if it lost the
        // own file: then the core says when it gets it again, because it can lose it every time. And not if
        // a file of the others is gone or damaged: then nobody may have there what came from it.
        let Wish {
            upload,
            only_others,
        } = self.how.wish;
        let is_only_from_others = (!needed || (only_others && !self.has_old))
            && !upload
            && !is_lost
            && !self.lacks_others
            && !self.reports.iter().any(is_about_loss);
        self.upload(is_only_from_others, is_lost)
    }

    fn stop(&mut self, why: Stopped) -> Synced {
        Synced::Stopped {
            why,
            reports: std::mem::take(&mut self.reports),
        }
    }

    /// Looks at what is saved now.
    fn look_again(&mut self) -> Result<()> {
        self.syncing.stop.check()?;
        self.start = self.syncing.save(start)?.ok_or(Error::Changed)?;
        // The vault may have been locked meanwhile.
        self.syncing.stop.check()
    }

    fn storage(&self) -> Result<Box<dyn Storage + '_>> {
        storage_of(&self.start.place, self.syncing.id, self.syncing.net())
    }

    fn now(&self) -> u64 {
        self.syncing.env.now_ms()
    }

    fn ask_for_access(&mut self) -> Result<()> {
        // A copy of this device gets a new id, which needs access too.
        let Place::Server {
            address,
            token,
            first: Some(first),
        } = &self.start.place
        else {
            return Ok(());
        };
        let syncing = self.syncing;
        let device = (self.start.device, &***token);
        ask_for_access(syncing.net(), address, first, syncing.id, device)?;
        let known = Place::Server {
            address: address.clone(),
            token: token.clone(),
            first: None,
        };
        // A code is used up, so from now on this login is all there is.
        let id = self.start.sync.id;
        syncing.save(|saving| set_login(saving, id, &known))?;
        self.look_again()
    }

    /// After the vault has moved: takes over what others have saved in the old place, and says there that it
    /// moved. From then on, they keep what is new until they follow. So it is read again only if `how.old`
    /// asks for that.
    fn visit_old(&mut self) -> Result<End> {
        if self.start.sync.old.is_none() {
            return Ok(None);
        }
        let now = self.now();
        // Not before the new place has everything.
        let wants_notice = |start: &Start| {
            let due = start.sync.old.as_ref().and_then(|old| old.notice_due_ms);
            due.is_some_and(|due| is_due(due, now))
                && !start.needs_upload
                && start.sync.is_read_back()
        };
        if !self.how.old && self.how.given.is_none() && !wants_notice(&self.start) {
            return Ok(None);
        }
        let visited = (|| {
            if let Some(end) = self.old_rounds()? {
                return Ok(Some(end));
            }
            if wants_notice(&self.start) {
                let syncing = self.syncing;
                let place = self.start.old.as_ref().ok_or(Error::Changed)?;
                let storage = storage_of(place, syncing.id, syncing.net())?;
                syncing.leave_notice(self.start.sync.id, &*storage, self.start.device)?;
                drop(storage);
                self.look_again()?;
            }
            Ok(None)
        })();
        match visited {
            // The new place does not wait for the old one.
            Err(Error::Storage { problem, .. }) if !self.how.old => {
                // Then nobody can leave a notice there any more.
                let is_over = matches!(problem, Problem::Refused | Problem::Gone);
                let id = self.start.sync.id;
                self.syncing.save(|saving| {
                    let due = &mut old_now(saving, id)?.notice_due_ms;
                    *due = due.and((!is_over).then(|| now.saturating_add(HOUR)));
                    Ok(())
                })?;
                self.look_again()?;
                Ok(None)
            }
            visited => visited,
        }
    }

    /// Another device can have removed one, and only this one can end its access to the old server. Until
    /// then, whoever has that device can add others there, and those who have not followed take over what
    /// these save.
    fn end_old_access(&mut self) -> Result<()> {
        let (Some(old), Some(place)) = (&self.start.sync.old, &self.start.old) else {
            return Ok(());
        };
        if !is_server(place) {
            return Ok(());
        }
        let now = self.now();
        let in_vault = self.syncing.in_vault()?;
        let removed = in_vault.iter().filter(|(_, removed)| **removed);
        let removed: Devices = removed.map(|(id, _)| *id).collect();
        if removed.is_subset(&old.ended) || !is_due(old.end_due_ms, now) {
            return Ok(());
        }
        let is_over = match self.end_access() {
            Ok(_) => true,
            // Nobody lets this device in any more.
            Err(Error::Storage { problem, .. }) => problem == Problem::Refused,
            Err(error) => return Err(error),
        };
        let id = self.start.sync.id;
        self.syncing.save(|saving| {
            let old = old_now(saving, id)?;
            if is_over {
                old.ended = removed;
                old.end_due_ms = 0;
            } else {
                old.end_due_ms = now.saturating_add(HOUR);
            }
            Ok(())
        })?;
        self.look_again()
    }

    /// At the old server. Gives who still has access.
    fn end_access(&mut self) -> Result<Devices> {
        let syncing = self.syncing;
        let allowed = syncing.end_old_access_of(&self.start, &syncing.in_vault()?)?;
        self.look_again()?;
        Ok(allowed)
    }

    fn old_rounds(&mut self) -> Result<End> {
        let mut seen = Seen::default();
        for again in 0_usize.. {
            // Whoever removed them, and also if that failed before.
            let is_at_server = self.start.old.as_ref().is_some_and(is_server);
            let allowed = if is_at_server {
                Some(self.end_access()?)
            } else {
                None
            };
            let in_vault = self.syncing.in_vault()?;
            let Start { sync, device, .. } = &self.start;
            let (own, old) = (*device, sync.old.as_ref().ok_or(Error::Changed)?);
            let place = self.start.old.as_ref().ok_or(Error::Changed)?;
            let storage = storage_of(place, self.syncing.id, self.syncing.net())?;
            // Who has no access any more, and is not in the vault: a removed device can have let it in.
            let is_readable = |id: &DeviceId| {
                let is_allowed = allowed.as_ref().is_none_or(|allowed| allowed.contains(id));
                !old.strangers.contains(id)
                    && (is_allowed || old.readers.contains(id) || in_vault.contains_key(id))
            };
            let mut list = storage.list()?.files;
            list.retain(|file| is_readable(&file.device));
            let count = list.len();
            let has_own = list.iter().any(|file| file.device == own);
            list.retain(|file| file.device != own);
            let (mut files, is_whole) = self.read(&*storage, list, &old.known, &mut seen)?;
            // Only a copy of this device can have saved one that this vault does not know. If it is of a later
            // version, the round says so.
            let stored = if has_own { storage.get(own)? } else { None };
            drop(storage);
            if let Some(stored) = stored {
                let bytes = &stored.bytes;
                let is_own = self.syncing.save(|saving| {
                    let check = saving.vault.check_before_upload(Some(bytes))?;
                    Ok(matches!(check, y3p_core::UploadCheck::Continue(_)))
                })?;
                if !is_own {
                    files.push(ReadFile {
                        device: own,
                        bytes: stored.bytes,
                        tag: stored.tag,
                    });
                }
            }
            if !files.is_empty() {
                let (merged, reports) = self.merge(&files, None, None)?;
                self.reports.extend(&reports);
                self.has_old = true;
                let is_new_device = matches!(merged, Merged::NewDevice);
                if let Some(end) = self.end_of(merged, &reports) {
                    return Ok(Some(end));
                }
                self.look_again()?;
                if is_new_device {
                    continue;
                }
            }
            if is_whole {
                break;
            }
            if again >= count.saturating_add(20) {
                return Err(Problem::Busy.into());
            }
        }
        // The notice waits for them: whoever has seen it uploads nothing more there.
        if seen.unread.is_empty() {
            Ok(None)
        } else {
            Err(Problem::Conflict.into())
        }
    }

    fn merge(
        &self,
        files: &[ReadFile],
        listed: Option<&Devices>,
        ahead_ms: Option<i64>,
    ) -> Result<(Merged, Vec<Report>)> {
        let round = Round {
            files,
            listed,
            ahead_ms,
            given: self.how.given,
        };
        let id = self.start.sync.id;
        self.syncing.save(|saving| merge_files(saving, id, &round))
    }

    /// Rounds until every file was read.
    fn rounds(&mut self) -> Result<End> {
        let mut seen = Seen::default();
        // Only the round that notices it says so.
        let mut is_lost = false;
        for again in 0_usize.. {
            let storage = self.storage()?;
            let list = storage.list()?;
            let now = self.now();
            let ahead = list
                .time_ms
                .and_then(|time| i64::try_from(i128::from(time).checked_sub(now.into())?).ok());
            let listed: Devices = list.files.iter().map(|file| file.device).collect();
            let own = self.start.device;
            let known = &self.start.sync.known;
            let (files, is_whole) = self.read(&*storage, list.files, known, &mut seen)?;
            drop(storage);
            self.lacks_own = !listed.contains(&own);
            let (merged, mut reports) = self.merge(&files, Some(&listed), ahead)?;
            let is_missing = |report: &Report| matches!(report, Report::Missing(_));
            let missing = reports.extract_if(.., |report| is_missing(report));
            let missing: Vec<_> = missing.collect();
            is_lost |= missing.contains(&Report::Missing(own));
            self.reports.extend(&reports);
            // Only the last round knows what is missing: a file that is not read yet can say that its device
            // was removed.
            if is_whole {
                if is_lost && self.lacks_own {
                    self.reports.push(Report::Missing(own));
                }
                let others = missing
                    .into_iter()
                    .filter(|report| *report != Report::Missing(own));
                let others: Vec<_> = others.collect();
                self.lacks_others = !others.is_empty();
                if seen.unread.is_empty() {
                    self.reports.extend(others);
                }
            }
            let is_new_device = matches!(merged, Merged::NewDevice);
            if let Some(end) = self.end_of(merged, &reports) {
                return Ok(Some(end));
            }
            // Also after a new id: the storage may need to know it first.
            self.look_again()?;
            self.ask_for_access()?;
            if is_whole && !is_new_device {
                break;
            }
            // Each round reads one file or more. Only files that change all the time would keep this going for
            // ever.
            if again >= listed.len().saturating_add(20) {
                return Err(Problem::Busy.into());
            }
        }
        self.unread = seen.unread;
        Ok(None)
    }

    fn end_of(&mut self, merged: Merged, reports: &[Report]) -> End {
        match merged {
            Merged::Ask { entries, too_large } => return Some(Synced::Ask { entries, too_large }),
            Merged::Removed => return Some(self.stop(Stopped::Removed)),
            Merged::Refused => return Some(self.stop(Stopped::TooLargeTogether)),
            Merged::Complete | Merged::NewDevice => {}
        }
        let mut kinds = reports.iter().filter_map(|report| match report {
            Report::Moved { kind, .. } => Some(*kind),
            _ => None,
        });
        let first = kinds.next()?;
        Some(self.stop(if first == 2 || kinds.any(|kind| kind == 2) {
            Stopped::FreshKeys
        } else {
            Stopped::Moved
        }))
    }

    /// Downloads what is not merged yet: the own file first, then those that waited longest. Also says
    /// whether that were all.
    fn read(
        &self,
        storage: &dyn Storage,
        mut list: Vec<Info>,
        known: &BTreeMap<DeviceId, KnownFile>,
        seen: &mut Seen,
    ) -> Result<(Vec<ReadFile>, bool)> {
        let (own, now) = (self.start.device, self.now());
        list.retain(|file| {
            seen.tags.get(&file.device) != Some(&file.tag)
                && !seen.unread.contains(&file.device)
                && !is_known(known, file, now)
        });
        list.sort_by_key(|file| {
            let at = known.get(&file.device).map_or(0, |known| known.at_ms);
            (file.device != own, at)
        });
        let mut files: Vec<ReadFile> = vec![];
        let mut size = 0_usize;
        let mut is_whole = true;
        for Info {
            device,
            size: expected,
            tag,
            ..
        } in list
        {
            let expected = usize::try_from(expected).unwrap_or(MAX_FILE).min(MAX_FILE);
            if !files.is_empty() && size.saturating_add(expected) > MOST_AT_ONCE {
                is_whole = false;
                break;
            }
            match storage.get(device) {
                Ok(Some(file)) => {
                    size = size.saturating_add(file.bytes.len());
                    seen.tags.insert(device, tag);
                    files.push(ReadFile {
                        device,
                        // Some services give none. This one never says that a file is the same in the list, but
                        // later before it is deleted.
                        tag: if file.tag.is_empty() {
                            hex(&sum(&file.bytes))
                        } else {
                            file.tag
                        },
                        bytes: file.bytes,
                    });
                }
                // It went after the list was made, or the storage always says so.
                Ok(None) => {
                    if seen.gone.insert(device) {
                        is_whole = false;
                    } else if device != own {
                        seen.unread.insert(device);
                    }
                }
                // The others do not wait for it. If the storage as a whole has a problem, the upload says so.
                Err(Error::Storage { .. }) if device != own => {
                    seen.unread.insert(device);
                }
                Err(error) => return Err(error),
            }
        }
        Ok((files, is_whole))
    }

    fn upload(mut self, is_only_from_others: bool, is_lost: bool) -> Result<Synced> {
        let is_asked = self.how.wish.upload;
        let mut is_uploaded = !self.start.needs_upload;
        if is_uploaded || is_only_from_others {
            return Ok(self.done(is_uploaded, is_lost));
        }
        for _ in 0..5 {
            let Start { sync, device, .. } = &self.start;
            let (id, device) = (sync.id, *device);
            let stored = self.storage()?.get(device)?;
            let bytes = stored.as_ref().map(|stored| &*stored.bytes);
            let syncing = self.syncing;
            let upload = syncing.save(|saving| start_upload(saving, id, bytes, is_asked))?;
            let (file, started) = match upload {
                Upload::Start(file, started) => (file, started),
                Upload::No => {
                    is_uploaded = true;
                    break;
                }
                Upload::Later => break,
                Upload::Again => continue,
                Upload::TooLarge => return Ok(self.stop(Stopped::TooLarge)),
                Upload::Removed => return Ok(self.stop(Stopped::Removed)),
                Upload::NewerVersion => return Ok(self.stop(Stopped::NewerVersion)),
                Upload::RoundFirst => {
                    if let Some(end) = self.rounds()? {
                        return Ok(end);
                    }
                    continue;
                }
            };
            let expected = match &stored {
                Some(stored) => Expected::Tag(&stored.tag),
                None => Expected::Nothing,
            };
            match self.storage()?.put(device, &file, expected) {
                Ok(()) => {}
                // A copy of this device was faster, or the answer to an earlier try got lost.
                Err(error) if error.is(Problem::Conflict) => continue,
                Err(error) => return Err(error),
            }
            syncing.save(|saving| finish_upload(saving, id, &started))?;
            return Ok(self.done(true, is_lost));
        }
        if is_uploaded || !is_asked {
            return Ok(self.done(is_uploaded, is_lost));
        }
        Err(Problem::Busy.into())
    }

    fn done(self, is_uploaded: bool, is_lost: bool) -> Synced {
        Synced::Synced {
            is_uploaded,
            is_lost: !is_uploaded && is_lost,
            unread: self.unread,
            reports: self.reports,
        }
    }
}

impl<V: Vaults> Syncing<'_, V> {
    /// Ends the access of the removed devices at the old server, and of whom they let in. Gives who still
    /// has access. `in_vault`: whether each device was removed.
    pub(crate) fn end_old_access_of(
        &self,
        start: &Start,
        in_vault: &BTreeMap<DeviceId, bool>,
    ) -> Result<Devices> {
        let place = start.old.as_ref().ok_or(Error::Changed)?;
        let id = start.sync.id;
        server_of(place, self.id, self.net())?.end_access_of_removed(in_vault, |strangers| {
            self.save(|saving| {
                old_now(saving, id)?.strangers.extend(strangers);
                Ok(())
            })
        })
    }

    /// Whether a removed device let this one in at the old server.
    pub(crate) fn is_stranger(&self, id: [u8; 16], device: DeviceId) -> Result<bool> {
        self.save(|saving| {
            let old = sync_now(saving, id)?.old.as_ref();
            Ok(old.is_some_and(|old| old.strangers.contains(&device)))
        })
    }
}
