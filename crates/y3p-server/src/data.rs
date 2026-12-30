//! The folder with the data: only its owner can use it, and `restore` only alone.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::log;

pub(crate) struct Folder {
    path: PathBuf,
    /// The system ends it with the process.
    _lock: File,
}

impl Folder {
    /// Opens the folder, and with `new` makes it if it is missing. With `alone`, no other
    /// process can have it open.
    pub fn open(path: &Path, new: bool, alone: bool) -> Result<Self, String> {
        let path = std::path::absolute(path)
            .map_err(|error| format!("cannot use {}: {}", path.display(), error.kind()))?;
        let name = path.display();
        if new {
            let mut folder = std::fs::DirBuilder::new();
            folder.recursive(true);
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
            folder
                .create(&path)
                .map_err(|error| format!("cannot make the folder {name}: {}", error.kind()))?;
        }
        let about = std::fs::metadata(&path)
            .map_err(|error| format!("cannot use the folder {name}: {}", error.kind()))?;
        // It is not narrowed here: it could be one that others need, such as /tmp.
        if is_open_to_others(&about) {
            return Err(format!(
                "others can use the folder {name}: change that with `chmod 700`, or name a new \
                 folder in it"
            ));
        }

        let cannot = |error: io::Error| format!("cannot lock the folder {name}: {}", error.kind());
        let file = path.join("y3p.lock");
        let lock = match make(&file) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => OpenOptions::new()
                .read(true)
                .write(true)
                .open(&file)
                .map_err(cannot)?,
            made => made.map_err(cannot)?,
        };
        let locked = if alone {
            lock.try_lock()
        } else {
            lock.try_lock_shared()
        };
        locked.map_err(|error| match error {
            TryLockError::Error(error) => cannot(error),
            TryLockError::WouldBlock if alone => {
                "the server or a command uses this folder: stop it first".to_owned()
            }
            TryLockError::WouldBlock => "`restore` uses this folder: wait for its end".to_owned(),
        })?;
        Ok(Self { path, _lock: lock })
    }

    pub fn database(&self) -> PathBuf {
        self.path.join("y3p.sqlite")
    }

    /// The changes that are not in the file of the database yet.
    pub fn log(&self) -> PathBuf {
        self.path.join("y3p.sqlite-wal")
    }

    /// Whether there is a database. Takes it away from others if they could read it.
    pub fn has_database(&self) -> Result<bool, String> {
        let database = self.database();
        let about = match std::fs::metadata(&database) {
            Ok(about) => about,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(format!("cannot use the database: {}", error.kind())),
        };
        #[cfg(unix)]
        if is_open_to_others(&about) {
            let only = std::os::unix::fs::PermissionsExt::from_mode(0o600);
            std::fs::set_permissions(&database, only).map_err(|error| {
                format!(
                    "others can use the database, and this cannot be changed: {}",
                    error.kind()
                )
            })?;
            log::problem("others could use the database: now only its owner can");
        }
        Ok(about.is_file())
    }
}

/// Whether this file begins as every database does. Something else is not given to SQLite, which
/// could take an old log beside it for a part of it, or delete the log.
pub(crate) fn is_database(path: &Path) -> io::Result<bool> {
    let mut start = Vec::new();
    File::open(path)?.take(16).read_to_end(&mut start)?;
    Ok(start == b"SQLite format 3\0")
}

#[cfg(unix)]
fn is_open_to_others(about: &std::fs::Metadata) -> bool {
    std::os::unix::fs::PermissionsExt::mode(&about.permissions()) & 0o077 != 0
}

#[cfg(not(unix))]
fn is_open_to_others(_: &std::fs::Metadata) -> bool {
    false
}

/// Makes a new file that only the owner of its folder can use.
pub(crate) fn make(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(path)?;
    // A command of root must leave nothing that the server cannot open. Others may not do this,
    // and need not.
    #[cfg(unix)]
    if let Some(Ok(folder)) = path.parent().map(std::fs::metadata) {
        use std::os::unix::fs::MetadataExt;
        let _ = std::os::unix::fs::fchown(&file, Some(folder.uid()), Some(folder.gid()));
    }
    Ok(file)
}
