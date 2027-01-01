//! The recovery codes that a website gave for signing in without the second step (fields 18 and
//! 258, section 8 of the format). Not the code in a recovery kit of a vault: that is
//! [`RecoveryCode`](crate::RecoveryCode).

use std::collections::BTreeSet;
use std::fmt;
use std::mem::take;

use zeroize::Zeroizing;

use crate::ItemKey;
use crate::cbor::Value;
use crate::limits::{MAX_SITE_RECOVERY_CODE_BYTES, MAX_SITE_RECOVERY_CODES};

/// One recovery code of a website.
#[derive(Clone, PartialEq, Eq)]
pub struct SiteRecoveryCode {
    /// 16 random bytes that the client makes for each new code. It keeps them as long as the text
    /// stays the same.
    pub id: [u8; 16],
    pub text: Zeroizing<String>,
    /// Nothing takes this back from an id. In an edit, `false` changes nothing.
    pub used: bool,
}

/// Leaves everything out.
impl fmt::Debug for SiteRecoveryCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SiteRecoveryCode").finish_non_exhaustive()
    }
}

/// The value of field 18. Empty text if there is no code.
pub(crate) fn to_value(codes: Vec<SiteRecoveryCode>) -> Value {
    if codes.is_empty() {
        return Value::Text(String::new());
    }
    let pair = |mut code: SiteRecoveryCode| {
        let text = Value::Text(take(&mut *code.text));
        Value::Array(vec![Value::Bytes(code.id.to_vec()), text])
    };
    Value::Array(codes.into_iter().map(pair).collect())
}

/// The ids and texts in field 18, in their order. `None` if it has not the form of the format.
pub(crate) fn from_value(value: &Value) -> Option<Vec<([u8; 16], &str)>> {
    let pairs = match value {
        Value::Array(pairs) if !pairs.is_empty() => pairs,
        Value::Text(text) if text.is_empty() => return Some(vec![]),
        _ => return None,
    };
    let mut ids = BTreeSet::new();
    let codes: Vec<_> = pairs.iter().map(pair).collect::<Option<_>>()?;
    codes.iter().all(|(id, _)| ids.insert(*id)).then_some(codes)
}

fn pair(value: &Value) -> Option<([u8; 16], &str)> {
    let Value::Array(parts) = value else {
        return None;
    };
    match &parts[..] {
        [Value::Bytes(id), Value::Text(text)] if !text.is_empty() => {
            Some((<[u8; 16]>::try_from(&id[..]).ok()?, text))
        }
        _ => None,
    }
}

/// Whether the user entered more than there is room for.
pub(crate) fn are_too_long(value: &Value) -> bool {
    from_value(value).is_some_and(|codes| {
        codes.len() > MAX_SITE_RECOVERY_CODES || { codes.iter() }
            .any(|(_, text)| text.len() > MAX_SITE_RECOVERY_CODE_BYTES)
    })
}

/// The key of a used code in field 258.
pub(crate) fn mark_key(id: [u8; 16]) -> ItemKey {
    ItemKey(Value::Bytes(id.to_vec()))
}

/// Whether this can be an item of field 258. There is no value for "not used".
pub(crate) fn is_mark(key: &ItemKey, value: &Value) -> bool {
    matches!(&key.0, Value::Bytes(id) if id.len() == 16) && *value == Value::Uint(1)
}
