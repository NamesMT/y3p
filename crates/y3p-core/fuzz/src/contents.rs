//! Contents of a vault, as they are after decryption (sections 7 to 9 of the format, and
//! section 5 of merging).

use y3p_core::cbor::{compare, decode, encode};
use y3p_core::{
    DeviceId, Error, Field, HistoryField, Notes, Shared, Slots, content_digest, decode_body,
    encode_body,
};

use crate::{Input, NOW};

/// The device whose contents these are, unless they are those of a world.
const DEVICE: DeviceId = DeviceId([0x80; 8]);

/// Gives whether it is a field.
pub fn cbor(data: &[u8]) -> bool {
    let Ok(value) = decode(data) else {
        return false;
    };
    assert_eq!(**encode(&value).unwrap(), *data);
    assert!(compare(&value, &value).is_eq());
    let Ok(field) = Field::from_value(value) else {
        return false;
    };
    assert_eq!(**encode(&field.to_value()).unwrap(), *data);
    assert_eq!(field.join(&field), field);
    true
}

/// The minimum reader version, then the body. Gives whether it was accepted.
pub fn body(data: &[u8]) -> bool {
    let mut input = Input(data);
    let min_reader = u16::from(input.byte());
    let body = input.0;
    let Ok((shared, notes)) = decode_body(body, min_reader, DEVICE) else {
        return false;
    };
    look_at(&shared);
    if min_reader <= 1 {
        assert_eq!(**encode_body(&shared, &notes, DEVICE).unwrap(), *body);
    }
    true
}

/// Two bodies. Gives whether both were accepted.
pub fn merge(data: &[u8]) -> bool {
    let mut input = Input(data);
    let read = |body| decode_body(body, 1, DEVICE).map(|(shared, _)| shared);
    let (Ok(a), Ok(b)) = (read(input.part()), read(input.part())) else {
        return false;
    };

    let merged = a.merge(&b);
    assert!(b.merge(&a) == merged);
    assert!(a.merge(&a) == a);
    assert!(merged.merge(&a) == merged);
    assert!(merged.merge(&b) == merged);
    assert!(keeps_entries(&a, &merged) && keeps_entries(&b, &merged));
    look_at(&merged);
    let notes = Notes::default();
    let body = encode_body(&merged, &notes, DEVICE).unwrap();
    assert!(decode_body(&body, 1, DEVICE) == Ok((merged, notes)));
    true
}

/// Whether nothing is lost without an erased list that covers it: every other entry is there with
/// everything that it had.
fn keeps_entries(before: &Shared, merged: &Shared) -> bool {
    before.entries.iter().all(|(id, entry)| {
        let list = merged.erased.get(id);
        let there = merged.entries.get(id);
        list.is_some_and(|list| list.includes(&entry.included))
            || there.is_some_and(|there| there.join(entry) == *there)
    })
}

/// Reads everything that a client shows of it.
pub(crate) fn look_at(shared: &Shared) {
    for entry in shared.list() {
        for field in [
            HistoryField::Notes,
            HistoryField::Otp,
            HistoryField::Password,
            HistoryField::Token,
            HistoryField::SitePasskey,
            HistoryField::SiteRecoveryCodes,
        ] {
            shared.reveal(entry.id, field).unwrap();
        }
        let code = shared.code(entry.id, NOW).err();
        assert!(matches!(
            code,
            None | Some(Error::NotFound | Error::NotAllowedForType | Error::Locked)
        ));
    }
    content_digest(shared, &Slots::default()).unwrap();
}
