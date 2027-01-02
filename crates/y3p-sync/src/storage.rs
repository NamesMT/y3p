//! What all kinds of storage have in common. What a file is, only the core says.

use std::collections::BTreeSet;

use y3p_client::Problem;
use y3p_core::DeviceId;

use crate::http::Result;

/// What must be stored for a write to be done. The tag is text without a meaning, which changes with
/// the file. It only saves downloads.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expected<'a> {
    Nothing,
    Tag(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Info {
    pub device: DeviceId,
    pub size: u64,
    pub tag: String,
    /// When it was saved there, by the clock of the storage.
    pub saved_ms: Option<u64>,
}

/// Always complete: a list that is cut off is an error.
pub(crate) struct List {
    pub files: Vec<Info>,
    /// The time of the storage.
    pub time_ms: Option<u64>,
}

pub(crate) struct Stored {
    pub bytes: Vec<u8>,
    pub tag: String,
}

/// The files of one vault.
pub(crate) trait Storage {
    fn list(&self) -> Result<List>;
    /// How many objects of the vault this version does not know. Whoever deletes everything asks this
    /// before.
    fn unknown(&self) -> Result<usize>;
    /// `None` if there is none. Stops one byte after the most that a file can have.
    fn get(&self, device: DeviceId) -> Result<Option<Stored>>;
    fn put(&self, device: DeviceId, bytes: &[u8], expected: Expected<'_>) -> Result<()>;
    /// Also if there is none. S3 cannot look at the tag, so there the caller makes sure of it before.
    fn delete(&self, device: DeviceId, tag: &str) -> Result<()>;
    /// Deletes what tests of the storage left behind when they were cut off.
    fn tidy(&self) -> Result<()> {
        Ok(())
    }
}

/// `NotStorage` if a device is in it twice.
pub(crate) fn whole(files: Vec<Info>, time_ms: Option<u64>) -> Result<List> {
    let devices: BTreeSet<_> = files.iter().map(|file| file.device).collect();
    if devices.len() < files.len() {
        return Err(Problem::NotStorage.into());
    }
    Ok(List { files, time_ms })
}
