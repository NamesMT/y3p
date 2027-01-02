//! Local checklist guide after copying a compromised vault into a fresh vault with new keys.
//! Stored strictly locally in the `setting` table under `fresh:<new_vault_id_hex>`.

use serde_json::{Value, json};
use y3p_client::{Lacks, StorageKind, System};
use y3p_core::crypto::HashSetting;
use y3p_core::{ClockReport, Credential, EntryId, Locks, NewVault, Vault, VaultId};
use y3p_sync::{Stop, Syncing};

use crate::Problem;
use crate::dart::sync::SyncStorageKind;
use crate::state::{self, entry_id, vault_id, write_id};
use crate::sync;

fn setting_key(id: VaultId) -> String {
    format!("fresh:{}", write_id(&id.0))
}

#[derive(Clone)]
struct StoredFresh {
    from: String,
    ids: Vec<String>,
    done: Vec<String>,
    refused: i64,
    conflicts: i64,
    old_storage: Option<String>,
}

impl StoredFresh {
    fn to_json(&self) -> String {
        json!({
            "from": self.from,
            "ids": self.ids,
            "done": self.done,
            "refused": self.refused,
            "conflicts": self.conflicts,
            "oldStorage": self.old_storage,
        })
        .to_string()
    }

    fn from_json(raw: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(raw).ok()?;
        let strings = |name: &str| -> Vec<String> {
            value
                .get(name)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        };
        Some(Self {
            from: value.get("from")?.as_str()?.to_owned(),
            ids: strings("ids"),
            done: strings("done"),
            refused: value.get("refused").and_then(Value::as_i64).unwrap_or(0),
            conflicts: value.get("conflicts").and_then(Value::as_i64).unwrap_or(0),
            old_storage: value
                .get("oldStorage")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }
}

fn kind_to_str(kind: StorageKind) -> &'static str {
    match kind {
        StorageKind::Server => "server",
        StorageKind::S3 => "s3",
        StorageKind::GoogleDrive => "googleDrive",
        StorageKind::OneDrive => "oneDrive",
    }
}

fn str_to_kind(text: &str) -> Option<SyncStorageKind> {
    match text {
        "server" => Some(SyncStorageKind::Server),
        "s3" => Some(SyncStorageKind::S3),
        "googleDrive" => Some(SyncStorageKind::GoogleDrive),
        "oneDrive" => Some(SyncStorageKind::OneDrive),
        _ => None,
    }
}

fn read_stored(id: VaultId) -> Result<Option<StoredFresh>, Problem> {
    let key = setting_key(id);
    let raw = state::with_found(|client| Ok(client.settings()?.get(&key).cloned()))?;
    let Some(raw) = raw else {
        return Ok(None);
    };
    Ok(StoredFresh::from_json(&raw))
}

fn write_stored(id: VaultId, stored: &StoredFresh) -> Result<(), Problem> {
    let key = setting_key(id);
    let json = stored.to_json();
    state::with_vaults(|client| Ok(client.save_settings(&[(key.as_str(), Some(json))])?))
}

pub(super) fn remove_stored(id: VaultId) {
    let key = setting_key(id);
    let _ = state::with_vaults(|client| Ok(client.save_settings(&[(key.as_str(), None)])?));
}

pub(super) fn auto_tick(vault: VaultId, entry: EntryId) {
    let Ok(Some(mut stored)) = read_stored(vault) else {
        return;
    };
    let entry_hex = write_id(&entry.0);
    if !stored.ids.contains(&entry_hex) || stored.done.contains(&entry_hex) {
        return;
    }
    let has_passkey = state::read(vault, |v, _| {
        Ok(v.list()
            .into_iter()
            .find(|item| item.id == entry)
            .is_some_and(|item| item.site_passkey.is_some()))
    })
    .unwrap_or(true);
    if has_passkey {
        return;
    }
    stored.done.push(entry_hex);
    let _ = write_stored(vault, &stored);
}

pub struct CopyFreshResult {
    pub new_vault: String,
    pub copied: i64,
    pub refused: i64,
    pub conflicts: i64,
}

pub struct FreshEntry {
    pub id: String,
    pub name: String,
    pub account: Option<String>,
    pub is_done: bool,
    pub has_passkey: bool,
    pub has_recovery_codes: bool,
}

pub struct FreshGuideView {
    pub from_vault: String,
    pub from_name: Option<String>,
    pub from_is_open: bool,
    pub from_is_removed: bool,
    pub from_storage: Option<SyncStorageKind>,
    pub new_has_kit: bool,
    pub new_is_backed_up: bool,
    pub new_is_synced: bool,
    pub new_other_devices: bool,
    pub entries: Vec<FreshEntry>,
    pub done_count: i64,
    pub total_count: i64,
    pub refused: i64,
    pub conflicts: i64,
}

pub fn copy_to_fresh_vault(
    from_vault: String,
    name: String,
    device_name: String,
    old_password: Option<String>,
    new_password: String,
) -> Result<CopyFreshResult, Problem> {
    let from_id = vault_id(&from_vault)?;
    let locks = state::before_keeping(None)?;
    let has_locked = state::read(from_id, |vault, _| {
        let fields = [
            y3p_core::HistoryField::Otp,
            y3p_core::HistoryField::Password,
            y3p_core::HistoryField::Token,
            y3p_core::HistoryField::Notes,
            y3p_core::HistoryField::SiteRecoveryCodes,
        ];
        Ok(vault.list().iter().any(|entry| {
            entry.locked
                || !entry.sealed.is_empty()
                || fields.iter().any(|field| {
                    vault
                        .reveal(entry.id, *field)
                        .is_ok_and(|versions| versions.iter().any(|version| version.locked))
                })
        }))
    })?;
    if has_locked && old_password.is_none() {
        return Err(Problem::Locked);
    }
    let old_storage = Syncing::new(sync::app(), from_id, &Stop::default())
        .and_then(|syncing| syncing.view())
        .ok()
        .flatten()
        .map(|view| kind_to_str(view.state.kind).to_owned());
    let old_lock = old_password
        .as_deref()
        .map(|password| state::vault_lock(from_id, password))
        .transpose()?;
    let new_spec = NewVault {
        password: &new_password,
        setting: HashSetting::Standard,
        vault_name: &name,
        device_name: &device_name,
        kit: None,
    };
    let (mut new_vault, _) = Vault::create(&mut System, &new_spec, ClockReport::default())?;
    let new_lock = if old_lock.is_some() {
        let secret = new_vault.secret();
        let credential = Credential::Password {
            password: &new_password,
            secret: &secret,
        };
        Some(new_vault.open_lock(credential, None)?)
    } else {
        None
    };
    let copied = state::read(from_id, |old, _| {
        old.copy_to(
            &mut System,
            &mut new_vault,
            None,
            true,
            true,
            Locks {
                here: old_lock.as_ref(),
                there: new_lock.as_ref(),
            },
        )
    })?;
    let ids: Vec<String> = new_vault
        .list()
        .into_iter()
        .filter(|entry| entry.in_trash.is_none())
        .map(|entry| write_id(&entry.id.0))
        .collect();
    let new_id = new_vault.id();
    let copied_count = i64::try_from(copied.entries.len()).unwrap_or(0);
    let refused = i64::try_from(copied.refused.len()).unwrap_or(0);
    let conflicts = i64::try_from(copied.conflicts.len()).unwrap_or(0);
    state::keep(|client| client.keep(new_vault), locks, true, None)?;
    let stored = StoredFresh {
        from: write_id(&from_id.0),
        ids,
        done: Vec::new(),
        refused,
        conflicts,
        old_storage,
    };
    write_stored(new_id, &stored)?;
    state::tell();
    Ok(CopyFreshResult {
        new_vault: write_id(&new_id.0),
        copied: copied_count,
        refused,
        conflicts,
    })
}

pub fn fresh_guide(vault: String) -> Result<Option<FreshGuideView>, Problem> {
    let id = vault_id(&vault)?;
    let Some(mut stored) = read_stored(id)? else {
        return Ok(None);
    };
    let from_id = vault_id(&stored.from)?;
    let places = state::places()?;
    let from_place = places.iter().find(|(place, _)| place.id == from_id);
    let from_is_open = from_place.is_some_and(|(_, is_open)| *is_open);
    let from_is_removed = from_place.is_none_or(|(place, _)| place.removed_at_ms.is_some());
    let from_name = if from_is_open {
        state::read(from_id, |v, _| Ok(v.name().to_string())).ok()
    } else {
        from_place.and_then(|(place, _)| place.name.clone())
    };
    let mut from_storage = stored.old_storage.as_deref().and_then(str_to_kind);
    if from_is_open
        && let Ok(old_sync) =
            Syncing::new(sync::app(), from_id, &Stop::default()).and_then(|s| s.view())
    {
        let now_str = old_sync.map(|view| kind_to_str(view.state.kind).to_owned());
        from_storage = now_str.as_deref().and_then(str_to_kind);
        if stored.old_storage != now_str {
            stored.old_storage = now_str;
            let _ = write_stored(id, &stored);
        }
    }
    let safety = state::safety(id)?;
    let new_has_kit = safety.has_kit;
    let new_is_backed_up = safety
        .backup
        .as_ref()
        .is_some_and(|backup| matches!(backup.lacks(), Lacks::Nothing));
    let new_is_synced = Syncing::new(sync::app(), id, &Stop::default())
        .and_then(|s| s.view())
        .ok()
        .flatten()
        .is_some_and(|view| !view.state.is_new);
    let (new_other_devices, list) = state::read(id, |v, _| {
        let others = v
            .devices()
            .iter()
            .any(|device| !device.removed && device.id != v.device());
        Ok((others, v.list()))
    })?;
    let mut entries = Vec::new();
    let mut done_count = 0_i64;
    for entry in list {
        let entry_hex = write_id(&entry.id.0);
        if entry.in_trash.is_some() || !stored.ids.contains(&entry_hex) {
            continue;
        }
        let is_done = stored.done.contains(&entry_hex);
        if is_done {
            done_count = done_count.saturating_add(1);
        }
        entries.push(FreshEntry {
            id: entry_hex,
            name: entry.name.to_string(),
            account: entry.account.as_deref().cloned(),
            is_done,
            has_passkey: entry.site_passkey.is_some(),
            has_recovery_codes: entry.has_recovery_codes,
        });
    }
    entries.sort_by_key(|one| one.name.to_lowercase());
    let total_count = i64::try_from(entries.len()).unwrap_or(0);
    Ok(Some(FreshGuideView {
        from_vault: stored.from,
        from_name,
        from_is_open,
        from_is_removed,
        from_storage,
        new_has_kit,
        new_is_backed_up,
        new_is_synced,
        new_other_devices,
        entries,
        done_count,
        total_count,
        refused: stored.refused,
        conflicts: stored.conflicts,
    }))
}

pub fn tick_fresh(vault: String, entry: String, is_done: bool) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    let entry_hex = write_id(&entry_id(&entry)?.0);
    let Some(mut stored) = read_stored(id)? else {
        return Err(Problem::NotFound);
    };
    if is_done {
        if stored.ids.contains(&entry_hex) && !stored.done.contains(&entry_hex) {
            stored.done.push(entry_hex);
        }
    } else {
        stored.done.retain(|item| item != &entry_hex);
    }
    write_stored(id, &stored)?;
    state::tell();
    Ok(())
}

pub fn end_fresh(vault: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    remove_stored(id);
    state::tell();
    Ok(())
}
