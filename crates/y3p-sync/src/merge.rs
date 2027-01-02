//! What a round and an upload change: `spec/merging.md`, sections 7 to 9. Each is one step on what is
//! saved now, while `run.rs` holds the lock of the uploads. None of them talks to a storage.

use std::collections::{BTreeMap, BTreeSet};

use y3p_client::{
    Access, KnownFile, OldPlace, Place, ReadBack, Saving, SealedPlace, Sent, SyncState,
};
use y3p_core::{
    Answer, Answers, ClockReport, DeviceId, EntryId, EntryRemoval, Env, LocalPurpose,
    RemovedEntries, Report, RoundOutcome, StartedUpload, StoredFile, ToSave, UploadCheck,
    UploadNeed, UploadStart, seal_local,
};

use crate::http::{Result, random, sum};
use crate::place::address_of;
use crate::time::{DAY, HOUR};
use crate::{Error, notes};

/// A file that was read, with what is needed to know it again.
pub(crate) struct ReadFile {
    pub device: DeviceId,
    pub bytes: Vec<u8>,
    pub tag: String,
}

/// What the user has answered so far, for every round of a sync: the first one that is complete uses
/// the answers of the core up.
#[derive(Default)]
pub(crate) struct Given {
    pub entries: BTreeMap<EntryId, (EntryRemoval, Answer)>,
    /// The removed devices whose later files are merged.
    pub trusted: BTreeSet<DeviceId>,
}

impl Given {
    fn answers(&self) -> Answers {
        let mut answers = Answers::default();
        for (id, (removal, answer)) in &self.entries {
            answers.add(&RemovedEntries::from([(*id, *removal)]), *answer);
        }
        self.trusted
            .iter()
            .for_each(|device| answers.merge_removed(*device));
        answers
    }
}

/// What a round gets.
pub(crate) struct Round<'a> {
    pub files: &'a [ReadFile],
    /// All devices with a file in the storage. `None`: these files are from the place that the vault has
    /// left, which says nothing about what is missing.
    pub listed: Option<&'a BTreeSet<DeviceId>>,
    /// How far the clock of the storage is ahead of this one.
    pub ahead_ms: Option<i64>,
    pub given: Option<&'a Given>,
}

pub(crate) enum Merged {
    Complete,
    /// A copy of this device was found, so it has another id now.
    NewDevice,
    Removed,
    /// Together, the vault would be too large.
    Refused,
    Ask {
        entries: RemovedEntries,
        too_large: bool,
    },
}

/// The state of a vault whose storage must be the same as when that was asked.
pub(crate) fn sync_now<'s, E>(
    saving: &'s mut Saving<'_, E>,
    id: [u8; 16],
) -> Result<&'s mut SyncState> {
    let sync = saving.sync.as_mut().filter(|sync| sync.id == id);
    sync.ok_or(Error::Changed)
}

/// The same while there is a place that the vault has left.
pub(crate) fn old_now<'s, E>(
    saving: &'s mut Saving<'_, E>,
    id: [u8; 16],
) -> Result<&'s mut OldPlace> {
    sync_now(saving, id)?.old.as_mut().ok_or(Error::Changed)
}

/// Where and as whom to sync.
#[derive(Clone)]
pub(crate) struct Start {
    pub sync: SyncState,
    pub place: Place,
    /// The one that the vault has left
    pub old: Option<Place>,
    pub device: DeviceId,
    pub needs_upload: bool,
    /// Another device has removed this one.
    pub is_removed: bool,
}

impl Start {
    /// The access that nobody has asked for yet.
    pub fn first(&self) -> Option<&Access> {
        match &self.place {
            Place::Server { first, .. } => first.as_ref(),
            _ => None,
        }
    }
}

/// `None` if this vault is not synced.
pub(crate) fn start<E: Env>(saving: &mut Saving<'_, E>) -> Result<Option<Start>> {
    let Some(sync) = saving.sync.clone() else {
        return Ok(None);
    };
    let vault = &*saving.vault;
    let old = sync.old.as_ref().map(|old| old.place.open(vault));
    Ok(Some(Start {
        place: sync.place.open(vault)?,
        old: old.transpose()?,
        device: vault.device(),
        needs_upload: !vault.is_read_only() && vault.needs_upload(saving.env)? != UploadNeed::No,
        is_removed: vault.is_removed(),
        sync,
    }))
}

/// The same files with another login, or a login that the server knows by now.
pub(crate) fn set_login<E: Env>(
    saving: &mut Saving<'_, E>,
    id: [u8; 16],
    place: &Place,
) -> Result<()> {
    sync_now(saving, id)?;
    let sealed = SealedPlace::seal(saving.env, saving.vault, place)?;
    let sync = sync_now(saving, id)?;
    sync.id = random()?;
    sync.address = address_of(place);
    sync.place = sealed;
    Ok(())
}

pub(crate) fn merge_files<E: Env>(
    saving: &mut Saving<'_, E>,
    id: [u8; 16],
    round: &Round<'_>,
) -> Result<(Merged, Vec<Report>)> {
    let Round {
        files,
        listed,
        ahead_ms,
        given,
    } = *round;
    sync_now(saving, id)?;
    if let Some(ahead) = ahead_ms {
        check_clock(saving, id, ahead)?;
    }
    saving.is_from_others = true;
    let stored: Vec<_> = files
        .iter()
        .map(|file| StoredFile {
            device: file.device,
            bytes: &file.bytes,
        })
        .collect();
    let all: Option<Vec<_>> = listed.map(|listed| listed.iter().copied().collect());
    let answers = given.map(Given::answers).unwrap_or_default();
    let vault = &mut *saving.vault;
    let mut round = vault.prepare_round(saving.env, &stored, all.as_deref(), answers)?;
    let merged = match round.outcome() {
        RoundOutcome::Complete => Merged::Complete,
        RoundOutcome::Removed => Merged::Removed,
        RoundOutcome::Refused(y3p_core::Error::TooLarge) => Merged::Refused,
        RoundOutcome::Refused(error) => return Err((*error).into()),
        RoundOutcome::Ask(entries) => Merged::Ask {
            entries: entries.clone(),
            too_large: false,
        },
        RoundOutcome::TooLargeToKeep(entries) => Merged::Ask {
            entries: entries.clone(),
            too_large: true,
        },
    };
    let is_complete = matches!(merged, Merged::Complete);
    let to_save = if is_complete {
        vault.finish_round(&mut round, Some(saving.saved))?
    } else {
        vault.stop_round(&mut round, Some(saving.saved))?
    };
    let reports: Vec<_> = round.reports().collect();
    let own = vault.device();
    let devices = vault.devices();

    // This one left its notice itself before it came back: if that was another copy of it, this one has
    // a new id by now. And whoever was removed can't say where the vault is.
    let leaves_notice = |device: DeviceId| {
        device != own && !devices.iter().any(|one| one.removed && one.id == device)
    };
    let sync = sync_now(saving, id)?;
    let news: Vec<_> = reports
        .iter()
        .copied()
        .filter(|report| is_news(report, sync, listed.is_some(), leaves_notice))
        .collect();
    if is_complete {
        // Files that this version cannot read, that a removed device changed, or with a notice. They are
        // read each time, so that this one waits for as long as they are there.
        let left = reports.iter().filter_map(|report| match *report {
            Report::Unreadable(device)
            | Report::NotRecognised(device)
            | Report::NeedsNewerVersion(device)
            | Report::RemovedDeviceChanged(device) => Some(device),
            Report::Moved { device, .. } if listed.is_some() && leaves_notice(device) => {
                Some(device)
            }
            _ => None,
        });
        let left: BTreeSet<_> = left.collect();
        let active = devices.iter().filter(|one| !one.removed && one.id != own);
        let active: BTreeSet<_> = active.map(|one| one.id).collect();
        let read = files.iter().filter(|file| !left.contains(&file.device));
        let now = saving.env.now_ms();
        let read = read.map(|file| {
            let tag = file.tag.clone();
            (file.device, KnownFile { tag, at_ms: now })
        });
        remember(
            sync_now(saving, id)?,
            read.collect(),
            &left,
            listed,
            &active,
        )?;
    }
    if let Some(listed) = listed {
        look_at_copy(saving, id, files, listed, &reports, is_complete)?;
    }
    if let ToSave::State(state) = to_save {
        saving.state = Some(state);
    }
    // No later round says it again. But only the last round of a sync knows what is missing.
    let notable: Vec<_> = news
        .iter()
        .copied()
        .filter(|report| !matches!(report, Report::Missing(_)))
        .collect();
    notes::add(&mut sync_now(saving, id)?.notes, &notable, None, own);
    let is_new = matches!(to_save, ToSave::AsNewDevice { .. });
    Ok((if is_new { Merged::NewDevice } else { merged }, news))
}

/// Before anything is merged with a wrong clock. A difference of more than a day is kept for the next
/// time that the vault is opened. A smaller one is not: this clock can go wrong later.
fn check_clock<E: Env>(saving: &mut Saving<'_, E>, id: [u8; 16], ahead: i64) -> Result<()> {
    let report = ClockReport {
        storage_ms: Some(saving.env.now_ms().saturating_add_signed(ahead)),
        ..ClockReport::default()
    };
    saving.vault.check_clock(saving.env, report);
    let sync = sync_now(saving, id)?;
    if ahead.unsigned_abs() <= DAY {
        sync.ahead_ms = None;
    } else if sync
        .ahead_ms
        .is_none_or(|before| before.abs_diff(ahead) >= HOUR)
    {
        sync.ahead_ms = Some(ahead);
    }
    Ok(())
}

/// Not what only looks wrong because the vault has moved. `is_here`: from the place that is used now.
fn is_news(
    report: &Report,
    sync: &SyncState,
    is_here: bool,
    leaves_notice: impl Fn(DeviceId) -> bool,
) -> bool {
    match *report {
        Report::Moved { device, .. } => is_here && leaves_notice(device),
        // Nothing of this device was ever there.
        Report::StorageWentBack if is_here => sync.sent.is_some(),
        Report::Missing(device) if is_here => !sync.waiting.contains(&device),
        _ => true,
    }
}

/// `read`: what was merged. `left`: files that are read again each time. `active`: the other devices
/// of the vault that were not removed.
fn remember(
    sync: &mut SyncState,
    read: BTreeMap<DeviceId, KnownFile>,
    left: &BTreeSet<DeviceId>,
    listed: Option<&BTreeSet<DeviceId>>,
    active: &BTreeSet<DeviceId>,
) -> Result<()> {
    if let Some(listed) = listed {
        sync.known.extend(read);
        // One that is not in the storage any more is not known either: it could come back with other
        // contents.
        sync.known
            .retain(|device, _| listed.contains(device) && !left.contains(device));
        sync.waiting.retain(|device| !listed.contains(device));
        return Ok(());
    }
    // Who joined there after the vault had moved.
    let late = active
        .iter()
        .filter(|device| read.contains_key(device) && !sync.known.contains_key(device));
    sync.waiting.extend(late);
    let known = &mut sync.old.as_mut().ok_or(Error::Changed)?.known;
    known.extend(read);
    known.retain(|device, _| !left.contains(device));
    Ok(())
}

/// What the storage has of this device, if it is what this device uploaded.
fn look_at_copy<E: Env>(
    saving: &mut Saving<'_, E>,
    id: [u8; 16],
    files: &[ReadFile],
    listed: &BTreeSet<DeviceId>,
    reports: &[Report],
    is_complete: bool,
) -> Result<()> {
    let own = saving.vault.device();
    let is_wrong = |report: &Report| match *report {
        Report::StorageWentBack => true,
        Report::Missing(device)
        | Report::Unreadable(device)
        | Report::NotRecognised(device)
        | Report::NeedsNewerVersion(device)
        | Report::OlderThanKnown(device)
        | Report::DifferentThanKnown(device)
        | Report::Moved { device, .. } => device == own,
        _ => false,
    };
    let now = saving.env.now_ms();
    let SyncState { sent, copy, .. } = sync_now(saving, id)?;
    // A round that waits for an answer has seen all the same that the file is gone.
    if !listed.contains(&own) || reports.iter().any(is_wrong) {
        *copy = None;
        return Ok(());
    }
    // Not read again: it has the tag that it had.
    let Some(file) = files.iter().find(|file| file.device == own) else {
        return Ok(());
    };
    let found = sum(&file.bytes);
    if copy.as_ref().is_some_and(|copy| copy.sent.file == found) {
        return Ok(());
    }
    let Some(sent) = sent.clone().filter(|sent| sent.file == found) else {
        *copy = None;
        return Ok(());
    };
    if !is_complete {
        return Ok(());
    }
    let vault = &*saving.vault;
    let mark = vault.mark_of(&file.bytes)?;
    let purpose = LocalPurpose::Draft;
    let mark = seal_local(saving.env, vault.key(), vault.id(), own, purpose, &mark)?;
    let sync = sync_now(saving, id)?;
    sync.copy = Some(ReadBack {
        sent,
        at_ms: now,
        mark,
    });
    // It has worked.
    sync.is_new = false;
    Ok(())
}

pub(crate) enum Upload {
    Start(Vec<u8>, StartedUpload),
    /// The storage has all of it.
    No,
    /// It did not return what it was given, so this waits.
    Later,
    TooLarge,
    Removed,
    RoundFirst,
    NewerVersion,
    /// Something had to be saved first.
    Again,
}

/// `stored`: the own file, just read from the storage. `is_asked`: the user wants it now.
pub(crate) fn start_upload<E: Env>(
    saving: &mut Saving<'_, E>,
    id: [u8; 16],
    stored: Option<&[u8]>,
    is_asked: bool,
) -> Result<Upload> {
    sync_now(saving, id)?;
    let vault = &mut *saving.vault;
    match vault.needs_upload(saving.env)? {
        UploadNeed::Now => {}
        UploadNeed::After(_) if is_asked => {}
        UploadNeed::After(_) => return Ok(Upload::Later),
        UploadNeed::No => return Ok(Upload::No),
        UploadNeed::SaveFirst => return Ok(Upload::Again),
        UploadNeed::TooLarge => return Ok(Upload::TooLarge),
        UploadNeed::Removed => return Ok(Upload::Removed),
    }
    let ready = match vault.check_before_upload(stored)? {
        UploadCheck::Continue(ready) => ready,
        UploadCheck::RoundFirst => return Ok(Upload::RoundFirst),
        UploadCheck::NotRecognised | UploadCheck::NeedsNewerVersion => {
            return Ok(Upload::NewerVersion);
        }
    };
    let (state, started) = match vault.upload_started(saving.saved, ready)? {
        UploadStart::Upload(state, started) => (state, started),
        UploadStart::OtherFile => return Ok(Upload::Again),
        UploadStart::Removed => return Ok(Upload::Removed),
    };
    let kit = vault.kit().map(|kit| kit.id.to_string());
    saving.state = Some(state);
    sync_now(saving, id)?.sent = Some(Sent {
        file: state.file,
        kit,
    });
    Ok(Upload::Start(saving.saved.file.clone(), started))
}

/// The storage has the file.
pub(crate) fn finish_upload<E: Env>(
    saving: &mut Saving<'_, E>,
    id: [u8; 16],
    upload: &StartedUpload,
) -> Result<()> {
    sync_now(saving, id)?;
    saving.state = saving
        .vault
        .upload_finished(saving.env, saving.saved, upload)?;
    Ok(())
}
