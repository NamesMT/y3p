//! Who has the vault, and ending that. Everything here was asked for by the user, and can be asked for
//! again after it was cut off at any moment.

use std::collections::{BTreeMap, BTreeSet};

use y3p_client::{KnownFile, Place, Problem, Stopped, Typed};
use y3p_core::{DeviceId, OldSlots, Report, UploadCheck};
use zeroize::Zeroizing;

use crate::http::{Result, hex, sum};
use crate::merge::{Start, old_now, start, sync_now};
use crate::place::{is_server, server_of, storage_of};
use crate::server::{MOST_ENDINGS, Member};
use crate::storage::Storage;
use crate::{Devices, Error, Made, Synced, Syncing, Vaults};

/// A device that has the vault, or could get it from the storage.
#[derive(Clone)]
pub struct Device {
    pub id: DeviceId,
    /// `None`: this vault does not know the device. It has access all the same.
    pub name: Option<Zeroizing<String>>,
    pub is_this: bool,
    /// Another device or this one has removed it, but it still has access.
    pub is_removed: bool,
    pub added_ms: Option<u64>,
    /// When it last asked the server, or last saved its file elsewhere.
    pub seen_ms: Option<u64>,
    /// On our server, the device whose code it used.
    pub added_by: Option<DeviceId>,
    /// That one has no access any more, so it can have come in through any other one.
    pub lost_adder: Option<LostAdder>,
    pub has_file: bool,
    /// Whether its file still opens with a password or kit that was replaced. `None`: nobody could read
    /// it.
    pub old: Option<OldSlots>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LostAdder {
    /// The vault knows it, also if it was removed.
    Known,
    Unknown,
}

/// What removing devices came to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Removed {
    /// They saved something since that was not taken over: see [`Syncing::trust`].
    pub changed: BTreeSet<DeviceId>,
    /// Their last files could not be read.
    pub unread: BTreeSet<DeviceId>,
}

/// Sync is over for all devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoppedAll {
    /// So many files are still in the storage.
    pub left: usize,
}

/// A sync that came to its end.
pub(crate) struct Whole {
    pub unread: Devices,
    pub reports: Vec<Report>,
}

/// Our server deletes everything at once, also what only a later version knows.
pub(crate) const NEWER: Synced = Synced::Stopped {
    why: Stopped::NewerVersion,
    reports: vec![],
};

/// Gives the value of a sync that came to its end, and otherwise leaves the function with what it came to.
macro_rules! done {
    ($made:expr) => {
        match $made? {
            $crate::Made::Done(done) => done,
            $crate::Made::Not(synced) => return Ok($crate::Made::Not(synced)),
        }
    };
}
pub(crate) use done;

/// The file only takes up space, or nobody reads there any more.
fn unless_storage<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Error::Storage { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

fn is_unreadable(reports: &[Report], id: DeviceId) -> bool {
    reports.iter().any(|report| {
        matches!(
            report,
            Report::Unreadable(device)
            | Report::NotRecognised(device)
            | Report::NeedsNewerVersion(device)
            if *device == id
        )
    })
}

/// A file has something that was not taken over.
pub(crate) fn has_more(report: &Report) -> bool {
    matches!(
        report,
        Report::Unreadable(_)
            | Report::NotRecognised(_)
            | Report::NeedsNewerVersion(_)
            | Report::RemovedDeviceChanged(_)
            | Report::Moved { .. }
    )
}

impl<V: Vaults> Syncing<'_, V> {
    /// One sync that uploads everything. What is not complete is given back.
    pub(crate) fn whole(&self, old: bool) -> Result<Made<Whole>> {
        match self.sync_now(old)? {
            Synced::Synced {
                is_uploaded: true,
                is_lost: false,
                unread,
                reports,
            } => Ok(Made::Done(Whole { unread, reports })),
            Synced::Synced { .. } => Err(Problem::Conflict.into()),
            synced => Ok(Made::Not(synced)),
        }
    }

    /// All devices, after a sync.
    ///
    /// # Errors
    ///
    /// Those of a sync.
    pub fn devices(&self) -> Result<Made<Vec<Device>>> {
        done!(self.whole(false));
        let now = self.start()?;
        let access: BTreeMap<_, _> = if is_server(&now.place) {
            let members = self.members(&now.place)?.into_iter();
            members.map(|one| (one.device, one)).collect()
        } else {
            BTreeMap::new()
        };
        let storage = storage_of(&now.place, self.id, self.net())?;
        let files = storage.list()?.files.into_iter();
        let files: BTreeMap<_, _> = files.map(|file| (file.device, file)).collect();
        let known = self.save(|saving| Ok(saving.vault.devices()))?.into_iter();
        let known: BTreeMap<_, _> = known.map(|one| (one.id, one)).collect();
        let ids: Devices = known.keys().chain(access.keys()).copied().collect();
        let mut devices = vec![];
        for id in ids {
            let (in_vault, on_server) = (known.get(&id), access.get(&id));
            let is_removed = in_vault.is_some_and(|one| one.removed);
            if is_removed && on_server.is_none() {
                continue;
            }
            let file = files.get(&id);
            let added_by = on_server.and_then(|one| one.added_by);
            let lost_adder = added_by.filter(|by| !access.contains_key(by)).map(|by| {
                if known.contains_key(&by) {
                    LostAdder::Known
                } else {
                    LostAdder::Unknown
                }
            });
            devices.push(Device {
                id,
                name: in_vault.map(|one| one.name.clone()),
                is_this: id == now.device,
                is_removed,
                added_ms: on_server
                    .map(|one| one.added_ms)
                    .or_else(|| in_vault.and_then(|one| one.added_ms)),
                seen_ms: on_server
                    .map(|one| one.seen_ms)
                    .or_else(|| file.and_then(|file| file.saved_ms)),
                added_by,
                lost_adder,
                has_file: file.is_some(),
                old: match file {
                    Some(_) => self.old_slots(&*storage, id)?,
                    None => None,
                },
            });
        }
        Ok(Made::Done(devices))
    }

    fn members(&self, place: &Place) -> Result<Vec<Member>> {
        Ok(server_of(place, self.id, self.net())?.look()?.members)
    }

    fn old_slots(&self, storage: &dyn Storage, device: DeviceId) -> Result<Option<OldSlots>> {
        let Some(Some(file)) = unless_storage(storage.get(device))? else {
            return Ok(None);
        };
        // Sync itself says what is wrong with a file.
        self.save(|saving| Ok(saving.vault.old_slots(&file.bytes).ok()))
    }

    /// Adds to `ids` whom one of them let in since the user saw the list (`shown`). Whoever was on it
    /// and is not in `ids` stays.
    fn end_access_of(
        &self,
        now: &Start,
        ids: &mut Devices,
        shown: Option<&BTreeSet<DeviceId>>,
    ) -> Result<()> {
        let server = server_of(&now.place, self.id, self.net())?;
        let seen = match shown {
            Some(shown) => shown.clone(),
            None => {
                let members = server.look()?.members;
                members.into_iter().map(|one| one.device).collect()
            }
        };
        let mut ending = ids.clone();
        for _ in 0..MOST_ENDINGS {
            if ending.is_empty() {
                return Ok(());
            }
            for id in ending {
                server.end_access_if_there(id)?;
            }
            // A stolen one could still add others after the user saw the list. From here on it can't.
            let members = server.look()?.members.into_iter();
            let late = members.filter(|one| {
                one.device != now.device
                    && !seen.contains(&one.device)
                    && one
                        .added_by
                        .is_some_and(|by| ids.contains(&by) || !seen.contains(&by))
            });
            ending = late.map(|one| one.device).collect();
            ids.extend(&ending);
        }
        Err(Problem::Busy.into())
    }

    /// Removes devices from the vault. On our server it ends their access before that, so that nothing
    /// new comes in between. What they had uploaded until then is merged first. `shown`: all that the
    /// user saw in the list.
    ///
    /// # Errors
    ///
    /// Those of a sync. `Busy` if the last file of one of them cannot be read now.
    pub fn remove_devices(
        &self,
        chosen: &BTreeSet<DeviceId>,
        shown: Option<&BTreeSet<DeviceId>>,
    ) -> Result<Made<Removed>> {
        let mut ids = chosen.clone();
        let now = self.start()?;
        if is_server(&now.place) {
            self.end_access_of(&now, &mut ids, shown)?;
        }
        // Whoever has not followed can still write in the old place. That one may be gone, and holds nothing
        // up: later, each round that reads there tries it again.
        if now.old.as_ref().is_some_and(is_server) {
            let mut in_vault = self.in_vault()?;
            for (id, removed) in &mut in_vault {
                *removed |= ids.contains(id);
            }
            unless_storage(self.end_old_access_of(&now, &in_vault))?;
        }
        let storage = storage_of(&now.place, self.id, self.net())?;
        let old_storage = match &now.old {
            Some(old) => unless_storage(storage_of(old, self.id, self.net()))?,
            None => None,
        };
        // Also says whether the old place could not be read.
        let read = || -> Result<Made<(Whole, bool)>> {
            if now.old.is_some() {
                match unless_storage(self.whole(true))? {
                    Some(made) => return Ok(Made::Done((done!(Ok::<_, Error>(made)), false))),
                    None => return Ok(Made::Done((done!(self.whole(false)), true))),
                }
            }
            Ok(Made::Done((done!(self.whole(false)), false)))
        };
        let (merged, mut is_old_unread) = done!(read());
        // Not without its last file, if the storage only has a problem now.
        if !merged.unread.is_disjoint(&ids) {
            return Err(Problem::Busy.into());
        }
        let is_stranger = |id| match now.old {
            Some(_) => self.is_stranger(now.sync.id, id),
            None => Ok(false),
        };
        let mut result = Removed::default();
        // What was merged, by device.
        let mut last = BTreeMap::new();
        for &id in &ids {
            if self.in_vault()?.get(&id) != Some(&false) {
                continue;
            }
            let mut tries = 0_u8;
            loop {
                let lock = self.lock()?;
                let here = storage.get(id)?;
                // Nobody reads what a stranger has in the old place, so its file there can't be the last one that
                // was merged.
                let there = match (&here, &old_storage) {
                    (None, Some(old)) if !is_stranger(id)? => {
                        unless_storage(old.get(id))?.flatten()
                    }
                    _ => None,
                };
                let stored = here.as_ref().or(there.as_ref());
                let removed = self.save(|saving| {
                    let bytes = stored.map(|stored| &*stored.bytes);
                    Ok(saving.vault.remove_device(saving.env, id, bytes)?)
                });
                drop(lock);
                match removed {
                    Ok(()) => {
                        last.extend(here.map(|here| (id, here.tag)));
                        break;
                    }
                    Err(Error::Client(y3p_client::Error::Core(
                        y3p_core::Error::StorageChanged,
                    ))) if tries < 5 => tries = tries.saturating_add(1),
                    Err(error) => return Err(error),
                }
                (_, is_old_unread) = done!(read());
            }
            // Its last file can be there.
            if is_unreadable(&merged.reports, id)
                || is_stranger(id)?
                || (is_old_unread && now.sync.waiting.contains(&id))
            {
                result.unread.insert(id);
            }
        }
        done!(self.whole(false));
        // It can have saved something in the meantime, and may never come back.
        let (after, _) = done!(read());
        let changed = after.reports.iter().filter_map(|report| match report {
            Report::RemovedDeviceChanged(device) if ids.contains(device) => Some(*device),
            _ => None,
        });
        result.changed.extend(changed);
        // What came after the removal can be new, and nobody has seen it.
        result.unread.extend(ids.iter().filter(|id| {
            !result.changed.contains(id)
                && (after.unread.contains(id) || is_unreadable(&after.reports, **id))
        }));
        if is_server(&now.place) {
            // S3 cannot refuse this if the file is another one by now. There it stays, and nobody reads it any
            // more.
            for (id, tag) in last {
                if !result.changed.contains(&id) && !result.unread.contains(&id) {
                    unless_storage(storage.delete(id, &tag))?;
                }
            }
        }
        Ok(Made::Done(result))
    }

    /// Ends sync for all devices, and with `files` deletes what is stored. Only this vault stays, with
    /// all that is there.
    ///
    /// # Errors
    ///
    /// Those of a sync. `Conflict` if the storage has something that is not here.
    pub fn stop_everywhere(&self, files: bool, typed: Typed<'_>) -> Result<Made<StoppedAll>> {
        drop(self.ask(typed)?);
        let before = self.start()?;
        let id = before.sync.id;
        let forget = |left| {
            self.save(|saving| {
                sync_now(saving, id)?;
                saving.sync = None;
                Ok(Made::Done(StoppedAll { left }))
            })
        };
        let storage = storage_of(&before.place, self.id, self.net())?;
        // First: nobody can upload after the last round.
        if is_server(&before.place) {
            // Before the others lose anything.
            let unknown = if files { storage.unknown() } else { Ok(0) };
            let ended = match unknown {
                Ok(0) => server_of(&before.place, self.id, self.net())?.end_access(None),
                Ok(_) => return Ok(Made::Not(NEWER)),
                Err(error) => Err(error),
            };
            match ended {
                // The server has deleted everything, also this login, and only its answer did not arrive.
                Err(error) if before.sync.is_deleting && error.is(Problem::Refused) => {
                    let _lock = self.lock()?;
                    return forget(0);
                }
                ended => drop(ended?),
            }
        }
        let last = done!(self.whole(false));
        // What this vault does not have would be gone.
        if files && (!last.unread.is_empty() || last.reports.iter().any(has_more)) {
            return Err(Problem::Conflict.into());
        }
        let _lock = self.lock()?;
        if !files {
            return forget(0);
        }
        let now = self.save(start)?.filter(|now| now.sync.id == id);
        let now = now.ok_or(Problem::Conflict)?;
        if !is_server(&before.place) {
            return forget(self.emptied(&*storage, now.device, &now.sync.known, true)?);
        }
        if storage.unknown()? > 0 {
            return Ok(Made::Not(NEWER));
        }
        self.save(|saving| {
            sync_now(saving, id)?.is_deleting = true;
            Ok(())
        })?;
        server_of(&before.place, self.id, self.net())?.delete_vault()?;
        forget(0)
    }

    /// Deletes only what was merged: S3 itself deletes whatever is there, so this looks again before each
    /// file. The own one goes last. Gives how many are still there: also what came in between, and what
    /// this version does not know. `is_strict`: deletes nothing more once there is something that was not
    /// merged. Otherwise only that stays.
    pub(crate) fn emptied(
        &self,
        storage: &dyn Storage,
        own: DeviceId,
        known: &BTreeMap<DeviceId, KnownFile>,
        is_strict: bool,
    ) -> Result<usize> {
        let mut first = storage.list()?.files;
        let is_known = |device: DeviceId, tag: &str| {
            device == own
                || known
                    .get(&device)
                    // Some services give no tags.
                    .is_some_and(|known| tag.is_empty() || known.tag == tag)
        };
        if is_strict && !first.iter().all(|file| is_known(file.device, &file.tag)) {
            return Err(Problem::Conflict.into());
        }
        first.sort_by_key(|file| file.device == own);
        for file in first {
            let device = file.device;
            let Some(file) = storage.get(device)? else {
                continue;
            };
            let is_merged = if device == own {
                // A copy of this device can have saved its own there.
                self.save(|saving| {
                    let check = saving.vault.check_before_upload(Some(&file.bytes))?;
                    Ok(matches!(check, UploadCheck::Continue(_)))
                })?
            } else {
                let tag = if file.tag.is_empty() {
                    hex(&sum(&file.bytes))
                } else {
                    file.tag.clone()
                };
                known.get(&device).is_some_and(|known| known.tag == tag)
            };
            if is_merged {
                storage.delete(device, &file.tag)?;
            } else if is_strict {
                return Err(Problem::Conflict.into());
            }
        }
        storage.tidy()?;
        let left = storage.list()?.files.len();
        Ok(left.saturating_add(storage.unknown()?))
    }

    /// Whoever has access to the old server now is still read there after this device has ended it for all.
    pub(crate) fn still_read(
        &self,
        id: [u8; 16],
        devices: impl IntoIterator<Item = DeviceId>,
    ) -> Result<()> {
        self.save(|saving| {
            old_now(saving, id)?.readers.extend(devices);
            Ok(())
        })
    }
}
