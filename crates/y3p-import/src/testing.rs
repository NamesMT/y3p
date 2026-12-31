//! Helpers for the tests.

use crate::{Algorithm, Found, Item, Otp, Reason, Secret};

/// An entry without notes and websites. An empty account is none.
pub(crate) fn item(
    name: &str,
    account: &str,
    secret: &[u8],
    algorithm: Algorithm,
    digits: u8,
    period: u16,
) -> Item {
    Item {
        name: name.to_owned().into(),
        account: (!account.is_empty()).then(|| account.to_owned().into()),
        notes: None,
        websites: Vec::new(),
        secret: Secret::Otp(Otp {
            secret: secret.to_vec().into(),
            algorithm,
            digits,
            period,
        }),
        extra: None,
    }
}

/// What the code of an entry is calculated from. Panics if it has none.
pub(crate) fn otp(item: &mut Item) -> &mut Otp {
    match &mut item.secret {
        Secret::Otp(otp) => otp,
        _ => panic!("no code"),
    }
}

/// Position, name and reason of everything that was refused.
pub(crate) fn refused(found: &Found) -> Vec<(usize, Option<&str>, Reason)> {
    let refused = found.refused.iter();
    refused
        .map(|entry| {
            let name = entry.name.as_ref().map(|name| name.as_str());
            (entry.position, name, entry.reason)
        })
        .collect()
}
