use std::fmt;

/// Every way the core can fail. No variant carries data, so an error can never
/// leak a secret, name or website into a log. See the Errors table in
/// `spec/README.md` for the full list and when each error applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Bytes are cut short, changed or malformed, or authentication failed.
    Damaged,
    /// Not a y3p file or code, or another format version.
    UnknownFormat,
    /// Made by a newer y3p, using something this version must not ignore.
    NeedsNewerVersion,
    /// Wrong master password, secret key, recovery code or pairing password, or a
    /// storage update code for another vault.
    WrongCredential,
    /// Genuine-looking, but for another vault or device than expected.
    WrongPlace,
    /// Decrypted correctly, but the contents break a rule.
    InvalidContents,
    /// Master password under 4 code points.
    PasswordTooShort,
    /// A typed code or setup key has a wrong length, symbol or checksum.
    TypingMistake,
    /// A pairing code where a storage update code was wanted, or the reverse.
    WrongCodeKind,
    /// Over a size or count limit.
    TooLarge,
    /// The entry, version or website does not exist, or the entry is in the trash.
    /// There may also be no file or open vault to work with.
    NotFound,
    /// The file in storage is not the one this device uploaded last. When joining, no
    /// readable file fits the pairing code. When removing a device, its file has not
    /// yet been merged.
    StorageChanged,
    /// The saved vault has changed since it was opened. Open what is saved and make
    /// the change there.
    SavedVaultChanged,
    /// A secret of the entry has the extra lock, and the call has no key for it.
    Locked,
    /// The edit does not apply to this type or state of entry.
    NotAllowedForType,
    /// A value outside its allowed range.
    InvalidValue,
    /// The vault was opened read-only, or this device was removed.
    ReadOnly,
    /// The next tick or sequence would pass its limit.
    ClockExhausted,
    /// Memory could not be reserved.
    OutOfMemory,
    /// The random source gave no bytes.
    RandomFailed,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Damaged => "damaged file",
            Self::UnknownFormat => "unknown file format",
            Self::NeedsNewerVersion => "needs a newer version of y3p",
            Self::WrongCredential => "wrong password or code",
            Self::WrongPlace => "file does not belong here",
            Self::InvalidContents => "invalid vault contents",
            Self::PasswordTooShort => "password too short",
            Self::TypingMistake => "typing mistake in the code",
            Self::WrongCodeKind => "wrong kind of code",
            Self::TooLarge => "too large",
            Self::NotFound => "not found",
            Self::StorageChanged => "file in storage has changed",
            Self::SavedVaultChanged => "saved vault has changed",
            Self::Locked => "entry has an extra lock",
            Self::NotAllowedForType => "not allowed for this type of entry",
            Self::InvalidValue => "invalid value",
            Self::ReadOnly => "vault is read-only",
            Self::ClockExhausted => "clock is out of range",
            Self::OutOfMemory => "out of memory",
            Self::RandomFailed => "no random bytes available",
        })
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
#[allow(clippy::as_conversions)]
mod tests {
    use super::Error;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    #[test]
    fn error_text_has_no_payload() {
        let text = format!("{:?} {}", Error::Damaged, Error::Damaged);
        assert_eq!(text, "Damaged damaged file");
    }
}
