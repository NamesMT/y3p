use std::fmt;

use rusqlite::ErrorCode;
use y3p_core::VaultId;

/// Every way a call can fail. None has a secret or a text of SQLite, which could name a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// What the core says.
    Core(y3p_core::Error),
    /// There is no database, and there was none before.
    NoDatabase,
    /// There was a database, and it is gone. The app says so, before it makes a new one.
    LostDatabase,
    /// A database is there, so no new one is made in its place.
    HasDatabase,
    /// The database cannot be read, or is none of y3p. It stays as it is.
    DamagedDatabase,
    /// A later y3p has changed the database.
    NewerDatabase,
    /// No vault with this id is saved here.
    NoVault,
    /// This vault is saved here already, and nothing replaces it.
    HasVault(VaultId),
    /// The user removed this vault, and can put it back.
    Removed,
    /// The vault is locked.
    NotOpen,
    /// This earlier copy is not there any more.
    NoCopy,
    /// What was written is not the backup, or it does not open any more as the vault does.
    NoBackup,
    /// The vault has another recovery kit now.
    OtherKit,
    /// The database and the second copy have different states of this vault, and the user has to
    /// choose: [`Client::unsettled`](crate::Client::unsettled).
    TwoStates,
    /// The user has not shown the new password or kit yet, and the old one still needs this copy.
    NotConfirmed,
    /// Another process or screen has saved the vault since. Nothing was changed: try again.
    SavedSince,
    /// This draft is gone, because what was in it is saved, or because the user dropped it.
    NoDraft,
    /// The disk failed while this was saved, and it can be there after the next start. So the app says
    /// that it does not know, and shows what is saved.
    MaybeSaved,
    /// No space is left.
    Full,
    /// Another process has been writing for too long.
    Busy,
    /// The system could not read or write.
    Unavailable,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Core(error) => return error.fmt(f),
            Self::NoDatabase => "no database",
            Self::LostDatabase => "the database is gone",
            Self::HasDatabase => "there is a database already",
            Self::DamagedDatabase => "damaged database",
            Self::NewerDatabase => "the database needs a newer version of y3p",
            Self::NoVault => "no such vault",
            Self::HasVault(_) => "the vault is here already",
            Self::Removed => "the vault was removed",
            Self::NotOpen => "the vault is locked",
            Self::NoCopy => "no such copy",
            Self::NoBackup => "the backup does not count",
            Self::OtherKit => "another recovery kit",
            Self::TwoStates => "two states of the vault",
            Self::NotConfirmed => "the new password or kit is not confirmed",
            Self::SavedSince => "saved since",
            Self::NoDraft => "no such draft",
            Self::MaybeSaved => "nobody knows whether it was saved",
            Self::Full => "no space left",
            Self::Busy => "the database is in use",
            Self::Unavailable => "the database cannot be used",
        })
    }
}

impl std::error::Error for Error {}

impl From<y3p_core::Error> for Error {
    fn from(error: y3p_core::Error) -> Self {
        Self::Core(error)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => Self::DamagedDatabase,
            Some(ErrorCode::DiskFull) => Self::Full,
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Busy,
            Some(_) => Self::Unavailable,
            None => match error {
                // A value has another type than ours.
                rusqlite::Error::FromSqlConversionFailure(..)
                | rusqlite::Error::InvalidColumnType(..) => Self::DamagedDatabase,
                _ => Self::Unavailable,
            },
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::StorageFull => Self::Full,
            _ => Self::Unavailable,
        }
    }
}
