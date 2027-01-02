//! Sync controls, devices, moving storage, conflict questions, and joining for Flutter screens.
//! Uses plain C-like enums and flat structs so `apps/native` needs no `freezed` code generation.

use std::collections::{BTreeMap, BTreeSet};

use flutter_rust_bridge::frb;
use y3p_client::{Note, Outcome, S3Settings, Stopped, StorageKind, Typed};
use y3p_core::{Answer, DeviceId, EntryId, EntryRemoval, VaultId};
use y3p_sync::{
    Code, Device, JoinFrom, Joining, Left, Login, LostAdder, Made, Move, NewPlace, NoteKind,
    Offline, Pause, S3Setting, Status, Synced, Syncing, Wish, device_name, read_address,
    wrong_setting,
};
use zeroize::Zeroizing;

use crate::Problem;
use crate::dart::keys::with_kit;
use crate::state::{self, entry_id, vault_id, write_id};
use crate::sync;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncStorageKind {
    Server,
    S3,
    GoogleDrive,
    OneDrive,
}

impl From<StorageKind> for SyncStorageKind {
    fn from(kind: StorageKind) -> Self {
        match kind {
            StorageKind::Server => Self::Server,
            StorageKind::S3 => Self::S3,
            StorageKind::GoogleDrive => Self::GoogleDrive,
            StorageKind::OneDrive => Self::OneDrive,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncStopped {
    Removed,
    TooLargeTogether,
    TooLarge,
    NewerVersion,
    Moved,
    FreshKeys,
}

impl From<Stopped> for SyncStopped {
    fn from(why: Stopped) -> Self {
        match why {
            Stopped::Removed => Self::Removed,
            Stopped::TooLargeTogether => Self::TooLargeTogether,
            Stopped::TooLarge => Self::TooLarge,
            Stopped::NewerVersion => Self::NewerVersion,
            Stopped::Moved => Self::Moved,
            Stopped::FreshKeys => Self::FreshKeys,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncOfflineReason {
    Device,
    Unreachable,
    Slow,
    Busy,
}

impl From<Offline> for SyncOfflineReason {
    fn from(why: Offline) -> Self {
        match why {
            Offline::Device => Self::Device,
            Offline::Unreachable => Self::Unreachable,
            Offline::Slow => Self::Slow,
            Offline::Busy => Self::Busy,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncLiveKind {
    Synced,
    Partly,
    Waiting,
    Uploading,
    Syncing,
    Offline,
    PausedAsks,
    PausedStopped,
    PausedProblem,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncLiveState {
    pub kind: SyncLiveKind,
    pub devices: Vec<String>,
    pub offline: Option<SyncOfflineReason>,
    pub next_ms: Option<i64>,
    pub stopped: Option<SyncStopped>,
    pub problem: Option<Problem>,
}

impl SyncLiveState {
    fn simple(kind: SyncLiveKind) -> Self {
        Self {
            kind,
            devices: Vec::new(),
            offline: None,
            next_ms: None,
            stopped: None,
            problem: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SyncNoteKind {
    Missing,
    Older,
    Unreadable,
    Newer,
    RemovedChanged,
    Lost,
    Back,
}

impl From<NoteKind> for SyncNoteKind {
    fn from(kind: NoteKind) -> Self {
        match kind {
            NoteKind::Missing => Self::Missing,
            NoteKind::Older => Self::Older,
            NoteKind::Unreadable => Self::Unreadable,
            NoteKind::Newer => Self::Newer,
            NoteKind::RemovedChanged => Self::RemovedChanged,
            NoteKind::Lost => Self::Lost,
            NoteKind::Back => Self::Back,
        }
    }
}

impl From<SyncNoteKind> for NoteKind {
    fn from(kind: SyncNoteKind) -> Self {
        match kind {
            SyncNoteKind::Missing => Self::Missing,
            SyncNoteKind::Older => Self::Older,
            SyncNoteKind::Unreadable => Self::Unreadable,
            SyncNoteKind::Newer => Self::Newer,
            SyncNoteKind::RemovedChanged => Self::RemovedChanged,
            SyncNoteKind::Lost => Self::Lost,
            SyncNoteKind::Back => Self::Back,
        }
    }
}

pub struct SyncNoteItem {
    pub kind: SyncNoteKind,
    pub names: Vec<String>,
    pub ids: Vec<String>,
}

pub struct OldSyncPlace {
    pub kind: SyncStorageKind,
    pub address: String,
    pub waiting_names: Vec<String>,
}

pub struct SyncView {
    pub kind: SyncStorageKind,
    pub address: String,
    pub account: Option<String>,
    pub state: SyncLiveState,
    pub synced_at_ms: Option<i64>,
    pub is_new: bool,
    pub is_waiting_for_access: bool,
    pub ahead_ms: Option<i64>,
    pub this_device_name: String,
    pub notes: Vec<SyncNoteItem>,
    pub old: Option<OldSyncPlace>,
    pub has_question: bool,
}

#[derive(Clone)]
pub struct S3Config {
    pub address: String,
    pub region: String,
    pub bucket: String,
    pub folder: String,
    pub key_id: String,
    pub secret: String,
    pub path_style: bool,
}

impl S3Config {
    fn into_s3(self) -> S3Settings {
        S3Settings {
            address: Zeroizing::new(self.address),
            region: Zeroizing::new(self.region),
            bucket: Zeroizing::new(self.bucket),
            folder: Zeroizing::new(self.folder),
            key_id: Zeroizing::new(self.key_id),
            secret: Zeroizing::new(self.secret),
            path_style: self.path_style,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncPlaceKind {
    Server,
    SameServer,
    S3,
}

pub struct SyncPlaceInput {
    pub kind: SyncPlaceKind,
    pub address: Option<String>,
    pub invite: Option<String>,
    pub other_vault: Option<String>,
    pub s3: Option<S3Config>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinKind {
    Pairing,
    ServerCode,
    S3,
}

pub struct JoinInput {
    pub kind: JoinKind,
    pub code: Option<String>,
    pub password: Option<String>,
    pub address: Option<String>,
    pub s3: Option<S3Config>,
}

pub struct SyncAuth {
    pub password: String,
    /// When present, unlocks using this recovery kit (and `password` for a strict kit).
    pub kit: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncLoginKind {
    S3,
    Server,
}

pub struct SyncLoginInput {
    pub kind: SyncLoginKind,
    pub address: Option<String>,
    pub key_id: Option<String>,
    pub secret: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncOutcomeKind {
    Off,
    Synced,
    Ask,
    Stopped,
}

pub struct SyncOutcomeView {
    pub kind: SyncOutcomeKind,
    pub is_uploaded: bool,
    pub is_lost: bool,
    pub unread: Vec<String>,
    pub ask_count: i64,
    pub too_large: bool,
    pub stopped: Option<SyncStopped>,
}

pub struct SyncDeviceView {
    pub id: String,
    pub name: Option<String>,
    pub is_this: bool,
    pub is_removed: bool,
    pub added_ms: Option<i64>,
    pub seen_ms: Option<i64>,
    pub added_by: Option<String>,
    pub lost_adder: Option<String>,
    pub has_file: bool,
    pub has_old_password: bool,
    pub has_old_kit: bool,
}

pub struct SyncDevicesResult {
    pub devices: Option<Vec<SyncDeviceView>>,
    pub not_done: Option<SyncOutcomeView>,
}

pub struct SyncRemoveResult {
    pub done: bool,
    pub changed: Vec<String>,
    pub unread: Vec<String>,
    pub not_done: Option<SyncOutcomeView>,
}

pub struct SyncStopAllResult {
    pub done: bool,
    pub left: i64,
    pub not_done: Option<SyncOutcomeView>,
}

pub struct SyncCode {
    pub code: String,
    pub password: String,
    pub ends_ms: Option<i64>,
}

pub struct SyncCodeResult {
    pub code: Option<SyncCode>,
    pub not_done: Option<SyncOutcomeView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncMoveKind {
    Moved,
    NotDone,
    Same,
    NotEmpty,
    Here,
}

pub struct SyncMoveResult {
    pub kind: SyncMoveKind,
    pub outcome: Option<SyncOutcomeView>,
    pub problem: Option<Problem>,
}

pub struct SyncUpdatePreview {
    pub token: i64,
    pub kind: SyncStorageKind,
    pub address: String,
    pub is_same: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncLeaveOldKind {
    Left,
    Waiting,
    Unread,
    NotDone,
}

pub struct SyncLeaveOldResult {
    pub kind: SyncLeaveOldKind,
    pub files_left: Option<i64>,
    pub not_done: Option<SyncOutcomeView>,
}

pub struct SyncJoinPreview {
    pub token: i64,
    pub kind: SyncStorageKind,
    pub address: String,
    pub vault: Option<String>,
    pub needs_cloud_sign_in: bool,
}

pub struct SyncRemovedEntry {
    pub id: String,
    pub name: String,
    pub is_erased: bool,
    pub removal_code: u8,
}

pub struct SyncQuestionView {
    pub entries: Vec<SyncRemovedEntry>,
    pub too_large: bool,
}

pub struct SyncEntryAnswer {
    pub id: String,
    pub removal_code: u8,
    pub keep: bool,
}

pub struct ServerVaultOption {
    pub id: String,
    pub name: String,
    pub address: String,
}

fn read_device_id(text: &str) -> Result<DeviceId, Problem> {
    let raw = u64::from_str_radix(text, 16).map_err(|_| Problem::InvalidValue)?;
    Ok(DeviceId(raw.to_be_bytes()))
}

fn with_auth<T>(
    auth: &SyncAuth,
    work: impl FnOnce(Typed<'_>) -> Result<T, Problem>,
) -> Result<T, Problem> {
    match auth.kit.as_deref() {
        Some(code) => with_kit(code, &auth.password, work),
        None => work(Typed::Password(&auth.password)),
    }
}

/// Checks the vault credential locally before any network I/O so `TRYING` is never held across
/// blocking HTTP requests and remote pairing-password failures never cause vault lockouts.
fn verify_auth(id: VaultId, auth: &SyncAuth) -> Result<(), Problem> {
    let asked = state::with_client(|client| Ok(client.ask(id)?))?;
    with_auth(auth, |typed| {
        state::try_typed(id, &typed, || Ok(asked.approve(typed)?)).map(drop)
    })
}

fn outcome_view(synced: Synced) -> SyncOutcomeView {
    outcome_view_from_ref(&synced)
}

fn outcome_view_from_ref(synced: &Synced) -> SyncOutcomeView {
    match synced {
        Synced::Off => SyncOutcomeView {
            kind: SyncOutcomeKind::Off,
            is_uploaded: false,
            is_lost: false,
            unread: Vec::new(),
            ask_count: 0,
            too_large: false,
            stopped: None,
        },
        Synced::Synced {
            is_uploaded,
            is_lost,
            unread,
            ..
        } => SyncOutcomeView {
            kind: SyncOutcomeKind::Synced,
            is_uploaded: *is_uploaded,
            is_lost: *is_lost,
            unread: unread.iter().copied().map(device_name).collect(),
            ask_count: 0,
            too_large: false,
            stopped: None,
        },
        Synced::Ask { entries, too_large } => SyncOutcomeView {
            kind: SyncOutcomeKind::Ask,
            is_uploaded: false,
            is_lost: false,
            unread: Vec::new(),
            ask_count: i64::try_from(entries.len()).unwrap_or(0),
            too_large: *too_large,
            stopped: None,
        },
        Synced::Stopped { why, .. } => SyncOutcomeView {
            kind: SyncOutcomeKind::Stopped,
            is_uploaded: false,
            is_lost: false,
            unread: Vec::new(),
            ask_count: 0,
            too_large: false,
            stopped: Some((*why).into()),
        },
    }
}

fn code_view(code: Code) -> SyncCode {
    SyncCode {
        code: code.code.to_string(),
        password: code.password.to_string(),
        ends_ms: code.ends_ms.map(u64::cast_signed),
    }
}

fn device_view(device: Device) -> SyncDeviceView {
    SyncDeviceView {
        id: device_name(device.id),
        name: device.name.map(|name| name.to_string()),
        is_this: device.is_this,
        is_removed: device.is_removed,
        added_ms: device.added_ms.map(u64::cast_signed),
        seen_ms: device.seen_ms.map(u64::cast_signed),
        added_by: device.added_by.map(device_name),
        lost_adder: device.lost_adder.map(|lost| match lost {
            LostAdder::Known => "known".to_owned(),
            LostAdder::Unknown => "unknown".to_owned(),
        }),
        has_file: device.has_file,
        has_old_password: device.old.as_ref().is_some_and(|old| old.password),
        has_old_kit: device.old.as_ref().is_some_and(|old| old.kit),
    }
}

fn live_state(
    snap: &sync::WorkerSnapshot,
    last: Option<&Outcome>,
    names: &BTreeMap<DeviceId, String>,
) -> SyncLiveState {
    if snap.is_uploading {
        return SyncLiveState::simple(SyncLiveKind::Uploading);
    }
    if snap.is_syncing {
        return SyncLiveState::simple(SyncLiveKind::Syncing);
    }
    let name_list = |devices: &BTreeSet<DeviceId>| {
        devices
            .iter()
            .map(|id| names.get(id).cloned().unwrap_or_default())
            .collect()
    };
    if let Some(status) = &snap.status {
        return match status {
            Status::Synced => SyncLiveState::simple(SyncLiveKind::Synced),
            Status::Partly(devices) => SyncLiveState {
                kind: SyncLiveKind::Partly,
                devices: name_list(devices),
                offline: None,
                next_ms: None,
                stopped: None,
                problem: None,
            },
            Status::Waiting => SyncLiveState::simple(SyncLiveKind::Waiting),
            Status::Offline { why, next_ms } => SyncLiveState {
                kind: SyncLiveKind::Offline,
                devices: Vec::new(),
                offline: Some((*why).into()),
                next_ms: Some(next_ms.cast_signed()),
                stopped: None,
                problem: None,
            },
            Status::Paused(Pause::Asks) => SyncLiveState::simple(SyncLiveKind::PausedAsks),
            Status::Paused(Pause::Stopped(stopped)) => SyncLiveState {
                kind: SyncLiveKind::PausedStopped,
                devices: Vec::new(),
                offline: None,
                next_ms: None,
                stopped: Some((*stopped).into()),
                problem: None,
            },
            Status::Paused(Pause::Problem(problem)) => SyncLiveState {
                kind: SyncLiveKind::PausedProblem,
                devices: Vec::new(),
                offline: None,
                next_ms: None,
                stopped: None,
                problem: Some((*problem).into()),
            },
        };
    }
    match last {
        None | Some(Outcome::Waiting) => SyncLiveState::simple(SyncLiveKind::Waiting),
        Some(Outcome::Synced) => SyncLiveState::simple(SyncLiveKind::Synced),
        Some(Outcome::Partly(devices)) => SyncLiveState {
            kind: SyncLiveKind::Partly,
            devices: name_list(devices),
            offline: None,
            next_ms: None,
            stopped: None,
            problem: None,
        },
        Some(Outcome::Asks) => SyncLiveState::simple(SyncLiveKind::PausedAsks),
        Some(Outcome::Stopped(why)) => SyncLiveState {
            kind: SyncLiveKind::PausedStopped,
            devices: Vec::new(),
            offline: None,
            next_ms: None,
            stopped: Some((*why).into()),
            problem: None,
        },
        Some(Outcome::Failed(problem)) => SyncLiveState {
            kind: SyncLiveKind::PausedProblem,
            devices: Vec::new(),
            offline: None,
            next_ms: None,
            stopped: None,
            problem: Some((*problem).into()),
        },
    }
}

fn build_notes(
    shown: &BTreeSet<Note>,
    device_names: &BTreeMap<DeviceId, String>,
    entry_names: &BTreeMap<EntryId, String>,
) -> Vec<SyncNoteItem> {
    let mut grouped: BTreeMap<SyncNoteKind, (Vec<String>, Vec<String>)> = BTreeMap::new();
    for note in shown {
        let kind: SyncNoteKind = NoteKind::from(note).into();
        let entry = grouped.entry(kind).or_default();
        match note {
            Note::Missing(id)
            | Note::Older(id)
            | Note::Unreadable(id)
            | Note::Newer(id)
            | Note::RemovedChanged(id) => {
                entry
                    .0
                    .push(device_names.get(id).cloned().unwrap_or_default());
                entry.1.push(device_name(*id));
            }
            Note::Lost => {}
            Note::Back(id) => {
                entry
                    .0
                    .push(entry_names.get(id).cloned().unwrap_or_default());
                entry.1.push(write_id(&id.0));
            }
        }
    }
    grouped
        .into_iter()
        .map(|(kind, (names, ids))| SyncNoteItem { kind, names, ids })
        .collect()
}

fn place_input(place: SyncPlaceInput) -> Result<NewPlace<'static>, Problem> {
    match place.kind {
        SyncPlaceKind::Server => Ok(NewPlace::Server {
            address: place.address.ok_or(Problem::InvalidValue)?,
            invite: Zeroizing::new(place.invite.ok_or(Problem::InvalidValue)?),
        }),
        SyncPlaceKind::SameServer => Ok(NewPlace::Like(vault_id(
            &place.other_vault.ok_or(Problem::InvalidValue)?,
        )?)),
        SyncPlaceKind::S3 => Ok(NewPlace::S3(
            place.s3.ok_or(Problem::InvalidValue)?.into_s3(),
        )),
    }
}

type JoinParts<'a> = (Option<S3Settings>, Option<&'a str>, Option<&'a str>);

fn prepare_join(from: &JoinInput) -> Result<JoinParts<'_>, Problem> {
    match from.kind {
        JoinKind::Pairing => Ok((
            None,
            Some(from.code.as_deref().ok_or(Problem::InvalidValue)?),
            Some(from.password.as_deref().ok_or(Problem::InvalidValue)?),
        )),
        JoinKind::ServerCode => Ok((
            None,
            Some(from.address.as_deref().ok_or(Problem::InvalidValue)?),
            Some(from.code.as_deref().ok_or(Problem::InvalidValue)?),
        )),
        JoinKind::S3 => Ok((
            Some(from.s3.clone().ok_or(Problem::InvalidValue)?.into_s3()),
            None,
            None,
        )),
    }
}

fn run_with_op<T>(
    id: VaultId,
    work: impl FnOnce(&Syncing<'_, sync::FfiVaults>) -> Result<T, y3p_sync::Error>,
) -> Result<T, Problem> {
    let op = sync::register_op(Some(id));
    let syncing = Syncing::new(sync::app(), id, &op.stop)?;
    Ok(work(&syncing)?)
}

fn removal_to_code(removal: EntryRemoval) -> u8 {
    match removal {
        EntryRemoval::Trashed => 0,
        EntryRemoval::Erased => 1,
    }
}

fn code_to_removal(code: u8) -> Result<EntryRemoval, Problem> {
    match code {
        0 => Ok(EntryRemoval::Trashed),
        1 => Ok(EntryRemoval::Erased),
        _ => Err(Problem::InvalidValue),
    }
}

fn question_view(
    id: VaultId,
    entries: y3p_core::RemovedEntries,
    too_large: bool,
) -> Result<SyncQuestionView, Problem> {
    let names: BTreeMap<EntryId, String> = state::read(id, |vault, _| {
        Ok(vault
            .list()
            .into_iter()
            .map(|entry| (entry.id, entry.name.to_string()))
            .collect())
    })?;
    let list = entries
        .into_iter()
        .map(|(entry_id, removal)| SyncRemovedEntry {
            id: write_id(&entry_id.0),
            name: names.get(&entry_id).cloned().unwrap_or_default(),
            is_erased: removal == EntryRemoval::Erased,
            removal_code: removal_to_code(removal),
        })
        .collect();
    Ok(SyncQuestionView {
        entries: list,
        too_large,
    })
}

pub fn sync_view(vault: String) -> Result<Option<SyncView>, Problem> {
    let id = vault_id(&vault)?;
    let stop = y3p_sync::Stop::default();
    let Some(view) = Syncing::new(sync::app(), id, &stop)?.view()? else {
        return Ok(None);
    };
    let (this_device_name, device_names, entry_names) = state::read(id, |vault, _| {
        let own = vault.device();
        let devices = vault.devices();
        let own_name = devices
            .iter()
            .find(|device| device.id == own)
            .map(|device| device.name.to_string())
            .unwrap_or_default();
        let dev_map = devices
            .into_iter()
            .map(|device| (device.id, device.name.to_string()))
            .collect();
        let entry_map = vault
            .list()
            .into_iter()
            .map(|entry| (entry.id, entry.name.to_string()))
            .collect();
        Ok((own_name, dev_map, entry_map))
    })?;
    let snap = sync::snapshot(id);
    let state = live_state(&snap, view.state.last.as_ref(), &device_names);
    let notes = build_notes(&view.state.notes.shown, &device_names, &entry_names);
    let old = view.state.old.map(|old| OldSyncPlace {
        kind: old.kind.into(),
        address: old.address,
        waiting_names: view
            .state
            .waiting
            .iter()
            .map(|device| device_names.get(device).cloned().unwrap_or_default())
            .collect(),
    });
    Ok(Some(SyncView {
        kind: view.state.kind.into(),
        address: view.state.address,
        account: view.account.map(|(_, name)| name.to_string()),
        state,
        synced_at_ms: view.state.synced_at_ms.map(u64::cast_signed),
        is_new: view.state.is_new,
        is_waiting_for_access: view.is_waiting_for_access,
        ahead_ms: view.state.ahead_ms,
        this_device_name,
        notes,
        old,
        has_question: snap.has_question,
    }))
}

pub fn sync_now(vault: String) -> Result<SyncOutcomeView, Problem> {
    let id = vault_id(&vault)?;
    let op = sync::register_op(Some(id));
    let result = Syncing::new(sync::app(), id, &op.stop).and_then(|syncing| {
        syncing.sync(Wish {
            upload: true,
            only_others: false,
        })
    });
    sync::on_manual_result(id, &result);
    Ok(outcome_view(result?))
}

pub fn test_s3(vault: String, settings: S3Config) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    run_with_op(id, |syncing| syncing.test_s3(&settings.into_s3()))
}

#[frb(sync)]
pub fn s3_setting_problem(settings: S3Config) -> Option<String> {
    wrong_setting(&settings.into_s3()).map(|problem| match problem {
        S3Setting::Address => "address".to_owned(),
        S3Setting::Region => "region".to_owned(),
        S3Setting::Bucket => "bucket".to_owned(),
        S3Setting::Folder => "folder".to_owned(),
        S3Setting::KeyId => "keyId".to_owned(),
        S3Setting::Secret => "secret".to_owned(),
        S3Setting::PathStyle => "pathStyle".to_owned(),
    })
}

#[frb(sync)]
pub fn is_valid_sync_address(address: String) -> bool {
    read_address(&address).is_some()
}

pub fn server_vaults_for_like(exclude_vault: String) -> Result<Vec<ServerVaultOption>, Problem> {
    let exclude = vault_id(&exclude_vault)?;
    let places = state::places()?;
    let stop = y3p_sync::Stop::default();
    let mut out = Vec::new();
    for (place, is_open) in places {
        if !is_open || place.id == exclude || place.removed_at_ms.is_some() {
            continue;
        }
        let Ok(Some(view)) = Syncing::new(sync::app(), place.id, &stop).and_then(|s| s.view())
        else {
            continue;
        };
        if view.state.kind != StorageKind::Server || view.is_waiting_for_access {
            continue;
        }
        let name = state::read(place.id, |vault, _| Ok(vault.name().to_string()))?;
        out.push(ServerVaultOption {
            id: write_id(&place.id.0),
            name,
            address: view.state.address,
        });
    }
    Ok(out)
}

pub fn connect_sync(
    vault: String,
    place: SyncPlaceInput,
    auth: SyncAuth,
) -> Result<SyncOutcomeView, Problem> {
    let id = vault_id(&vault)?;
    let new_place = place_input(place)?;
    verify_auth(id, &auth)?;
    let op = sync::register_op(Some(id));
    let syncing = Syncing::new(sync::app(), id, &op.stop)?;
    let result = match with_auth(&auth, |typed| Ok(syncing.connect(new_place, typed)?)) {
        Ok(result) => result,
        Err(error) => {
            if Syncing::new(sync::app(), id, &y3p_sync::Stop::default())
                .and_then(|s| s.view())
                .is_ok_and(|view| view.is_some())
            {
                sync::on_vault_opened(id);
                state::tell();
            }
            return Err(error);
        }
    };
    sync::on_vault_opened(id);
    let view = outcome_view_from_ref(&result);
    sync::on_manual_result(id, &Ok(result));
    Ok(view)
}

pub fn connect_again(
    vault: String,
    from: JoinInput,
    auth: SyncAuth,
) -> Result<SyncOutcomeView, Problem> {
    let id = vault_id(&vault)?;
    let (s3, first, second) = prepare_join(&from)?;
    let join_from = match (from.kind, s3.as_ref(), first, second) {
        (JoinKind::Pairing, _, Some(code), Some(password)) => JoinFrom::Pairing { code, password },
        (JoinKind::ServerCode, _, Some(address), Some(code)) => JoinFrom::Server { address, code },
        (JoinKind::S3, Some(settings), _, _) => JoinFrom::S3(settings),
        _ => return Err(Problem::InvalidValue),
    };
    verify_auth(id, &auth)?;
    let op = sync::register_op(Some(id));
    let syncing = Syncing::new(sync::app(), id, &op.stop)?;
    let result = match with_auth(&auth, |typed| {
        syncing.connect_again(join_from, typed).map_err(|error| {
            // Vault auth already succeeded above, so WrongCredential here is the pairing password.
            if matches!(
                error,
                y3p_sync::Error::Client(y3p_client::Error::Core(y3p_core::Error::WrongCredential))
            ) {
                Problem::Code
            } else {
                error.into()
            }
        })
    }) {
        Ok(result) => result,
        Err(error) => {
            if Syncing::new(sync::app(), id, &y3p_sync::Stop::default())
                .and_then(|s| s.view())
                .is_ok_and(|view| view.is_some())
            {
                sync::on_vault_opened(id);
                state::tell();
            }
            return Err(error);
        }
    };
    sync::on_vault_opened(id);
    let view = outcome_view_from_ref(&result);
    sync::on_manual_result(id, &Ok(result));
    Ok(view)
}

pub fn give_up_connect(vault: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    run_with_op(id, |syncing| syncing.give_up())?;
    sync::on_vault_closed(id);
    state::tell();
    Ok(())
}

pub fn disconnect_sync(vault: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    run_with_op(id, |syncing| syncing.disconnect())?;
    sync::on_vault_closed(id);
    state::tell();
    Ok(())
}

pub fn stop_sync_everywhere(
    vault: String,
    delete_files: bool,
    auth: SyncAuth,
) -> Result<SyncStopAllResult, Problem> {
    let id = vault_id(&vault)?;
    verify_auth(id, &auth)?;
    let op = sync::register_op(Some(id));
    let syncing = Syncing::new(sync::app(), id, &op.stop)?;
    let made = with_auth(&auth, |typed| {
        Ok(syncing.stop_everywhere(delete_files, typed)?)
    })?;
    Ok(match made {
        Made::Done(stopped) => {
            sync::on_vault_closed(id);
            state::tell();
            SyncStopAllResult {
                done: true,
                left: i64::try_from(stopped.left).unwrap_or(0),
                not_done: None,
            }
        }
        Made::Not(synced) => {
            let view = outcome_view_from_ref(&synced);
            sync::on_manual_result(id, &Ok(synced));
            SyncStopAllResult {
                done: false,
                left: 0,
                not_done: Some(view),
            }
        }
    })
}

pub fn dismiss_sync_note(vault: String, kind: SyncNoteKind) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    run_with_op(id, |syncing| syncing.dismiss(kind.into()))?;
    state::tell();
    Ok(())
}

pub fn sync_devices(vault: String) -> Result<SyncDevicesResult, Problem> {
    let id = vault_id(&vault)?;
    let made = run_with_op(id, |syncing| syncing.devices())?;
    Ok(match made {
        Made::Done(devices) => SyncDevicesResult {
            devices: Some(devices.into_iter().map(device_view).collect()),
            not_done: None,
        },
        Made::Not(synced) => SyncDevicesResult {
            devices: None,
            not_done: Some(outcome_view(synced)),
        },
    })
}

pub fn remove_sync_devices(
    vault: String,
    chosen: Vec<String>,
    shown: Vec<String>,
) -> Result<SyncRemoveResult, Problem> {
    let id = vault_id(&vault)?;
    let chosen: BTreeSet<DeviceId> = chosen
        .iter()
        .map(|text| read_device_id(text))
        .collect::<Result<_, _>>()?;
    let shown: BTreeSet<DeviceId> = shown
        .iter()
        .map(|text| read_device_id(text))
        .collect::<Result<_, _>>()?;
    let made = run_with_op(id, |syncing| syncing.remove_devices(&chosen, Some(&shown)))?;
    state::tell();
    Ok(match made {
        Made::Done(removed) => SyncRemoveResult {
            done: true,
            changed: removed.changed.into_iter().map(device_name).collect(),
            unread: removed.unread.into_iter().map(device_name).collect(),
            not_done: None,
        },
        Made::Not(synced) => SyncRemoveResult {
            done: false,
            changed: Vec::new(),
            unread: Vec::new(),
            not_done: Some(outcome_view(synced)),
        },
    })
}

pub fn rename_this_device(vault: String, name: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    state::change(id, None, |vault, env| vault.rename_device(env, &name))
}

pub fn make_pairing_code(vault: String, auth: SyncAuth) -> Result<SyncCodeResult, Problem> {
    let id = vault_id(&vault)?;
    verify_auth(id, &auth)?;
    let op = sync::register_op(Some(id));
    let syncing = Syncing::new(sync::app(), id, &op.stop)?;
    let made = with_auth(&auth, |typed| Ok(syncing.pairing(typed)?))?;
    Ok(match made {
        Made::Done(code) => SyncCodeResult {
            code: Some(code_view(code)),
            not_done: None,
        },
        Made::Not(synced) => SyncCodeResult {
            code: None,
            not_done: Some(outcome_view(synced)),
        },
    })
}

pub fn move_sync(
    vault: String,
    place: SyncPlaceInput,
    auth: SyncAuth,
) -> Result<SyncMoveResult, Problem> {
    let id = vault_id(&vault)?;
    let new_place = place_input(place)?;
    verify_auth(id, &auth)?;
    let op = sync::register_op(Some(id));
    let syncing = Syncing::new(sync::app(), id, &op.stop)?;
    let moved = with_auth(&auth, |typed| Ok(syncing.move_to(new_place, typed)?))?;
    Ok(match moved {
        Move::Moved(synced) => {
            let view = outcome_view_from_ref(&synced);
            sync::on_manual_result(id, &Ok(synced));
            SyncMoveResult {
                kind: SyncMoveKind::Moved,
                outcome: Some(view),
                problem: None,
            }
        }
        Move::Not(synced) => {
            let view = outcome_view_from_ref(&synced);
            sync::on_manual_result(id, &Ok(synced));
            SyncMoveResult {
                kind: SyncMoveKind::NotDone,
                outcome: Some(view),
                problem: None,
            }
        }
        Move::Same => {
            state::tell();
            SyncMoveResult {
                kind: SyncMoveKind::Same,
                outcome: None,
                problem: None,
            }
        }
        Move::NotEmpty => {
            state::tell();
            SyncMoveResult {
                kind: SyncMoveKind::NotEmpty,
                outcome: None,
                problem: None,
            }
        }
        Move::Here(problem) => {
            state::tell();
            SyncMoveResult {
                kind: SyncMoveKind::Here,
                outcome: None,
                problem: Some(problem.into()),
            }
        }
    })
}

pub fn change_sync_login(
    vault: String,
    login: SyncLoginInput,
    auth: SyncAuth,
) -> Result<SyncOutcomeView, Problem> {
    let id = vault_id(&vault)?;
    let login = match login.kind {
        SyncLoginKind::S3 => Login::S3 {
            key_id: Zeroizing::new(login.key_id.ok_or(Problem::InvalidValue)?),
            secret: Zeroizing::new(login.secret.ok_or(Problem::InvalidValue)?),
        },
        SyncLoginKind::Server => Login::Server {
            address: login.address.ok_or(Problem::InvalidValue)?,
        },
    };
    verify_auth(id, &auth)?;
    let op = sync::register_op(Some(id));
    let syncing = Syncing::new(sync::app(), id, &op.stop)?;
    let synced = with_auth(&auth, |typed| Ok(syncing.change_login(login, typed)?))?;
    let view = outcome_view_from_ref(&synced);
    sync::on_manual_result(id, &Ok(synced));
    Ok(view)
}

pub fn make_update_code(
    vault: String,
    device: Option<String>,
    auth: SyncAuth,
) -> Result<SyncCodeResult, Problem> {
    let id = vault_id(&vault)?;
    let device = device.as_deref().map(read_device_id).transpose()?;
    verify_auth(id, &auth)?;
    let op = sync::register_op(Some(id));
    let syncing = Syncing::new(sync::app(), id, &op.stop)?;
    let made = with_auth(&auth, |typed| Ok(syncing.update_code(device, typed)?))?;
    Ok(match made {
        Made::Done(code) => SyncCodeResult {
            code: Some(code_view(code)),
            not_done: None,
        },
        Made::Not(synced) => SyncCodeResult {
            code: None,
            not_done: Some(outcome_view(synced)),
        },
    })
}

pub fn read_update_code(
    vault: String,
    code: String,
    password: String,
) -> Result<SyncUpdatePreview, Problem> {
    let id = vault_id(&vault)?;
    let op = sync::register_op(Some(id));
    let update = Syncing::new(sync::app(), id, &op.stop)?.read_update(&code, &password)?;
    let token = sync::next_handle();
    let preview = SyncUpdatePreview {
        token,
        kind: update.kind.into(),
        address: update.address.clone(),
        is_same: update.is_same,
    };
    if !sync::store_update(token, id, update, &op.stop) {
        return Err(Problem::NotOpen);
    }
    Ok(preview)
}

pub fn follow_update_code(vault: String, token: i64) -> Result<SyncOutcomeView, Problem> {
    let id = vault_id(&vault)?;
    let Some((owner, update)) = sync::take_update(token) else {
        return Err(Problem::NotFound);
    };
    let op = sync::register_op(Some(id));
    if owner != id {
        let _ = sync::store_update(token, owner, update, &op.stop);
        return Err(Problem::WrongPlace);
    }
    let result = Syncing::new(sync::app(), id, &op.stop).and_then(|s| s.follow(&update));
    match result {
        Ok(synced) => {
            let view = outcome_view_from_ref(&synced);
            sync::on_manual_result(id, &Ok(synced));
            Ok(view)
        }
        Err(error) => {
            let _ = sync::store_update(token, owner, update, &op.stop);
            Err(error.into())
        }
    }
}

pub fn cancel_update_code(token: i64) {
    let _ = sync::take_update(token);
}

pub fn leave_old_storage(
    vault: String,
    delete_files: bool,
    is_sure: bool,
) -> Result<SyncLeaveOldResult, Problem> {
    let id = vault_id(&vault)?;
    let left = run_with_op(id, |syncing| syncing.leave_old(delete_files, is_sure))?;
    state::tell();
    Ok(match left {
        Left::Left(files_left) => SyncLeaveOldResult {
            kind: SyncLeaveOldKind::Left,
            files_left: files_left.map(|n| i64::try_from(n).unwrap_or(0)),
            not_done: None,
        },
        Left::Waiting => SyncLeaveOldResult {
            kind: SyncLeaveOldKind::Waiting,
            files_left: None,
            not_done: None,
        },
        Left::Unread => SyncLeaveOldResult {
            kind: SyncLeaveOldKind::Unread,
            files_left: None,
            not_done: None,
        },
        Left::Not(synced) => SyncLeaveOldResult {
            kind: SyncLeaveOldKind::NotDone,
            files_left: None,
            not_done: Some(outcome_view(synced)),
        },
    })
}

pub fn take_sync_question(vault: String) -> Result<Option<SyncQuestionView>, Problem> {
    let id = vault_id(&vault)?;
    let mut question = match sync::take_question(id) {
        Some(existing) => existing,
        None => {
            let Some(new_q) = run_with_op(id, |syncing| syncing.take_question())? else {
                return Ok(None);
            };
            new_q
        }
    };
    let op = sync::register_op(Some(id));
    let synced = Syncing::new(sync::app(), id, &op.stop)
        .and_then(|syncing| syncing.answer(&mut question, []));
    match synced {
        Ok(Synced::Ask { entries, too_large }) => {
            let view = question_view(id, entries, too_large)?;
            if !sync::store_question(id, question, &op.stop) {
                return Err(Problem::NotOpen);
            }
            Ok(Some(view))
        }
        Ok(other) => {
            sync::on_answered(id);
            sync::on_manual_result(id, &Ok(other));
            Ok(None)
        }
        Err(error) => {
            let _ = sync::store_question(id, question, &op.stop);
            Err(error.into())
        }
    }
}

pub fn answer_sync_question(
    vault: String,
    answers: Vec<SyncEntryAnswer>,
) -> Result<SyncOutcomeView, Problem> {
    let id = vault_id(&vault)?;
    let Some(mut question) = sync::take_question(id) else {
        return Err(Problem::NotFound);
    };
    let mapped: Vec<(EntryId, EntryRemoval, Answer)> = answers
        .into_iter()
        .map(|item| {
            Ok((
                entry_id(&item.id)?,
                code_to_removal(item.removal_code)?,
                if item.keep {
                    Answer::Keep
                } else {
                    Answer::Accept
                },
            ))
        })
        .collect::<Result<_, Problem>>()?;
    let op = sync::register_op(Some(id));
    let result = Syncing::new(sync::app(), id, &op.stop)
        .and_then(|syncing| syncing.answer(&mut question, mapped));
    match result {
        Ok(Synced::Ask { entries, too_large }) => {
            if !sync::store_question(id, question, &op.stop) {
                return Err(Problem::NotOpen);
            }
            Ok(SyncOutcomeView {
                kind: SyncOutcomeKind::Ask,
                is_uploaded: false,
                is_lost: false,
                unread: Vec::new(),
                ask_count: i64::try_from(entries.len()).unwrap_or(0),
                too_large,
                stopped: None,
            })
        }
        Ok(other) => {
            sync::on_answered(id);
            let view = outcome_view_from_ref(&other);
            sync::on_manual_result(id, &Ok(other));
            Ok(view)
        }
        Err(error) => {
            let _ = sync::store_question(id, question, &op.stop);
            Err(error.into())
        }
    }
}

pub fn cancel_sync_question(vault: String) {
    if let Ok(id) = vault_id(&vault) {
        let _ = sync::take_question(id);
        sync::on_answered(id);
    }
}

pub fn trust_removed_devices(
    vault: String,
    devices: Vec<String>,
) -> Result<SyncOutcomeView, Problem> {
    let id = vault_id(&vault)?;
    let devices: Vec<DeviceId> = devices
        .iter()
        .map(|text| read_device_id(text))
        .collect::<Result<_, _>>()?;
    let mut question = match sync::take_question(id) {
        Some(existing) => existing,
        None => run_with_op(id, |syncing| syncing.take_question())?.ok_or(Problem::Busy)?,
    };
    let op = sync::register_op(Some(id));
    let result = Syncing::new(sync::app(), id, &op.stop)
        .and_then(|syncing| syncing.trust(&mut question, devices));
    match result {
        Ok(Synced::Ask { entries, too_large }) => {
            if !sync::store_question(id, question, &op.stop) {
                return Err(Problem::NotOpen);
            }
            Ok(SyncOutcomeView {
                kind: SyncOutcomeKind::Ask,
                is_uploaded: false,
                is_lost: false,
                unread: Vec::new(),
                ask_count: i64::try_from(entries.len()).unwrap_or(0),
                too_large,
                stopped: None,
            })
        }
        Ok(other) => {
            sync::on_answered(id);
            let view = outcome_view_from_ref(&other);
            sync::on_manual_result(id, &Ok(other));
            Ok(view)
        }
        Err(error) => {
            let _ = sync::store_question(id, question, &op.stop);
            Err(error.into())
        }
    }
}

pub fn start_join(from: JoinInput) -> Result<SyncJoinPreview, Problem> {
    let (s3, first, second) = prepare_join(&from)?;
    let join_from = match (from.kind, s3.as_ref(), first, second) {
        (JoinKind::Pairing, _, Some(code), Some(password)) => JoinFrom::Pairing { code, password },
        (JoinKind::ServerCode, _, Some(address), Some(code)) => JoinFrom::Server { address, code },
        (JoinKind::S3, Some(settings), _, _) => JoinFrom::S3(settings),
        _ => return Err(Problem::InvalidValue),
    };
    let op = sync::register_op(None);
    let joining = Joining::new(sync::app(), join_from)?;
    let preview = joining.preview();
    let token = sync::next_handle();
    let result = SyncJoinPreview {
        token,
        kind: preview.kind.into(),
        address: preview.address,
        vault: preview.vault.map(|id| write_id(&id.0)),
        needs_cloud_sign_in: preview.account.is_some(),
    };
    if !sync::store_joining(token, joining, &op.stop) {
        return Err(Problem::Stopped);
    }
    Ok(result)
}

pub fn finish_join(token: i64, auth: SyncAuth, device_name: String) -> Result<String, Problem> {
    let Some(mut joining) = sync::take_joining(token) else {
        return Err(Problem::NotFound);
    };
    let locks = state::locks_count()?;
    let op = sync::register_op(None);
    let joined = with_auth(&auth, |typed| {
        Ok(joining.join(typed, &device_name, &op.stop)?)
    });
    let joined = match joined {
        Ok(joined) => joined,
        Err(error) => {
            let _ = sync::store_joining(token, joining, &op.stop);
            return Err(error);
        }
    };
    let has_password = auth.kit.is_none() || !auth.password.is_empty();
    let is_strict = auth.kit.is_some() && !auth.password.is_empty();
    let kit_id = auth.kit.as_ref().and_then(|_| {
        joined
            .vault
            .kit()
            .filter(|kit| (kit.kind == y3p_core::KitKind::Strict) == is_strict)
            .map(|kit| kit.id.to_string())
    });
    let id = state::keep_joined_db(locks, has_password, kit_id, |client| {
        Ok(joining.keep_with(joined, client)?)
    })?;
    Ok(write_id(&id.0))
}

pub fn cancel_join(token: i64) {
    let _ = sync::take_joining(token);
}
