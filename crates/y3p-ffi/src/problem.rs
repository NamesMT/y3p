use std::fmt;

/// Every way a call can fail, for the apps. The names are those of `y3p_client::Error` and
/// `y3p_core::Error`, which say what they mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Error)]
#[uniffi(flat_error)]
pub enum Problem {
    AlreadyExists,
    Busy,
    /// Something else was saved since.
    Changed,
    ClockExhausted,
    Damaged,
    DamagedDatabase,
    Full,
    HasDatabase,
    HasVault,
    InvalidContents,
    InvalidValue,
    Locked,
    LostDatabase,
    MaybeSaved,
    NeedsNewerVersion,
    NewerDatabase,
    NoBackup,
    NoDatabase,
    NoDraft,
    NoVault,
    /// The old password or kit still needs this earlier copy.
    NotConfirmed,
    NotAllowedForType,
    NotFound,
    NotOpen,
    OtherKit,
    OutOfMemory,
    PasswordTooShort,
    RandomFailed,
    ReadOnly,
    /// The user removed the vault, and can put it back.
    Removed,
    SavedVaultChanged,
    StorageChanged,
    TooLarge,
    /// After several wrong passwords, the next try has to wait.
    TooSoon,
    TwoStates,
    TypingMistake,
    Unavailable,
    UnknownFormat,
    WrongCodeKind,
    WrongCredential,
    WrongPlace,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for Problem {}

impl From<y3p_core::Error> for Problem {
    fn from(error: y3p_core::Error) -> Self {
        use y3p_core::Error;
        match error {
            Error::Damaged => Self::Damaged,
            Error::UnknownFormat => Self::UnknownFormat,
            Error::NeedsNewerVersion => Self::NeedsNewerVersion,
            Error::WrongCredential => Self::WrongCredential,
            Error::WrongPlace => Self::WrongPlace,
            Error::InvalidContents => Self::InvalidContents,
            Error::PasswordTooShort => Self::PasswordTooShort,
            Error::TypingMistake => Self::TypingMistake,
            Error::WrongCodeKind => Self::WrongCodeKind,
            Error::TooLarge => Self::TooLarge,
            Error::NotFound => Self::NotFound,
            Error::StorageChanged => Self::StorageChanged,
            Error::SavedVaultChanged => Self::SavedVaultChanged,
            Error::Locked => Self::Locked,
            Error::NotAllowedForType => Self::NotAllowedForType,
            Error::InvalidValue => Self::InvalidValue,
            Error::ReadOnly => Self::ReadOnly,
            Error::ClockExhausted => Self::ClockExhausted,
            Error::OutOfMemory => Self::OutOfMemory,
            Error::RandomFailed => Self::RandomFailed,
        }
    }
}

impl From<y3p_client::Error> for Problem {
    fn from(error: y3p_client::Error) -> Self {
        use y3p_client::Error;
        match error {
            Error::Core(error) => error.into(),
            Error::NoDatabase => Self::NoDatabase,
            Error::LostDatabase => Self::LostDatabase,
            Error::HasDatabase => Self::HasDatabase,
            Error::DamagedDatabase => Self::DamagedDatabase,
            Error::NewerDatabase => Self::NewerDatabase,
            Error::NoVault => Self::NoVault,
            Error::HasVault(_) => Self::HasVault,
            Error::Removed => Self::Removed,
            Error::SavedSince => Self::Changed,
            Error::Busy => Self::Busy,
            Error::NotConfirmed => Self::NotConfirmed,
            Error::NotOpen => Self::NotOpen,
            Error::NoDraft => Self::NoDraft,
            Error::NoCopy => Self::NotFound,
            Error::NoBackup => Self::NoBackup,
            Error::OtherKit => Self::OtherKit,
            Error::TwoStates => Self::TwoStates,
            Error::MaybeSaved => Self::MaybeSaved,
            Error::Full => Self::Full,
            Error::Unavailable => Self::Unavailable,
        }
    }
}
