//! Secrets that only a later version knows: histories with a field number from 19 to 255 in an
//! entry (section 8 of the format). This version locks them like those that it knows. And what a
//! comparison says about an entry with the extra lock, and what nobody sees of the passkey of a
//! website.

use std::collections::BTreeMap;

use super::testing::{
    Machine, NOW, Other, World, conflict, entry_of, example, history, key, name, password, place,
    snapshot, text, trashed, with_password,
};
use super::{Copied, Credential, Difference, OtherCopy, Pick, Vault};
use crate::cbor::{Value, encode};
use crate::crypto::{derive, seal};
use crate::limits::MAX_TICK;
use crate::lock::LOCKED;
use crate::test_tools::example_lock;
use crate::testing::{A, B, C, at};
use crate::{
    Approval, Edit, Entry, EntryId, EntryLock, EntrySummary, EntryType, Error, Field, History,
    HistoryField, Lock, Locks, Record, Seen, SitePasskey, SitePasskeyInfo, Stamp, VaultId, Version,
    decode_body, encode_body,
};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const E: EntryId = EntryId([0xe1; 16]);
const NONCES: [u8; 24] = [7; 24];

fn lock() -> Lock {
    Approval::for_tests(&example()).into_lock()
}

fn lock_of(id: EntryId) -> EntryLock {
    lock().entry(id)
}

fn both(lock: &Lock) -> Locks<'_> {
    Locks {
        here: Some(lock),
        there: Some(lock),
    }
}

/// The formula in section 3 of the lock, for the entry `E`.
fn sealed_bytes(field: u8, nonce: [u8; 24], contents: &[u8]) -> Value {
    let (vault, _) = place();
    let key = example_lock();
    let key = derive(&[key.as_bytes()], &[], &[b"y3p/1/lock", &vault.0, &E.0]);
    let length = u32::try_from(contents.len()).unwrap().to_be_bytes();
    let mut plain = [&length[..], contents].concat();
    plain.resize(plain.len().next_multiple_of(64), 0);
    let sealed = seal(&key, &nonce, &[field], &plain).unwrap();
    Value::Bytes([&nonce[..], &sealed].concat())
}

fn sealed(field: u8, nonce: u8, value: &Value) -> Value {
    sealed_bytes(field, [nonce; 24], &encode(value).unwrap())
}

/// Values that a later version could write.
fn codes() -> Value {
    Value::Array(vec![text("one"), Value::Bytes(vec![1, 2]), Value::Null])
}

fn version(at: Stamp, value: Value) -> Field {
    let mut history = History::default();
    history.write(at, value).unwrap();
    Field::History(history)
}

/// The example with this entry alone.
fn vault_with(entry: Entry) -> Vault {
    let mut vault = example();
    vault.shared.entries = [(E, entry)].into();
    vault
}

fn values(vault: &Vault, field: u64) -> Vec<Value> {
    match &vault.shared.entries[&E].fields[&field] {
        Field::History(history) => history.versions.values().map(|v| v.value.clone()).collect(),
        other => panic!("another kind: {other:?}"),
    }
}

fn is_sealed(value: &Value) -> bool {
    matches!(value, Value::Bytes(_))
}

fn summary(vault: &Vault) -> EntrySummary {
    vault
        .list()
        .into_iter()
        .find(|entry| entry.id == E)
        .unwrap()
}

/// Whether the client says that it is locked, and that a part of it is not.
fn said(vault: &Vault) -> (bool, bool) {
    let entry = summary(vault);
    (entry.locked, entry.partly_locked)
}

fn on(at: Stamp) -> Field {
    Field::Single(at, Value::Uint(1))
}

/// Whether a file can hold this entry.
#[allow(clippy::panic_in_result_fn)]
fn reads(entry: &Entry, min_reader: u16) -> Result<(), Error> {
    let mut other = Other::new(B, 1);
    other.shared.entries = BTreeMap::new();
    let body = encode_body(&other.shared, &other.notes, B).unwrap();
    let mut pairs = crate::cbor::decode(&body).unwrap().into_map().unwrap();
    let fields = entry.fields.iter();
    let fields = fields.map(|(number, field)| (*number, field.to_value()));
    let parts = Value::Map(vec![
        (1, Value::Uint(entry.kind)),
        (2, entry.included.to_value()),
        (3, Value::Map(fields.collect())),
    ]);
    let id = Value::Bytes(E.0.to_vec());
    pairs[2].1 = Value::Array(vec![Value::Array(vec![id, parts])]);
    let body = encode(&Value::Map(pairs)).unwrap();
    let read = decode_body(&body, min_reader, B).map(|_| ());
    // The same rules hold for writing.
    if min_reader == 1 {
        other.shared.entries = [(E, entry.clone())].into();
        let written = encode_body(&other.shared, &other.notes, B).map(|_| ());
        assert_eq!(written, read);
    }
    read
}

// Reading.

#[test]
fn a_byte_string_in_a_later_secret_has_the_form_of_a_sealed_value() {
    let bytes = |length| Value::Bytes(vec![0; length]);
    for field in [19, 255] {
        for min_reader in [1, 2] {
            let read = |value| {
                reads(
                    &entry_of(2, &[(field, version(at(A, 5), value))]),
                    min_reader,
                )
            };
            for length in [0, 16, 40, 103, 105, 167] {
                assert_eq!(read(bytes(length)), Err(Error::InvalidContents), "{length}");
            }
            for value in [
                bytes(104),
                bytes(168),
                codes(),
                Value::Null,
                text(""),
                Value::Map(vec![(1, bytes(3))]),
            ] {
                assert_eq!(read(value), Ok(()));
            }
        }
        // Only a history is a secret.
        for other in [
            Field::Single(at(A, 5), bytes(3)),
            Field::Mark(bytes(3)),
            Field::Items([(crate::ItemKey(bytes(3)), (at(A, 5), bytes(3)))].into()),
        ] {
            assert_eq!(reads(&entry_of(2, &[(field, other)]), 1), Ok(()));
        }
    }
    for field in [0, 11, 15, 256, u64::MAX] {
        let entry = entry_of(2, &[(field, version(at(A, 5), bytes(3)))]);
        assert_eq!(reads(&entry, 1), Ok(()), "{field}");
    }
}

/// The settings and devices have no secrets.
#[test]
fn only_an_entry_has_later_secrets() {
    let mut other = Other::new(B, 1);
    let field = version(at(A, 5), Value::Bytes(vec![1]));
    other.shared.settings.insert(19, field.clone());
    other
        .shared
        .devices
        .values_mut()
        .next()
        .unwrap()
        .insert(19, field.clone());
    let record = Record::from([(19, field)]);
    other.shared.unknown.insert(16, [(vec![1], record)].into());
    assert!(encode_body(&other.shared, &other.notes, B).is_ok());
}

// Joining.

#[test]
fn a_sealed_later_secret_wins_over_the_plain_one_in_both_orders() {
    for field in [19, 255] {
        let number = u8::try_from(field).unwrap();
        // Texts, arrays and maps have greater bytes than a byte string.
        for plain in [codes(), text("codes"), Value::Map(vec![]), Value::Null] {
            let sealed = sealed(number, 1, &plain);
            let one = entry_of(2, &[(field, version(at(A, 5), plain.clone()))]);
            let other = entry_of(2, &[(field, version(at(A, 5), sealed.clone()))]);
            for joined in [one.join(&other), other.join(&one)] {
                assert!(joined == other, "{field}");
            }
        }
    }
}

#[test]
fn what_is_no_later_secret_joins_as_always() {
    let (bytes, plain) = (Value::Bytes(vec![0; 104]), text("greater"));
    let singles = |field| {
        let one = |value: &Value| entry_of(2, &[(field, Field::Single(at(A, 5), value.clone()))]);
        [one(&bytes), one(&plain)]
    };
    let histories = |field| {
        let one = |value: &Value| entry_of(2, &[(field, version(at(A, 5), value.clone()))]);
        [one(&bytes), one(&plain)]
    };
    for [sealed, plain] in [singles(19), histories(256), histories(11)] {
        assert!(sealed.join(&plain) == plain);
        assert!(plain.join(&sealed) == plain);
    }
    // The higher kind wins, also over a sealed value.
    let mark = entry_of(2, &[(19, Field::Mark(Value::Null))]);
    let mut expected = histories(19)[0].join(&mark);
    expected.included = mark.included.clone();
    assert!(expected == mark);
    let [sealed, _] = histories(19);
    let single = entry_of(2, &[(19, Field::Single(at(B, 9), Value::Null))]);
    assert!(sealed.join(&single).fields == sealed.fields);
    assert!(single.join(&sealed).fields == sealed.fields);
}

// The lock.

#[test]
fn locking_seals_later_secrets_last_and_by_their_number() {
    let two = conflict(&[(at(A, 5), "same"), (at(B, 6), "same")]);
    let mut vault = vault_with(entry_of(
        2,
        &[
            (7, history(&[(at(A, 1), "old"), (at(A, 2), "new")])),
            (19, version(at(A, 3), codes())),
            (21, two),
            (20, Field::Single(at(A, 7), text("no secret"))),
            (255, version(at(A, 4), Value::Null)),
            (256, version(at(A, 8), text("no secret"))),
        ],
    ));
    vault.notes.last_tick = 9;
    let env = &mut Machine::at(NOW);
    env.given = (1..=5).flat_map(|nonce| [nonce; 24]).collect();
    vault.lock_entry(env, &lock_of(E)).unwrap();
    assert!(env.given.is_empty());
    assert_eq!(
        values(&vault, 7),
        [sealed(7, 1, &text("old")), sealed(7, 2, &text("new"))]
    );
    assert_eq!(values(&vault, 19), [sealed(19, 3, &codes())]);
    let same = sealed(21, 4, &text("same"));
    assert_eq!(values(&vault, 21), [same.clone(), same]);
    assert_eq!(values(&vault, 255), [sealed(255, 5, &Value::Null)]);
    let fields = &vault.shared.entries[&E].fields;
    assert_eq!(fields[&20], Field::Single(at(A, 7), text("no secret")));
    assert_eq!(values(&vault, 256), [text("no secret")]);
    assert_eq!(said(&vault), (true, false));
    assert!(vault.save(env).is_ok());
}

#[test]
fn a_later_secret_alone_locks_an_entry() {
    let env = &mut Machine::at(NOW);
    // Also in a type that has none of the known secrets.
    for kind in [1, 2, 3, 9] {
        let current = version(at(B, 6), sealed(19, 1, &codes()));
        let vault = vault_with(entry_of(kind, &[(19, current)]));
        assert_eq!(said(&vault), (true, false), "{kind}");
        assert!(summary(&vault).sealed.is_empty());
    }
    let current = version(at(B, 6), sealed(19, 1, &codes()));
    let mut vault = vault_with(entry_of(2, &[(19, current)]));
    let refused = vault.edit(env, E, vec![password("new")]);
    assert_eq!(refused, Err(Error::Locked));
    let key = lock_of(E);
    vault.edit_locked(env, &key, vec![password("new")]).unwrap();
    assert!(is_sealed(&values(&vault, 7)[0]));

    // An earlier version that is sealed does not lock it.
    let mut earlier = History::default();
    earlier.write(at(B, 6), sealed(19, 1, &codes())).unwrap();
    earlier.write(at(B, 7), codes()).unwrap();
    let mut vault = vault_with(entry_of(2, &[(19, Field::History(earlier))]));
    assert_eq!(said(&vault), (false, false));
    assert_eq!(vault.edit(env, E, vec![password("new")]), Ok(()));
}

#[test]
fn a_plain_later_secret_in_a_locked_entry_is_sealed_with_the_next_key() {
    let locked = |kind, value: Value| {
        let secret = version(at(B, 6), value);
        vault_with(entry_of(kind, &[(LOCKED, on(at(A, 5))), (200, secret)]))
    };
    assert_eq!(said(&locked(2, text(""))), (true, false));
    assert_eq!(said(&locked(9, Value::Null)), (true, true));
    let env = &mut Machine::at(NOW);
    let key = lock_of(E);
    let mut vault = locked(2, Value::Null);
    assert_eq!(said(&vault), (true, true));

    // Without the key it stays, whatever is edited.
    vault.edit(env, E, vec![name("new")]).unwrap();
    assert_eq!(values(&vault, 200), [Value::Null]);
    vault.trash(env, E).unwrap();
    vault.restore(env, E).unwrap();
    assert_eq!(said(&vault), (true, true));

    let mut again = vault_with(vault.shared.entries[&E].clone());
    vault.edit_locked(env, &key, vec![name("newer")]).unwrap();
    assert_eq!(said(&vault), (true, false));
    let tick = again.notes.last_tick;
    again.lock_entry(env, &key).unwrap();
    assert_eq!(said(&again), (true, false));
    // It was locked already, so only the value changed.
    assert_eq!(again.notes.last_tick, tick);
}

#[test]
fn unlocking_for_good_opens_later_secrets_and_then_takes_the_last_tick() {
    let env = &mut Machine::at(NOW);
    let mut secret = History::default();
    secret.write(at(B, 3), codes()).unwrap();
    secret.write(at(B, 4), Value::Null).unwrap();
    let fields = [
        (7, history(&[(at(A, 5), "hunter22")])),
        (19, Field::History(secret)),
        // Not in use in this type.
        (8, history(&[(at(A, 6), "token")])),
        (30, version(at(B, 7), text(""))),
    ];
    let mut vault = vault_with(entry_of(2, &fields));
    let key = lock_of(E);
    vault.lock_entry(env, &key).unwrap();
    vault.unlock_entry(env, &key).unwrap();
    assert_eq!(said(&vault), (false, false));
    let entry = &vault.shared.entries[&E];
    let last = |field: u64| *entry.fields[&field].stamps().last().unwrap();
    assert!(last(7) < last(19) && last(19) < last(LOCKED));
    assert_eq!(last(LOCKED).tick, vault.notes.last_tick);
    assert_eq!(last(30), at(B, 7));
    let secret = values(&vault, 19);
    assert!(is_sealed(&secret[0]) && is_sealed(&secret[1]));
    assert_eq!(secret[2..], [Value::Null]);
    assert!(values(&vault, 8).iter().all(is_sealed));
    let saved = vault.save(env).unwrap();
    assert!(vault.open_copy(&saved.file).unwrap().shared == vault.shared);

    // Nothing is locked any more.
    let refused = vault.unlock_entry(env, &key);
    assert_eq!(refused, Err(Error::NotAllowedForType));
}

/// The client says something else to somebody who can end the conflict here, and to somebody who
/// needs an update for that.
#[test]
fn a_conflict_that_only_a_later_version_shows_keeps_an_entry_locked() {
    let env = &mut Machine::at(NOW);
    let hidden = conflict(&[(at(A, 5), "one"), (at(B, 6), "two")]);
    let known = conflict(&[(at(A, 7), "red"), (at(B, 8), "blue")]);
    let mut vault = vault_with(entry_of(2, &[(7, known), (19, hidden.clone())]));
    let key = lock_of(E);
    assert_eq!(vault.unlock_entry(env, &key), Err(Error::NotAllowedForType));
    vault.lock_entry(env, &key).unwrap();
    assert_eq!(vault.unlock_entry(env, &key), Err(Error::NotAllowedForType));
    let password = HistoryField::Password;
    vault.choose_version(env, E, password, at(A, 7)).unwrap();
    assert!(summary(&vault).conflicts.is_empty());
    let before = snapshot(&vault);
    assert_eq!(vault.unlock_entry(env, &key), Err(Error::NeedsNewerVersion));
    assert_eq!(snapshot(&vault), before);

    // Not a conflict in something that is no secret.
    let mut vault = vault_with(entry_of(2, &[(LOCKED, on(at(A, 9))), (256, hidden)]));
    assert_eq!(vault.unlock_entry(env, &key), Ok(()));
}

#[test]
fn a_later_secret_that_does_not_open_stays_as_it_is() {
    let nested = |depth| (0..depth).fold(Value::Uint(1), |value, _| Value::Array(vec![value]));
    let encoded = |value: &Value| encode(value).unwrap().to_vec();
    let unlocks = |bytes: &[u8]| {
        let secret = version(at(B, 6), sealed_bytes(19, NONCES, bytes));
        let mut vault = vault_with(entry_of(2, &[(19, secret)]));
        vault
            .unlock_entry(&mut Machine::at(NOW), &lock_of(E))
            .map(|()| values(&vault, 19)[1].clone())
    };
    for value in [
        nested(8),
        nested(0),
        codes(),
        Value::Null,
        Value::Array(vec![]),
    ] {
        assert_eq!(unlocks(&encoded(&value)), Ok(value));
    }
    for value in [
        nested(9),
        Value::Map(vec![(1, nested(8))]),
        text(""),
        Value::Bytes(vec![1; 104]),
        Value::Bytes(vec![]),
    ] {
        assert_eq!(unlocks(&encoded(&value)), Err(Error::InvalidContents));
    }
    for bytes in [&[][..], &[0x81], &[0x18, 1], &[1, 1]] {
        assert_eq!(unlocks(bytes), Err(Error::InvalidContents), "{bytes:?}");
    }
    let elsewhere = version(at(B, 6), sealed(20, 1, &codes()));
    let mut vault = vault_with(entry_of(2, &[(19, elsewhere)]));
    let env = &mut Machine::at(NOW);
    let refused = vault.unlock_entry(env, &lock_of(E));
    assert_eq!(refused, Err(Error::Damaged));
    // The rest of the entry works.
    vault
        .edit_locked(env, &lock_of(E), vec![password("new")])
        .unwrap();
}

/// What a file can have at the place of a value is as deep as what can be sealed.
#[test]
fn the_deepest_value_of_a_file_can_be_sealed() {
    let deepest = (0..8).fold(Value::Uint(1), |value, _| Value::Array(vec![value]));
    let entry = entry_of(2, &[(19, version(at(A, 5), deepest.clone()))]);
    assert_eq!(reads(&entry, 1), Ok(()));
    let too_deep = entry_of(2, &[(19, version(at(A, 5), Value::Array(vec![deepest])))]);
    assert!(encode_body(&vault_with(too_deep).shared, &Default::default(), B).is_err());
    let mut vault = vault_with(entry);
    let env = &mut Machine::at(NOW);
    vault.lock_entry(env, &lock_of(E)).unwrap();
    vault.unlock_entry(env, &lock_of(E)).unwrap();
    assert!(vault.save(env).is_ok());
}

/// A forged file can have these. Comparing each with all others would take minutes.
#[test]
fn many_later_secrets_are_sealed_and_compared_quickly() {
    let many = |first: u64| {
        let mut many = History::default();
        for tick in first..first + 20_000 {
            let version = Version {
                value: text(&tick.to_string()),
                seen: Seen::default(),
            };
            many.versions.insert(at(B, tick), version);
        }
        entry_of(2, &[(19, Field::History(many))])
    };
    let env = &mut Machine::at(NOW);
    let mut vault = vault_with(many(1));
    vault.lock_entry(env, &lock_of(E)).unwrap();
    assert!(values(&vault, 19).iter().all(is_sealed));
    let other = vault_with(many(10_000)).as_copy();
    let lock = lock();
    assert_eq!(vault.compare(&other, both(&lock)).unwrap().len(), 1);
}

// Earlier copies.

fn file_with(entry: Entry, min_reader: u16) -> Vec<u8> {
    let mut other = Other::new(C, 7);
    other.shared.entries = [(E, entry)].into();
    other.file_for(min_reader, place().0, &key())
}

#[test]
fn a_later_secret_is_sealed_in_earlier_copies() {
    let vault = example();
    let secret = version(at(B, 6), codes());
    let file = file_with(entry_of(9, &[(19, secret.clone())]), 1);
    let env = &mut Machine::at(NOW);
    // The value, then the file salt and nonce.
    env.given = [vec![1; 24], vec![2; 32], vec![3; 24]].concat();
    let copy = vault
        .seal_copy(env, &[&lock_of(E)], &file)
        .unwrap()
        .unwrap();
    assert!(env.given.is_empty());
    assert_eq!(copy[41..97], [vec![2; 32], vec![3; 24]].concat());
    assert_eq!(copy[23..41], file[23..41]);
    let opened = vault.open_copy(&copy).unwrap();
    let expected = version(at(B, 6), sealed(19, 1, &codes()));
    assert!(opened.shared.entries[&E] == entry_of(9, &[(19, expected)]));
    assert_eq!(vault.seal_copy(env, &[&lock_of(E)], &copy), Ok(None));

    let nothing = file_with(entry_of(2, &[(256, secret)]), 1);
    assert_eq!(vault.seal_copy(env, &[&lock_of(E)], &nothing), Ok(None));
}

/// The entry can be in it, so the client says that the copy still has the secret.
#[test]
fn a_copy_that_needs_a_newer_version_is_not_sealed() {
    let vault = example();
    let env = &mut Machine::at(NOW);
    env.fills = 0;
    let empty = entry_of(2, &[]);
    for entry in [entry_of(2, &[(7, history(&[(at(A, 5), "a")]))]), empty] {
        let file = file_with(entry, 2);
        for id in [E, EntryId([7; 16])] {
            let refused = vault.seal_copy(env, &[&lock_of(id)], &file);
            assert_eq!(refused, Err(Error::NeedsNewerVersion));
        }
    }
    let mut other = Other::new(C, 7);
    other.shared.entries.clear();
    let foreign = other.file_for(2, VaultId([9; 16]), &key());
    let refused = vault.seal_copy(env, &[&lock_of(E)], &foreign);
    assert_eq!(refused, Err(Error::WrongPlace));
}

// Comparing, bringing back and copying.

fn copy_with(entry: Entry) -> OtherCopy {
    example().open_copy(&file_with(entry, 1)).unwrap()
}

fn compared(vault: &Vault, copy: &OtherCopy) -> Vec<Difference> {
    vault.compare(copy, both(&lock())).unwrap()
}

#[test]
fn a_later_secret_is_compared_by_what_is_inside() {
    let one = |value| entry_of(2, &[(19, version(at(A, 5), value))]);
    let vault = vault_with(one(sealed(19, 1, &codes())));
    let same = copy_with(one(sealed(19, 2, &codes())));
    assert_eq!(compared(&vault, &same), []);
    assert_eq!(compared(&vault, &copy_with(one(codes()))), []);
    let none = vault.compare(&same, Locks::default());
    assert_eq!(none, Err(Error::Locked));

    let other = copy_with(one(sealed(19, 1, &text("other"))));
    let found = compared(&vault, &other);
    assert_eq!(found.len(), 1);
    assert!(!found[0].can_take && found[0].fields.is_empty());
    let picks = [Pick {
        id: E,
        fields: None,
    }];
    let mut vault = vault;
    let refused = vault.bring_back(&mut Machine::at(NOW), &other, &picks, both(&lock()));
    assert_eq!(refused, Err(Error::NotAllowedForType));
}

#[test]
fn null_is_a_value_of_a_later_secret() {
    let one = |field, value| entry_of(2, &[(field, version(at(A, 5), value))]);
    let nothing = || entry_of(2, &[]);
    let differs =
        |here: Entry, there: Entry| !compared(&vault_with(here), &copy_with(there)).is_empty();
    for field in [19, 255] {
        assert!(differs(nothing(), one(field, Value::Null)));
        assert!(differs(one(field, text("")), one(field, Value::Null)));
        assert!(differs(one(field, codes()), one(field, Value::Null)));
        assert!(!differs(one(field, Value::Null), one(field, Value::Null)));
        assert!(!differs(nothing(), one(field, text(""))));
        assert!(!differs(one(field, Value::Null), one(field, text(""))));
    }
    // Everywhere else it is none.
    assert!(!differs(nothing(), one(256, Value::Null)));
    let single = entry_of(2, &[(19, Field::Single(at(A, 5), Value::Null))]);
    assert!(!differs(nothing(), single));
}

#[test]
fn a_lost_later_secret_lists_an_entry_in_the_trash_of_a_copy() {
    let one = |field, value| entry_of(2, &[(field, version(at(A, 5), value))]);
    let found = |here: Entry, there: Entry| {
        let vault = vault_with(here);
        compared(&vault, &copy_with(trashed(there)))
    };
    for value in [codes(), Value::Null, sealed(19, 1, &codes())] {
        for here in [
            one(19, text("other")),
            one(7, text("a")),
            trashed(one(7, text("a"))),
        ] {
            let found = found(here, one(19, value.clone()));
            assert_eq!(found.len(), 1);
            assert!(found[0].fields.is_empty() && !found[0].can_take);
            assert!(found[0].there.in_trash.is_some());
        }
    }
    // Nothing would be lost.
    assert_eq!(
        found(one(19, codes()), one(19, sealed(19, 1, &codes()))),
        []
    );
    assert_eq!(found(one(7, text("a")), one(19, text(""))), []);
    assert_eq!(found(one(7, text("a")), one(256, codes())), []);
    let mut kept = History::default();
    kept.write(at(A, 5), codes()).unwrap();
    kept.write(at(A, 6), text("newer")).unwrap();
    let kept = entry_of(2, &[(19, Field::History(kept))]);
    assert_eq!(found(kept, one(19, codes())), []);
    // It is another kind here, and has no versions.
    let single = entry_of(2, &[(19, Field::Single(at(A, 9), codes()))]);
    assert_eq!(found(single, one(19, codes())).len(), 1);
}

#[test]
fn an_entry_with_a_later_secret_is_not_copied_and_asks_for_no_key() {
    let secret = version(at(A, 5), sealed(19, 1, &codes()));
    let vault = vault_with(entry_of(2, &[(19, secret)]));
    let mut target = example();
    target.id = VaultId([9; 16]);
    target.shared.entries.clear();
    let env = &mut Machine::at(NOW);
    let copied = vault.copy_to(env, &mut target, None, true, false, Locks::default());
    let expected = Copied {
        refused: vec![E],
        ..Copied::default()
    };
    assert_eq!(copied, Ok(expected));
}

/// A file with it must open, or one wrong value would take the whole vault with it.
#[test]
fn a_value_of_a_wrong_form_harms_nothing_from_17_on() {
    for (field, number) in [(17, 17), (200, 200_u8)] {
        for value in [text("no secret"), codes(), Value::Null, Value::Uint(1)] {
            let entry = |tick, value| entry_of(2, &[(field, version(at(A, tick), value))]);
            let one = entry(5, value.clone());
            assert_eq!(reads(&one, 1), Ok(()));
            assert!(one.join(&entry(6, codes())) == entry(6, codes()).join(&one));

            let mut vault = vault_with(one.clone());
            assert_eq!(compared(&vault, &copy_with(one)), []);
            let copied = |vault: &Vault, locks| {
                let mut target = example();
                target.id = VaultId([9; 16]);
                target.shared.entries.clear();
                let env = &mut Machine::at(NOW);
                let copied = vault.copy_to(env, &mut target, None, true, true, locks);
                (copied.unwrap().refused.is_empty(), target)
            };
            // Only what this version knows goes to another vault.
            let (is_copied, target) = copied(&vault, Locks::default());
            assert_eq!(is_copied, field == 17);
            if is_copied {
                assert_eq!(values(&target, field), std::slice::from_ref(&value));
            }

            let env = &mut Machine::at(NOW);
            env.given = vec![1; 24];
            vault.lock_entry(env, &lock_of(E)).unwrap();
            assert_eq!(values(&vault, field), [sealed(number, 1, &value)]);
            vault.unlock_entry(env, &lock_of(E)).unwrap();
            assert_eq!(values(&vault, field).last(), Some(&value));
            if field == 17 {
                let shown = vault.reveal(E, HistoryField::SitePasskey).unwrap();
                assert!(shown[0].unreadable && shown[0].value.is_empty());
                assert_eq!(summary(&vault).site_passkey, None);
            }
        }
    }
}

/// Not even with the key of the extra lock.
#[test]
fn nothing_shows_the_private_key() {
    let made = SitePasskey {
        credential_id: vec![1; 16],
        algorithm: 1,
        private_key: vec![0x5a; 32].into(),
        prf_secret: Some(vec![0x5b; 32].into()),
        counts_by_time: true,
        rp_id: "login.example".to_owned(),
        user_handle: b"alex".to_vec(),
        user_name: "alex".to_owned().into(),
        display_name: "Alex".to_owned().into(),
        created_ms: NOW,
    };
    let expected = SitePasskeyInfo {
        credential_id: made.credential_id.clone(),
        algorithm: 1,
        rp_id: made.rp_id.clone(),
        user_handle: made.user_handle.clone(),
        user_name: made.user_name.clone(),
        display_name: made.display_name.clone(),
        created_ms: NOW,
    };
    assert_eq!(
        format!("{made:?} {expected:?}"),
        "SitePasskey { .. } SitePasskeyInfo { .. }"
    );

    let (mut vault, env) = (example(), &mut Machine::at(NOW));
    let id = vault.add_entry(env, EntryType::Password, vec![Edit::SitePasskey(made)]);
    let id = id.unwrap();
    let info = |vault: &Vault| {
        let list = vault.list().into_iter();
        list.filter(|entry| entry.id == id)
            .find_map(|entry| entry.site_passkey)
    };
    assert_eq!(info(&vault).as_ref(), Some(&expected));
    let field = HistoryField::SitePasskey;
    let shown = vault.reveal(id, field).unwrap();
    assert_eq!(shown.len(), 1);
    assert!(shown[0].value.is_empty() && !shown[0].unreadable);
    assert_eq!(shown[0].site_passkey.as_ref(), Some(&expected));

    let lock = lock_of(id);
    vault.lock_entry(env, &lock).unwrap();
    assert_eq!(info(&vault).as_ref(), Some(&expected));
    let hidden = vault.reveal(id, field).unwrap();
    assert!(hidden[0].locked && hidden[0].value.is_empty());
    assert_eq!(hidden[0].site_passkey, None);
    let shown = vault.reveal_locked(&lock, field).unwrap();
    assert!(shown[0].value.is_empty());
    assert_eq!(shown[0].site_passkey.as_ref(), Some(&expected));
}

// What a comparison says about the copy, which has its secrets open only to compare them.

#[test]
fn a_comparison_says_how_the_copy_is_and_not_how_it_was_opened() {
    let secret = |nonce| version(at(A, 5), sealed(7, nonce, &text("theirs")));
    let whole = entry_of(2, &[(7, secret(1)), (LOCKED, on(at(A, 6)))]);
    let mut unlocked = History::default();
    unlocked
        .write(at(A, 5), sealed(7, 1, &text("theirs")))
        .unwrap();
    unlocked.write(at(A, 7), text("theirs")).unwrap();
    let off = Field::Single(at(A, 8), Value::Uint(0));
    let unlocked = entry_of(2, &[(7, Field::History(unlocked)), (LOCKED, off)]);
    let vault = vault_with(entry_of(2, &[(7, history(&[(at(B, 9), "ours")]))]));
    for (entry, locked, sealed) in [
        (whole, true, vec![HistoryField::Password]),
        (unlocked, false, vec![]),
    ] {
        let copy = copy_with(entry);
        let found = compared(&vault, &copy);
        assert_eq!(found.len(), 1);
        assert!(found[0].can_take);
        assert_eq!(found[0].there, copy.list()[0]);
        let there = &found[0].there;
        assert_eq!((there.locked, there.partly_locked), (locked, false));
        assert_eq!(there.sealed, sealed);
    }
}

// Bringing back.

/// Two entries: each is plain here, and locked in the copy with another password.
fn two_locked_in_the_copy() -> (World, Vault, OtherCopy, [EntryId; 2]) {
    let (mut world, mut vault, first, _) = with_password();
    let env = &mut world.env;
    let edits = vec![password("start")];
    let second = vault
        .add_entry(env, crate::EntryType::Password, edits)
        .unwrap();
    let ids = [first, second];
    let saved = vault.save(env).unwrap();
    let mut other = Vault::unlock(
        env,
        &saved,
        (vault.id, vault.device),
        Credential::Key(&key()),
        Default::default(),
    )
    .unwrap();
    for id in ids {
        other.edit(env, id, vec![password("theirs")]).unwrap();
        other.lock_entry(env, &lock_of(id)).unwrap();
    }
    let copy = vault.open_copy(&other.save(env).unwrap().file).unwrap();
    (world, vault, copy, ids)
}

/// Each pick is done as a whole before the next one.
#[test]
fn bringing_back_locks_each_entry_before_the_next_one() {
    let (mut world, mut vault, copy, ids) = two_locked_in_the_copy();
    let env = &mut world.env;
    let picks = ids.map(|id| Pick { id, fields: None });
    let lock = lock();
    env.reads.set(0);
    vault.bring_back(env, &copy, &picks, both(&lock)).unwrap();
    assert_eq!(env.reads.get(), 1);
    let last = |id: EntryId, field: u64| {
        *vault.shared.entries[&id].fields[&field]
            .stamps()
            .last()
            .unwrap()
    };
    let order = ids.map(|id| [last(id, 7), last(id, LOCKED)]);
    assert!(order.as_flattened().is_sorted(), "{order:?}");
    assert_eq!(last(ids[1], LOCKED).tick, vault.notes.last_tick);
}

/// The key is asked for after check 6 and before the ticks.
#[test]
fn bringing_back_checks_in_the_order_of_the_spec() {
    let (mut world, vault, copy, ids) = two_locked_in_the_copy();
    let env = &mut world.env;
    let lock = lock();
    let there = Locks {
        here: None,
        there: Some(&lock),
    };
    let mut vault = vault;
    let pick = |id| Pick { id, fields: None };
    let missing = EntryId([7; 16]);
    let mut refused = |vault: &mut Vault, picks: &[Pick], locks| {
        let before = snapshot(vault);
        let error = vault.bring_back(env, &copy, picks, locks).unwrap_err();
        assert_eq!(snapshot(vault), before);
        error
    };
    let twice = [pick(ids[0]), pick(ids[0])];
    assert_eq!(refused(&mut vault, &twice, there), Error::InvalidValue);
    assert_eq!(
        refused(&mut vault, &[pick(missing)], there),
        Error::NotFound
    );
    assert_eq!(refused(&mut vault, &[pick(ids[0])], there), Error::Locked);
    vault.notes.last_tick = MAX_TICK;
    assert_eq!(refused(&mut vault, &[pick(ids[0])], there), Error::Locked);
    let last = refused(&mut vault, &[pick(ids[0])], both(&lock));
    assert_eq!(last, Error::ClockExhausted);
    // The last tick is not enough for the lock.
    vault.notes.last_tick = MAX_TICK - 1;
    let last = refused(&mut vault, &[pick(ids[0])], both(&lock));
    assert_eq!(last, Error::ClockExhausted);
}

/// The key is asked for before the size of the file is looked at.
#[test]
fn bringing_back_too_much_without_the_key_is_locked() {
    let (mut world, mut vault, copy, ids) = two_locked_in_the_copy();
    let lock = lock();
    let mut big = vault.shared.entries[&ids[0]].clone();
    big.fields.clear();
    let mut notes = History::default();
    for tick in 1..=278 {
        let version = Version {
            value: text(&"x".repeat(60_000)),
            seen: Seen::default(),
        };
        notes.versions.insert(at(B, tick), version);
        big.included.add(&at(B, tick));
    }
    big.fields.insert(5, Field::History(notes));
    vault.shared.entries.insert(EntryId([1; 16]), big);
    let mut copy = copy;
    let entry = copy.shared.entries.get_mut(&ids[0]).unwrap();
    let huge = Field::Single(at(C, 1), text(&"x".repeat(200_000)));
    entry.fields.insert(1, huge);
    entry.included.add(&at(C, 1));
    let picks = [Pick {
        id: ids[0],
        fields: None,
    }];
    let env = &mut world.env;
    for (here, error) in [(None, Error::Locked), (Some(&lock), Error::TooLarge)] {
        let locks = Locks {
            here,
            there: Some(&lock),
        };
        let before = snapshot(&vault);
        let refused = vault.bring_back(env, &copy, &picks, locks);
        assert_eq!(refused, Err(error));
        assert!(snapshot(&vault) == before);
    }
}

#[test]
fn bringing_back_an_erased_entry_that_was_unlocked_for_good_locks_it_once() {
    let mut unlocked = History::default();
    unlocked
        .write(at(A, 5), sealed(7, 1, &text("old")))
        .unwrap();
    unlocked.write(at(A, 7), text("new")).unwrap();
    let off = Field::Single(at(A, 8), Value::Uint(0));
    let copy = copy_with(entry_of(2, &[(7, Field::History(unlocked)), (LOCKED, off)]));
    let mut vault = example();
    let tick = vault.notes.last_tick;
    let env = &mut Machine::at(NOW);
    let picks = [Pick {
        id: E,
        fields: None,
    }];
    let lock = lock();
    vault.bring_back(env, &copy, &picks, both(&lock)).unwrap();
    assert_eq!(said(&vault), (true, false));
    // Two versions and field 16.
    assert_eq!(vault.notes.last_tick, tick + 3);
}
