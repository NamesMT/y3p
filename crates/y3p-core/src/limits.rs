//! Size limits of the format, in bytes unless the name says otherwise.

/// A file sent to or read from storage.
pub const MAX_UPLOAD_BYTES: usize = 4 * 1024 * 1024;
/// A vault file saved on this device or kept as a backup.
pub const MAX_LOCAL_FILE_BYTES: usize = 16 * 1024 * 1024;

/// The file of the vault after entries were imported, so that uploads have room for more.
pub const MAX_IMPORTED_BYTES: usize = 3 * 1024 * 1024;

/// All slots together, when reading a file. Counts whole slots.
pub const MAX_SLOTS_READ_BYTES: usize = 256 * 1024;

/// A pairing or storage update code, before base64url.
pub const MAX_CARRIED_CODE_BYTES: usize = 64 * 1024;

/// The greatest tick a stamp can carry.
pub const MAX_TICK: u64 = u64::MAX >> 1;

/// Nesting of arrays and maps. The outermost counts as one.
pub const MAX_CBOR_DEPTH: usize = 16;
/// CBOR items in the body, counting the containers and map keys too.
pub const MAX_BODY_ITEMS: usize = 4_000_000;

/// The uploads that a device lists in its own notes.
pub const MAX_OWN_UPLOADS: usize = 1000;
/// The uploads that notes list of each file of another device.
pub const MAX_KNOWN_UPLOADS: usize = 20;

/// The secret of a one-time code. At least 1 byte. Checked when reading and when
/// editing.
pub const MAX_OTP_SECRET_BYTES: usize = 128;

// The parts of a passkey of a website, also checked when reading and when editing.
pub const MAX_CREDENTIAL_ID_BYTES: usize = 1023;
pub const MAX_RP_ID_BYTES: usize = 253;
pub const MAX_USER_HANDLE_BYTES: usize = 64;
/// For every algorithm except ES256, whose key has 32 bytes.
pub const MAX_OTHER_PRIVATE_KEY_BYTES: usize = 4096;

/// What a website sends to be signed. At least 1 byte.
pub const MAX_CHALLENGE_BYTES: usize = 1024;

// The limits from here on are checked when editing, not when reading.
pub const MAX_NAME_BYTES: usize = 1024;
pub const MAX_ACCOUNT_BYTES: usize = 1024;
/// The user name and the display name of a passkey, each.
pub const MAX_USER_NAME_BYTES: usize = 1024;
pub const MAX_ICON_BYTES: usize = 64;
pub const MAX_PASSWORD_BYTES: usize = 4 * 1024;
pub const MAX_NOTES_BYTES: usize = 64 * 1024;
pub const MAX_TOKEN_BYTES: usize = 64 * 1024;
pub const MAX_ADDRESS_BYTES: usize = 2 * 1024;
pub const MAX_WEBSITES: usize = 100;
/// The recovery codes of a website in one entry, and the text of each.
pub const MAX_SITE_RECOVERY_CODES: usize = 100;
pub const MAX_SITE_RECOVERY_CODE_BYTES: usize = 256;
