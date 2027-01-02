//! The place that a vault has left: `spec/merging.md`, section 14. `run.rs` reads it under the lock of
//! the uploads.

use y3p_client::{Problem, Saving};
use y3p_core::{DeviceId, Env, Notice, Saved, UploadCheck, UploadStart};

use crate::http::Result;
use crate::merge::old_now;
use crate::storage::{Expected, Storage};
use crate::{Syncing, Vaults};

impl<V: Vaults> Syncing<'_, V> {
    /// The one write there: a file that says to the others that the vault has moved.
    pub(crate) fn leave_notice(
        &self,
        id: [u8; 16],
        storage: &dyn Storage,
        device: DeviceId,
    ) -> Result<()> {
        for _ in 0..3 {
            let stored = storage.get(device)?;
            let bytes = stored.as_ref().map(|stored| &*stored.bytes);
            let Some(file) = self.save(|saving| seal_notice(saving, id, bytes))? else {
                // Another copy of this device has saved there. The next round looks at that first.
                break;
            };
            // Another process can have saved something since. Then that file has no notice.
            let Some(file) = self.save(|saving| start_notice(saving, id, file, bytes))? else {
                continue;
            };
            let expected = match &stored {
                Some(stored) => Expected::Tag(&stored.tag),
                None => Expected::Nothing,
            };
            storage.put(device, &file, expected)?;
            // The next file is sealed without it.
            return self.save(|saving| {
                old_now(saving, id)?.notice_due_ms = None;
                Ok(())
            });
        }
        Err(Problem::Conflict.into())
    }
}

/// Gives the fingerprint of the new file.
fn seal_notice<E: Env>(
    saving: &mut Saving<'_, E>,
    id: [u8; 16],
    stored: Option<&[u8]>,
) -> Result<Option<[u8; 32]>> {
    old_now(saving, id)?;
    let vault = &mut *saving.vault;
    if !matches!(vault.check_before_upload(stored)?, UploadCheck::Continue(_)) {
        return Ok(None);
    }
    let sealed = vault.seal_notice(saving.env, Some(saving.saved), Notice::StorageMoved)?;
    let file = sealed.state.file;
    saving.sealed = Some(sealed);
    Ok(Some(file))
}

/// Marks the file with the notice as *started*, so that nobody takes this device for a copy of itself
/// later.
fn start_notice<E: Env>(
    saving: &mut Saving<'_, E>,
    id: [u8; 16],
    file: [u8; 32],
    stored: Option<&[u8]>,
) -> Result<Option<Vec<u8>>> {
    old_now(saving, id)?;
    let (vault, saved) = (&mut *saving.vault, saving.saved);
    let UploadCheck::Continue(ready) = vault.check_before_upload(stored)? else {
        return Ok(None);
    };
    if saved.state.file != file {
        return Ok(None);
    }
    let UploadStart::Upload(state, _) = vault.upload_started(saved, ready)? else {
        return Ok(None);
    };
    saving.sealed = Some(Saved {
        file: saved.file.clone(),
        state,
    });
    Ok(Some(saved.file.clone()))
}
