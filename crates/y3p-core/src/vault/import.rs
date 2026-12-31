//! Adding the entries of another app, all of them in one change (section 6 of merging).

use std::collections::BTreeMap;

use unicode_normalization::UnicodeNormalization;

use super::Vault;
use crate::cbor::Value;
use crate::crypto::clear_stack_after;
use crate::edit::{ACCOUNT, NAME, OpenVersions, fits, new_entry};
use crate::limits::MAX_IMPORTED_BYTES;
use crate::site_passkey::credential_id;
use crate::{
    DeviceId, Edit, Entry, EntryId, EntryType, Env, Error, History, HistoryField, ItemKey, Stamp,
};

/// An entry that is not in the vault yet, with its values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewEntry {
    pub kind: EntryType,
    pub edits: Vec<Edit>,
}

/// What [`Vault::look_for`] says about one new entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Already {
    No,
    /// The vault has the same one-time code with the same settings, the same token, or the same
    /// password and passkey for the same account and websites. If there is no website, the name is the
    /// same too. If another value differs, such as the notes, name, account, websites or expiry
    /// date, the client shows it. It can be in the trash: then the client offers to restore it.
    Same(EntryId),
    /// Only type, name and account are the same. The client adds it, and says so.
    SameName(EntryId),
    /// The same as an earlier one in this list, at this index. Other values can differ, as for
    /// `Same`.
    Repeated(usize),
    /// It cannot be added. The client leaves it out and names it, with the reason.
    Invalid(Error),
}

impl Vault {
    /// Says for each of these entries whether the vault has it already, or whether it cannot be
    /// added. Changes nothing. An entry that is not in the trash comes before one that is.
    ///
    /// `ReadOnly` if this vault takes no edits.
    pub fn look_for(&self, entries: &[NewEntry]) -> Result<Vec<Already>, Error> {
        self.check_writable()?;
        // Comparing names leaves copies of them there.
        Ok(clear_stack_after(|| self.look(entries)))
    }

    fn look(&self, entries: &[NewEntry]) -> Vec<Already> {
        let new: Vec<_> = entries.iter().map(as_entry).collect();
        let held = self.shared.entries.iter();
        let (trash, live): (Vec<_>, Vec<_>) = held.partition(|(_, entry)| entry.in_trash());
        let (mut same, mut same_name) = (BTreeMap::new(), BTreeMap::new());
        for (id, entry) in live.into_iter().chain(trash) {
            let names = names(entry);
            if let Some(identity) = identity(entry, &names) {
                same.entry(identity).or_insert(*id);
            }
            same_name.entry(names).or_insert(*id);
        }

        let mut earlier = BTreeMap::new();
        let found = new.iter().enumerate().map(|(index, entry)| {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => return Already::Invalid(*error),
            };
            let names = names(entry);
            if let Some(identity) = identity(entry, &names) {
                if let Some(id) = same.get(&identity) {
                    return Already::Same(*id);
                }
                let first = *earlier.entry(identity).or_insert(index);
                if first != index {
                    return Already::Repeated(first);
                }
            }
            let id = same_name.get(&names);
            id.map_or(Already::No, |id| Already::SameName(*id))
        });
        found.collect()
    }

    /// Adds these entries, all of them or none, and gives their new ids in the same order. An
    /// entry that the vault has already is added again: see [`Vault::look_for`].
    ///
    /// The errors are those of [`Vault::add_entry`]. The client leaves out what cannot be added,
    /// so `TooLarge` means that the file of the vault would be over 3 MiB.
    ///
    /// Takes 16 random bytes for each entry.
    pub fn add_entries(
        &mut self,
        env: &mut dyn Env,
        entries: Vec<NewEntry>,
    ) -> Result<Vec<EntryId>, Error> {
        self.check_writable()?;
        let entries = entries.into_iter();
        let checked = entries.map(|new| new_entry(new.kind, new.edits));
        let checked: Vec<_> = checked.collect::<Result<_, _>>()?;
        let mut ticks = self.ticks(env.now_ms());
        let (mut added, mut ids) = (BTreeMap::new(), vec![]);
        for (mut entry, writes) in checked {
            let id = self.new_id(env, &added)?;
            entry.put_all(writes, &mut || ticks.next_stamp(), &OpenVersions::new())?;
            added.insert(id, entry);
            ids.push(id);
        }
        if !ids.is_empty() {
            self.replace_entries(added, MAX_IMPORTED_BYTES)?;
            self.changed(&ticks);
        }
        Ok(ids)
    }
}

/// The entry as it would be in a vault, only for comparing: its stamps mean nothing.
fn as_entry(new: &NewEntry) -> Result<Entry, Error> {
    let (mut entry, writes) = new_entry(new.kind, new.edits.clone())?;
    let mut ticks = 1..;
    entry.put_all(
        writes,
        &mut || {
            Ok(Stamp {
                tick: ticks.next().ok_or(Error::ClockExhausted)?,
                device: DeviceId([0; 8]),
            })
        },
        &OpenVersions::new(),
    )?;
    Ok(entry)
}

/// The type, the name and the account of an entry, for comparing.
type Names = (u64, ItemKey, ItemKey);

fn names(entry: &Entry) -> Names {
    let name = |field| comparable(entry.single(field));
    (entry.kind, name(NAME), name(ACCOUNT))
}

/// Without the spaces around it, in NFKC, and in lower case. Empty if there is none. An
/// `ItemKey`, because that has an order and clears itself.
fn comparable(text: Option<&Value>) -> ItemKey {
    let text = match text {
        Some(Value::Text(text)) => text.trim(),
        _ => "",
    };
    let chars = || text.nfkc().flat_map(char::to_lowercase);
    // The length first: a buffer that grows would leave copies behind.
    let mut comparable = String::with_capacity(chars().map(char::len_utf8).sum());
    chars().for_each(|char| comparable.push(char));
    ItemKey(Value::Text(comparable))
}

/// What tells an entry from all others. Two with the same identity are the same.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Identity<'a> {
    kind: u64,
    /// The one in use. Can be empty if there is a passkey.
    secret: &'a [u8],
    /// Of the passkey, so that one that the vault does not have is not left out.
    credential: Option<&'a [u8]>,
    /// Algorithm, digits and period of a one-time code.
    settings: (u64, u64, u64),
    /// Only of a password, because people use one more than once. The name only if there is no
    /// website: then nothing else says what it is for.
    place: Option<(ItemKey, Vec<&'a ItemKey>, Option<ItemKey>)>,
}

/// `None` without a secret: entries with only a name or notes are never the same.
fn identity<'a>(entry: &'a Entry, (kind, name, account): &Names) -> Option<Identity<'a>> {
    let mut fields = HistoryField::ALL.into_iter();
    let field = fields.find(|field| {
        // Every type has notes.
        *field != HistoryField::Notes && fits(*kind, field.number())
    })?;
    let current = |field| {
        let (_, version) = entry.history(field).and_then(History::current)?;
        Some(&version.value)
    };
    let (secret, settings) = match current(field) {
        Some(Value::Text(text)) => (text.as_bytes(), (0, 0, 0)),
        Some(Value::Array(parts)) => match &parts[..] {
            [
                Value::Bytes(secret),
                Value::Uint(algorithm),
                Value::Uint(digits),
                Value::Uint(period),
            ] => (&secret[..], (*algorithm, *digits, *period)),
            _ => return None,
        },
        // Missing or sealed.
        _ => (&[][..], (0, 0, 0)),
    };
    let is_password = field == HistoryField::Password;
    let passkey = current(HistoryField::SitePasskey).filter(|_| is_password);
    let credential = passkey.and_then(credential_id);
    let place = is_password.then(|| {
        let websites: Vec<_> = entry.websites().map(|(address, _)| address).collect();
        let name = websites.is_empty().then(|| name.clone());
        (account.clone(), websites, name)
    });
    (!secret.is_empty() || credential.is_some()).then_some(Identity {
        kind: *kind,
        secret,
        credential,
        settings,
        place,
    })
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]
mod tests {
    use zeroize::Zeroizing;

    use super::{Already, NewEntry};
    use crate::body::body_length;
    use crate::file::file_length;
    use crate::limits::{MAX_NAME_BYTES, MAX_NOTES_BYTES, MAX_TICK};
    use crate::testing::{A, B, at};
    use crate::vault::testing::{
        Machine, NOW, Other, T, World, conflict, entry, entry_of, example, history, key, name,
        open, password, place, saved, snapshot, text, trashed,
    };
    use crate::{
        Algorithm, Edit, Entry, EntryId, EntryType, Error, Field, HistoryField, Notes, OtpSettings,
        Seen, Vault,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const E: EntryId = EntryId([0xe1; 16]);
    const F: EntryId = EntryId([0xe2; 16]);
    const G: EntryId = EntryId([0xe3; 16]);

    // Helpers.

    fn string(text: &str) -> Zeroizing<String> {
        text.to_owned().into()
    }

    fn account(text: &str) -> Edit {
        Edit::Account(Some(string(text)))
    }

    fn site(address: &str) -> Edit {
        Edit::AddWebsite {
            address: string(address),
            subdomains: true,
        }
    }

    fn token(text: &str) -> Edit {
        Edit::Token(string(text))
    }

    /// The settings of the entry in the example.
    fn settings() -> OtpSettings {
        OtpSettings {
            secret: b"12345678901234567890".to_vec().into(),
            algorithm: Algorithm::Sha1,
            digits: 6,
            period: 30,
        }
    }

    fn code(title: &str, settings: OtpSettings) -> NewEntry {
        NewEntry {
            kind: EntryType::Code,
            edits: vec![name(title), Edit::Otp(settings)],
        }
    }

    fn login(edits: Vec<Edit>) -> NewEntry {
        NewEntry {
            kind: EntryType::Password,
            edits,
        }
    }

    /// The example with only these entries.
    fn with(entries: &[(EntryId, Entry)]) -> Vault {
        let mut vault = example();
        vault.shared.entries = entries.iter().cloned().collect();
        vault
    }

    /// The example with these entries added, and their ids.
    fn holding(entries: &[NewEntry]) -> (Vault, Vec<EntryId>) {
        let mut vault = with(&[]);
        let ids = add(&mut vault, entries);
        (vault, ids)
    }

    fn add(vault: &mut Vault, entries: &[NewEntry]) -> Vec<EntryId> {
        let env = &mut Machine::at(NOW);
        vault.add_entries(env, entries.to_vec()).unwrap()
    }

    /// What the vault says about one entry.
    fn look(vault: &Vault, entry: &NewEntry) -> Already {
        let found = vault.look_for(std::slice::from_ref(entry)).unwrap();
        assert_eq!(found.len(), 1);
        found[0]
    }

    fn refused(env: &mut Machine, vault: &mut Vault, entries: &[NewEntry]) -> Error {
        let before = snapshot(vault);
        let error = vault.add_entries(env, entries.to_vec());
        assert_eq!(snapshot(vault), before, "{error:?}");
        error.unwrap_err()
    }

    /// How long the contents of the next file are.
    fn length(vault: &Vault) -> usize {
        let uploaded = Some((u64::MAX, [0; 32]));
        let notes = vault.notes.clone();
        body_length(&vault.shared, &Notes { uploaded, ..notes }).unwrap()
    }

    // What is there already.

    #[test]
    fn code_is_the_same_by_its_secret_and_settings() {
        let vault = example();
        let same = Already::Same(entry());
        assert_eq!(look(&vault, &code("Example", settings())), same);
        // Under any name.
        assert_eq!(look(&vault, &code("Another", settings())), same);

        let mut other = settings();
        other.secret[0] = b'2';
        let others = [
            other,
            OtpSettings {
                algorithm: Algorithm::Sha256,
                ..settings()
            },
            OtpSettings {
                digits: 8,
                ..settings()
            },
            OtpSettings {
                period: 60,
                ..settings()
            },
        ];
        for other in others {
            let same_name = Already::SameName(entry());
            assert_eq!(look(&vault, &code("Example", other.clone())), same_name);
            assert_eq!(look(&vault, &code("Another", other)), Already::No);
        }
    }

    #[test]
    fn password_is_the_same_with_its_account_and_websites() {
        let edits = |title, who, value, sites: &[&str]| {
            let mut edits = vec![name(title), account(who), password(value)];
            edits.extend(sites.iter().map(|address| site(address)));
            login(edits)
        };
        let (a, b) = ("https://a.example", "https://b.example");
        let (mut vault, ids) = holding(&[edits("Mail", "me", "crimson", &[a, b])]);
        let same = Already::Same(ids[0]);
        assert_eq!(look(&vault, &edits("Mail", "me", "crimson", &[b, a])), same);
        assert_eq!(look(&vault, &edits("Post", "ME", "crimson", &[a, b])), same);
        for (who, value, sites) in [
            ("me", "Crimson", &[a, b][..]),
            ("me", "crimson ", &[a, b]),
            ("me", "", &[a, b]),
            ("me", "crimson", &[a]),
            ("me", "crimson", &[]),
            ("me", "crimson", &[a, b, "https://c.example"]),
        ] {
            let found = look(&vault, &edits("Mail", who, value, sites));
            assert_eq!(found, Already::SameName(ids[0]), "{value} {sites:?}");
            let found = look(&vault, &edits("Post", who, value, sites));
            assert_eq!(found, Already::No, "{value} {sites:?}");
        }
        let found = look(&vault, &edits("Mail", "you", "crimson", &[a, b]));
        assert_eq!(found, Already::No);

        // A website that was removed does not count.
        let env = &Machine::at(NOW);
        let remove = Edit::RemoveWebsite(string(b));
        vault.edit(env, ids[0], vec![remove]).unwrap();
        assert_eq!(look(&vault, &edits("Post", "me", "crimson", &[a])), same);
    }

    /// People use one password for many things, and nothing else says what it is for.
    #[test]
    fn password_without_a_website_also_needs_the_same_name() {
        let edits = |title| login(vec![name(title), account("admin"), password("crimson")]);
        let (vault, ids) = holding(&[edits("Router")]);
        assert_eq!(look(&vault, &edits(" router")), Already::Same(ids[0]));
        assert_eq!(look(&vault, &edits("Printer")), Already::No);
        let found = vault.look_for(&[edits("Printer"), edits("Camera"), edits("printer")]);
        let expected = [Already::No, Already::No, Already::Repeated(0)];
        assert_eq!(found.unwrap(), expected);
    }

    #[test]
    fn token_is_the_same_by_its_text() {
        let new = |title, value| NewEntry {
            kind: EntryType::Token,
            edits: vec![name(title), token(value)],
        };
        let (vault, ids) = holding(&[new("Build", "abc")]);
        assert_eq!(look(&vault, &new("Other", "abc")), Already::Same(ids[0]));
        let same_name = Already::SameName(ids[0]);
        assert_eq!(look(&vault, &new("Build", "ABC")), same_name);
        assert_eq!(look(&vault, &new("Other", "ABC")), Already::No);
    }

    /// Otherwise something that has only a name or notes would be taken for another one.
    #[test]
    fn nothing_is_the_same_without_a_secret() {
        let (vault, ids) = holding(&[
            login(vec![name("Mail"), password("")]),
            login(vec![name("Post"), site("https://a.example")]),
        ]);
        for (new, id) in [
            (login(vec![name("Mail"), password("")]), ids[0]),
            (login(vec![name("Mail")]), ids[0]),
            (login(vec![name("Post"), site("https://a.example")]), ids[1]),
        ] {
            let same_name = Already::SameName(id);
            assert_eq!(look(&vault, &new), same_name);
            let found = vault.look_for(&[new.clone(), new]).unwrap();
            assert_eq!(found, [same_name; 2]);
        }
    }

    #[test]
    fn names_are_compared_in_any_form_and_case() {
        let new = |title, who| login(vec![name(title), account(who), password("new")]);
        let field = |tick, value: &str| Field::Single(at(A, tick), text(value));
        let held = |title, who| entry_of(2, &[(1, field(5, title)), (2, field(6, who))]);
        let vault = with(&[(E, held("Caf\u{e9} \u{fb01}", " Me@A.example "))]);
        let same_name = Already::SameName(E);
        for (title, who) in [
            ("Caf\u{e9} \u{fb01}", " Me@A.example "),
            ("\u{3000}CAFE\u{301} FI\n", "me@a.example"),
            ("caf\u{e9} \u{ff46}i", "ME@A.EXAMPLE"),
        ] {
            assert_eq!(look(&vault, &new(title, who)), same_name, "{title}");
        }
        for (title, who) in [
            ("Cafe fi", "me@a.example"),
            ("Caf\u{e9}fi", "me@a.example"),
            ("Caf\u{e9} fi", "me"),
            ("me@a.example", "Caf\u{e9} fi"),
        ] {
            assert_eq!(look(&vault, &new(title, who)), Already::No, "{title}");
        }
        // No account and an empty one are the same.
        let vault = with(&[(E, held("Mail", " "))]);
        assert_eq!(look(&vault, &login(vec![name("mail")])), same_name);
    }

    #[test]
    fn another_type_is_never_the_same() {
        let secret = |field| (field, history(&[(at(A, 6), "crimson")]));
        let title = (1, Field::Single(at(A, 5), text("Mail")));
        // Only merging gives an entry the secrets of two types. Those of others do not count.
        let both = entry_of(3, &[title.clone(), secret(7)]);
        let unknown = entry_of(9, &[title, secret(7)]);
        let vault = with(&[(E, both), (F, unknown)]);
        let new = login(vec![name("Mail"), password("crimson")]);
        assert_eq!(look(&vault, &new), Already::No);
        let new = NewEntry {
            kind: EntryType::Token,
            edits: vec![name("Mail"), token("crimson")],
        };
        assert_eq!(look(&vault, &new), Already::SameName(E));
    }

    /// Otherwise the user would keep an entry that does not work any more.
    #[test]
    fn only_the_secret_in_use_counts() {
        let title = (1, Field::Single(at(A, 4), text("Mail")));
        let changed = history(&[(at(A, 5), "old"), (at(A, 6), "new")]);
        let open = conflict(&[(at(A, 5), "loses"), (at(B, 6), "wins")]);
        let new = |value| login(vec![name("Mail"), password(value)]);
        let vault = with(&[(E, entry_of(2, &[title.clone(), (7, changed)]))]);
        assert_eq!(look(&vault, &new("old")), Already::SameName(E));
        assert_eq!(look(&vault, &new("new")), Already::Same(E));
        let vault = with(&[(E, entry_of(2, &[title, (7, open)]))]);
        assert_eq!(look(&vault, &new("loses")), Already::SameName(E));
        assert_eq!(look(&vault, &new("wins")), Already::Same(E));
    }

    #[test]
    fn entries_in_the_trash_come_last() {
        let held = |value| {
            let title = (1, Field::Single(at(A, 4), text("Mail")));
            entry_of(2, &[title, (7, history(&[(at(A, 5), value)]))])
        };
        let new = login(vec![name("Mail"), password("one")]);
        let one = held("one");
        let vault = with(&[(E, trashed(one.clone())), (F, trashed(one.clone()))]);
        assert_eq!(look(&vault, &new), Already::Same(E));
        let vault = with(&[
            (E, trashed(one.clone())),
            (F, one.clone()),
            (G, one.clone()),
        ]);
        assert_eq!(look(&vault, &new), Already::Same(F));
        // The same secret says more than being live.
        let vault = with(&[(E, held("two")), (F, trashed(one))]);
        assert_eq!(look(&vault, &new), Already::Same(F));
        let vault = with(&[(E, trashed(held("two"))), (F, held("three"))]);
        assert_eq!(look(&vault, &new), Already::SameName(F));
        let vault = with(&[(E, trashed(held("two")))]);
        assert_eq!(look(&vault, &new), Already::SameName(E));
    }

    #[test]
    fn repeated_entries_name_the_first_one_that_can_be_added() {
        let mut other = settings();
        other.secret[0] = b'x';
        let long = "x".repeat(MAX_NAME_BYTES + 1);
        let list = [
            // The client leaves this one out, so the next one is not a repeated one.
            code(&long, other.clone()),
            code("One", other.clone()),
            code("Example", settings()),
            code("Two", other.clone()),
            code("Example", settings()),
            // In the vault, it has the same name as another one.
            code("Example", other),
        ];
        let same = Already::Same(entry());
        let expected = [
            Already::Invalid(Error::TooLarge),
            Already::No,
            same,
            Already::Repeated(1),
            same,
            Already::Repeated(1),
        ];
        assert_eq!(example().look_for(&list).unwrap(), expected);
    }

    #[test]
    fn what_cannot_be_added_has_its_reason() {
        let vault = example();
        let digits = OtpSettings {
            digits: 5,
            ..settings()
        };
        let secret = OtpSettings {
            secret: vec![].into(),
            ..settings()
        };
        let long = "x".repeat(MAX_NOTES_BYTES + 1);
        for (new, error) in [
            (code("Example", digits), Error::InvalidValue),
            (code("Example", secret), Error::InvalidValue),
            (login(vec![name("a"), name("b")]), Error::InvalidValue),
            (login(vec![Edit::Notes(string(&long))]), Error::TooLarge),
            (login(vec![token("a")]), Error::NotAllowedForType),
            (
                login(vec![Edit::RemoveWebsite(string("a"))]),
                Error::NotFound,
            ),
        ] {
            assert_eq!(look(&vault, &new), Already::Invalid(error), "{new:?}");
            // The same reason as when it is added, and nothing of the others is.
            let list = [login(vec![name("Good")]), new, login(vec![name("Good")])];
            let refusal = refused(&mut Machine::at(NOW), &mut example(), &list);
            assert_eq!(refusal, error);
        }
    }

    #[test]
    fn looking_changes_nothing_and_takes_no_ticks() {
        let mut vault = example();
        vault.notes.last_tick = MAX_TICK;
        let before = snapshot(&vault);
        assert_eq!(vault.look_for(&[]), Ok(vec![]));
        assert_eq!(look(&vault, &login(vec![name("Mail")])), Already::No);
        assert_eq!(snapshot(&vault), before);
    }

    // Adding.

    #[test]
    fn a_thousand_entries_are_one_change() {
        let new = |number: u32| {
            let mut settings = settings();
            settings.secret = number.to_be_bytes().to_vec().into();
            let mut new = code(&format!("Code {number}"), settings);
            // Not in the order in which they are written.
            new.edits.insert(0, Edit::Notes(string("a note")));
            new.edits.push(account("me"));
            new
        };
        let list: Vec<_> = (0..1000).map(new).collect();
        let mut vault = example();
        assert_eq!(vault.look_for(&list).unwrap(), [Already::No; 1000]);
        let held = vault.shared.clone();
        let (last_tick, changes) = (vault.notes.last_tick, vault.changes);
        let env = &mut Machine::at(NOW + 1000);
        let ids = vault.add_entries(env, list.clone()).unwrap();
        assert_eq!(env.reads.get(), 1);
        assert_eq!(vault.changes, changes + 1);
        assert_eq!(ids.len(), 1000);

        // Ticks in the order of the list, and in an entry by field.
        let mut tick = T + 1000 * 65_536;
        assert!(tick > last_tick);
        for (id, number) in ids.iter().zip(0..) {
            let entry = &vault.shared.entries[id];
            let fields: Vec<_> = entry.fields.keys().copied().collect();
            assert_eq!(fields, [1, 2, 5, 6]);
            for field in entry.fields.values() {
                let stamps: Vec<_> = field.stamps().copied().collect();
                assert_eq!(stamps, [at(vault.device, tick)]);
                tick += 1;
            }
            assert_eq!(entry.trash, None);
            let name = &vault.shared.entries[id].summary(*id).name;
            assert_eq!(**name, format!("Code {number}"));
        }
        assert_eq!(vault.notes.last_tick, tick - 1);

        // Nothing else changed, and it opens again.
        let mut rest = vault.shared.clone();
        rest.entries.retain(|id, _| !ids.contains(id));
        assert_eq!(rest, held);
        let sealed = vault.save(env).unwrap();
        assert_eq!(open(env, &sealed).unwrap().shared, vault.shared);
        let expected: Vec<_> = ids.into_iter().map(Already::Same).collect();
        assert_eq!(vault.look_for(&list).unwrap(), expected);
    }

    /// The user decides what is added, also twice.
    #[test]
    fn entries_that_are_there_are_added_again() {
        let mut vault = example();
        let new = code("Example", settings());
        let ids = add(&mut vault, &[new.clone(), new]);
        assert_eq!(vault.shared.entries.len(), 3);
        assert!(ids[0] != ids[1] && !ids.contains(&entry()));
    }

    #[test]
    fn no_entries_change_nothing() {
        let mut vault = example();
        let before = snapshot(&vault);
        assert_eq!(add(&mut vault, &[]), []);
        assert_eq!(snapshot(&vault), before);
    }

    #[test]
    fn nothing_is_added_without_ticks_or_random_bytes() {
        let list = [login(vec![name("One")]), login(vec![name("Two")])];
        let mut vault = example();
        vault.notes.last_tick = MAX_TICK - 1;
        let env = &mut Machine::at(NOW);
        assert_eq!(refused(env, &mut vault, &list), Error::ClockExhausted);
        // The values are checked before that.
        let wrong = [&list[..], &[login(vec![token("a")])]].concat();
        assert_eq!(refused(env, &mut vault, &wrong), Error::NotAllowedForType);
        vault.notes.last_tick = MAX_TICK - 2;
        add(&mut vault, &list);
        assert_eq!(vault.notes.last_tick, MAX_TICK);

        env.fills = 1;
        assert_eq!(refused(env, &mut example(), &list), Error::RandomFailed);
    }

    /// Only a broken random generator gives an id twice.
    #[test]
    fn id_that_is_known_is_refused() {
        let list = [login(vec![name("One")]), login(vec![name("Two")])];
        let mut vault = example();
        vault.shared.erased = [(G, Seen::default())].into();
        for given in [[F, entry()], [F, G], [F, F]] {
            let env = &mut Machine::at(NOW);
            env.given = given.map(|id| id.0).concat();
            assert_eq!(refused(env, &mut vault, &list), Error::InvalidValue);
        }
    }

    #[test]
    fn vault_stays_within_3_mib() {
        let note = |bytes| login(vec![Edit::Notes(string(&"x".repeat(bytes)))]);
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let notes = vec![note(MAX_NOTES_BYTES); 47];
        vault.add_entries(env, notes).unwrap();
        // Files are padded, so many lengths of the contents give the same file.
        let is_allowed = |body: &usize| {
            let file = file_length(&vault.slots, *body).unwrap();
            file <= 3 * 1024 * 1024
        };
        let before = length(&vault);
        let most = (before..).take_while(is_allowed).last().unwrap();
        let mut other = example();
        let empty = length(&other);
        add(&mut other, &[note(1000)]);
        let around = length(&other) - empty - 1000;

        let room = most - before - around;
        assert!((1000..MAX_NOTES_BYTES).contains(&room));
        assert_eq!(refused(env, &mut vault, &[note(room + 1)]), Error::TooLarge);
        vault.add_entries(env, vec![note(room)]).unwrap();
        assert_eq!(length(&vault), most);
        let one = [login(vec![name("One")])];
        assert_eq!(refused(env, &mut vault, &one), Error::TooLarge);
        // Looking does not say that, and adding by hand is still possible.
        assert_eq!(vault.look_for(&one).unwrap(), [Already::No]);
        let edits = one[0].edits.clone();
        vault.add_entry(env, EntryType::Password, edits).unwrap();
    }

    #[test]
    fn vault_that_takes_no_edits_gives_read_only() {
        let (mut world, mut laptop) = World::new();
        let mut phone = world.join();
        world.sync(&mut laptop);
        world.remove(&mut laptop, phone.device);
        world.upload(&mut laptop);
        let kept = phone.save(&mut world.env).unwrap();
        world.learn_removal(&mut phone, &kept);

        let newer = Other::new(place().1, 1).file_for(2, place().0, &key());
        let newer = open(&Machine::at(NOW), &saved(newer)).unwrap();
        for mut vault in [phone, newer] {
            // Before every other check.
            let wrong = [login(vec![token("a")])];
            let env = &mut Machine::at(NOW);
            assert_eq!(vault.look_for(&wrong), Err(Error::ReadOnly));
            assert_eq!(refused(env, &mut vault, &wrong), Error::ReadOnly);
        }
    }

    #[test]
    fn debug_shows_no_values() {
        let new = login(vec![name("Mail"), password("crimson")]);
        let shown = format!("{new:?}");
        assert!(
            !shown.contains("Mail") && !shown.contains("crimson"),
            "{shown}"
        );
    }

    /// The story of the page: look, choose, add, and import the same file again.
    #[test]
    fn importing_a_file_again_finds_everything() {
        let list = [
            login(vec![
                name("Mail"),
                password("one"),
                site("https://a.example"),
            ]),
            code("Mail", settings()),
            NewEntry {
                kind: EntryType::Token,
                edits: vec![name("Mail"), token("abc")],
            },
        ];
        let mut vault = with(&[]);
        let ids = add(&mut vault, &list);
        let env = &mut Machine::at(NOW);
        vault.trash(env, ids[1]).unwrap();
        let expected: Vec<_> = ids.iter().copied().map(Already::Same).collect();
        assert_eq!(vault.look_for(&list).unwrap(), expected);
        vault.erase(env, ids[1]).unwrap();
        assert_eq!(look(&vault, &list[1]), Already::No);
        let shown = vault.reveal(ids[0], HistoryField::Password).unwrap();
        assert_eq!(*shown[0].value, "one");
    }
}
