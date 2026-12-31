//! The passkeys of websites, as an entry holds them (section 8 of the format). In this crate,
//! "passkey" alone is the one that unlocks a vault.

use std::fmt;
use std::mem::take;

use zeroize::Zeroizing;

use crate::cbor::Value;
use crate::limits::{
    MAX_CREDENTIAL_ID_BYTES, MAX_OTHER_PRIVATE_KEY_BYTES, MAX_RP_ID_BYTES, MAX_USER_HANDLE_BYTES,
};
use crate::webauthn::is_private_key;

/// ECDSA with P-256 and SHA-256.
pub(crate) const ES256: u16 = 1;
const ES256_KEY_BYTES: usize = 32;
const PRF_SECRET_BYTES: usize = 32;

/// A passkey of a website with its private key, for a new entry
/// ([`Edit::SitePasskey`](crate::Edit::SitePasskey)). The edit checks the lengths and the key.
#[derive(Clone, PartialEq, Eq)]
pub struct SitePasskey {
    /// 1 to 1,023 bytes.
    pub credential_id: Vec<u8>,
    /// 1 is ES256. Never 0.
    pub algorithm: u16,
    /// For ES256 the number in 32 bytes, most significant byte first.
    pub private_key: Zeroizing<Vec<u8>>,
    /// 32 bytes.
    pub prf_secret: Option<Zeroizing<Vec<u8>>>,
    /// Whether its signature counter is the time in seconds. Otherwise it is always zero.
    pub counts_by_time: bool,
    /// 1 to 253 bytes.
    pub rp_id: String,
    /// At most 64 bytes. Empty: only the credential id finds the passkey.
    pub user_handle: Vec<u8>,
    pub user_name: Zeroizing<String>,
    pub display_name: Zeroizing<String>,
    pub created_ms: u64,
}

/// What a list shows of a passkey, also in a locked entry: nothing secret.
#[derive(Clone, PartialEq, Eq)]
pub struct SitePasskeyInfo {
    pub credential_id: Vec<u8>,
    /// 1 is ES256.
    pub algorithm: u16,
    pub rp_id: String,
    pub user_handle: Vec<u8>,
    /// As the website gave it.
    pub user_name: Zeroizing<String>,
    pub display_name: Zeroizing<String>,
    pub created_ms: u64,
}

/// Shows nothing of it.
impl fmt::Debug for SitePasskey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SitePasskey").finish_non_exhaustive()
    }
}

/// Shows nothing of it.
impl fmt::Debug for SitePasskeyInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SitePasskeyInfo").finish_non_exhaustive()
    }
}

impl SitePasskey {
    /// The secret one and the readable one.
    pub(crate) fn into_values(mut self) -> [Value; 2] {
        let algorithm = Value::Uint(self.algorithm.into());
        let credential_id = Value::Bytes(take(&mut self.credential_id));
        let rp_id = Value::Text(take(&mut self.rp_id));
        let user_handle = Value::Bytes(take(&mut self.user_handle));
        let prf_secret = self.prf_secret.as_mut();
        let secret = Value::Array(vec![
            algorithm.clone(),
            credential_id.clone(),
            rp_id.clone(),
            user_handle.clone(),
            Value::Bytes(take(&mut self.private_key)),
            prf_secret.map_or(Value::Null, |secret| Value::Bytes(take(secret))),
            Value::Uint(self.counts_by_time.into()),
        ]);
        let info = Value::Array(vec![
            algorithm,
            credential_id,
            rp_id,
            user_handle,
            Value::Text(take(&mut self.user_name)),
            Value::Text(take(&mut self.display_name)),
            Value::Uint(self.created_ms),
        ]);
        [secret, info]
    }
}

impl SitePasskeyInfo {
    /// Reads field 257. `None` if it has not the form of the format.
    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        if !is_info(value) {
            return None;
        }
        match parts(value) {
            [
                Value::Uint(algorithm),
                Value::Bytes(credential_id),
                Value::Text(rp_id),
                Value::Bytes(user_handle),
                Value::Text(user_name),
                Value::Text(display_name),
                Value::Uint(created_ms),
            ] => Some(Self {
                credential_id: credential_id.clone(),
                algorithm: u16::try_from(*algorithm).ok()?,
                rp_id: rp_id.clone(),
                user_handle: user_handle.clone(),
                user_name: user_name.clone().into(),
                display_name: display_name.clone().into(),
                created_ms: *created_ms,
            }),
            _ => None,
        }
    }
}

/// The items of an array, or none.
fn parts(value: &Value) -> &[Value] {
    match value {
        Value::Array(parts) => parts,
        _ => &[],
    }
}

/// Algorithm, credential id, RP ID and user handle: what both values begin with.
fn is_identity(parts: &[Value]) -> bool {
    matches!(parts, [
        Value::Uint(1..=0xffff),
        Value::Bytes(credential_id),
        Value::Text(rp_id),
        Value::Bytes(user_handle),
    ] if (1..=MAX_CREDENTIAL_ID_BYTES).contains(&credential_id.len())
        && (1..=MAX_RP_ID_BYTES).contains(&rp_id.len())
        && user_handle.len() <= MAX_USER_HANDLE_BYTES)
}

/// Whether this is a passkey with its private key. A file can hold something else in this place:
/// then the passkey cannot be used.
pub(crate) fn is_secret_value(value: &Value) -> bool {
    let Some((identity, rest)) = parts(value).split_first_chunk::<4>() else {
        return false;
    };
    let [algorithm, ..] = identity;
    is_identity(identity)
        && matches!(rest, [Value::Bytes(key), prf_secret, Value::Uint(0..=1)]
        if (if *algorithm == Value::Uint(ES256.into()) {
            key.len() == ES256_KEY_BYTES
        } else {
            (1..=MAX_OTHER_PRIVATE_KEY_BYTES).contains(&key.len())
        }) && match prf_secret {
            Value::Null => true,
            Value::Bytes(secret) => secret.len() == PRF_SECRET_BYTES,
            _ => false,
        })
}

/// What only field 17 has.
pub(crate) struct Private<'a> {
    pub key: &'a [u8],
    pub prf_secret: Option<&'a [u8]>,
    pub counts_by_time: bool,
}

/// The private parts of a passkey that has its form.
pub(crate) fn private(secret: &Value) -> Option<Private<'_>> {
    match parts(secret) {
        [.., Value::Bytes(key), prf_secret, Value::Uint(counter)] if is_secret_value(secret) => {
            Some(Private {
                key,
                prf_secret: match prf_secret {
                    Value::Bytes(secret) => Some(secret),
                    _ => None,
                },
                counts_by_time: *counter == 1,
            })
        }
        _ => None,
    }
}

/// Whether a client may write this passkey. A file can have one with a key that is none.
pub(crate) fn can_be_written(secret: &Value) -> bool {
    let is_es256 = parts(secret).first() == Some(&Value::Uint(ES256.into()));
    !is_es256 || private(secret).is_some_and(|private| is_private_key(private.key))
}

/// Whether this is what field 257 holds.
pub(crate) fn is_info(value: &Value) -> bool {
    let Some((identity, rest)) = parts(value).split_first_chunk::<4>() else {
        return false;
    };
    is_identity(identity) && matches!(rest, [Value::Text(_), Value::Text(_), Value::Uint(_)])
}

/// The user name and the display name in field 257.
pub(crate) fn names(info: &Value) -> impl Iterator<Item = &Value> {
    parts(info).iter().skip(4).take(2)
}

/// The credential id of a passkey that has its form.
pub(crate) fn credential_id(secret: &Value) -> Option<&[u8]> {
    match parts(secret) {
        [_, Value::Bytes(id), ..] if is_secret_value(secret) => Some(id),
        _ => None,
    }
}

/// Whether the two are about the same passkey, and both have their form.
pub(crate) fn fit(secret: &Value, info: &Value) -> bool {
    is_secret_value(secret) && is_info(info) && parts(secret).get(..4) == parts(info).get(..4)
}
