//! Earlier copies that stay on this device after a new password or kit (section 5 of the
//! format), and what a backup lacks (section 12 of merging).

use std::collections::BTreeSet;
use std::mem::take;

use super::Vault;
#[cfg(doc)]
use crate::ToSave;
use crate::cbor::{Value, bytes, decode, encode, items};
use crate::{
    Entry, EntryId, Env, Error, HistoryField, NewHeader, Seen, Shared, Slot, open_file,
    read_header, seal_file,
};

/// The format of a mark.
const MARK_FORMAT: u64 = 1;

/// What the vault has and a backup lacks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangedSince {
    /// Live entries that the backup did not have, or not live, those with a new one-time code,
    /// password, passkey, token or note, and changed ones that this version does not fully understand.
    /// By ascending id.
    pub important: Vec<EntryId>,
    /// How many other live entries were changed.
    pub others: usize,
}

/// What a file contains, for [`Vault::changed_since`].
struct Mark {
    /// Covers every edit of every entry in the file, also of erased ones.
    included: Seen,
    /// The entries that were not in the trash.
    live: BTreeSet<EntryId>,
}

impl Mark {
    fn of(shared: &Shared) -> Self {
        let Shared {
            entries, erased, ..
        } = shared;
        let mut included = Seen::default();
        let lists = entries.values().map(|entry| &entry.included);
        lists
            .chain(erased.values())
            .for_each(|list| included.add_all(list));
        let live = entries.iter().filter(|(_, entry)| !entry.in_trash());
        Self {
            included,
            live: live.map(|(id, _)| *id).collect(),
        }
    }

    fn to_value(&self) -> Value {
        let ids = self.live.iter().map(|id| Value::Bytes(id.0.to_vec()));
        Value::Array(vec![
            Value::Uint(MARK_FORMAT),
            self.included.to_value(),
            Value::Array(ids.collect()),
        ])
    }

    /// Any failure means that no client of this version made it.
    fn from_value(value: Value) -> Result<Self, Error> {
        if let Value::Array(parts) = &value
            && let Some(Value::Uint(format)) = parts.first()
            && *format != MARK_FORMAT
        {
            return Err(Error::NeedsNewerVersion);
        }
        let [format, included, ids] = items(value)?;
        if !matches!(format, Value::Uint(_)) {
            return Err(Error::InvalidValue);
        }
        let mut live = BTreeSet::new();
        for id in ids.into_array().ok_or(Error::InvalidValue)? {
            let id = EntryId(bytes(id)?);
            if live.last() >= Some(&id) {
                return Err(Error::InvalidValue);
            }
            live.insert(id);
        }
        Ok(Self {
            included: Seen::from_value(included)?,
            live,
        })
    }

    fn covers(&self, entry: &Entry) -> bool {
        self.included.includes(&entry.included)
    }

    /// Whether the file did not have this live entry, or not all of its secrets. What only a
    /// later version understands can be one.
    fn lacks(&self, id: EntryId, entry: &Entry) -> bool {
        let histories = HistoryField::ALL.map(|field| entry.history(field));
        let mut stamps = histories
            .iter()
            .flatten()
            .flat_map(|history| history.versions.keys());
        !self.live.contains(&id)
            || stamps.any(|stamp| !self.included.covers(stamp))
            || !entry.is_understood() && !self.covers(entry)
    }
}

/// Whether a file opens with a master password, or with a normal kit, that was replaced since. See
/// [`Vault::old_slots`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OldSlots {
    pub password: bool,
    pub kit: bool,
}

impl Vault {
    /// Writes an earlier copy of this vault again, with the password and the kit that the vault
    /// has now. The ones that it opened with before do not open the result. Its contents are the
    /// same bytes, also what this version cannot read.
    ///
    /// The client does this for every copy that it keeps, in the transaction that saves a new
    /// password or kit. A copy for which it fails is deleted: it still opens with the old one.
    /// After a round that brought a new one, it does this as soon as that one has worked here, or
    /// another was set (section 7 of merging).
    ///
    /// **The result is only for [`Vault::open_copy`].** It has the sequence of another genuine
    /// file, so it is never exported, uploaded, merged, or used as the saved vault.
    ///
    /// The errors are those of opening one file (section 6 of the format), with `WrongPlace` for
    /// another vault. `TooLarge` if no file could hold it with these slots.
    ///
    /// Takes random bytes in this order: file salt (32), nonce (24).
    pub fn rewrite_copy(&self, env: &mut dyn Env, file: &[u8]) -> Result<Vec<u8>, Error> {
        // Every device can have made it.
        let place = Some((self.id, read_header(file)?.device));
        let (header, body) = open_file(file, &self.key, place)?;
        let header = NewHeader {
            min_reader: header.min_reader,
            vault: header.vault,
            device: header.device,
            sequence: header.sequence,
            slots: self.slots.clone(),
        };
        let copy = seal_file(env, &header, &self.key, &body)?;
        // One that does not open must not replace the other.
        open_file(&copy, &self.key, place)?;
        Ok(copy)
    }

    /// Whether a file of this vault still opens with a master password or a kit that was replaced
    /// here. The client asks this of every file that it reads from storage, and names the devices.
    ///
    /// Looks only at the slots, so the answer is right only for a file that a round has merged.
    /// `WrongPlace` for another vault, and otherwise the errors of reading a header.
    pub fn old_slots(&self, file: &[u8]) -> Result<OldSlots, Error> {
        let header = read_header(file)?;
        if header.vault != self.id {
            return Err(Error::WrongPlace);
        }
        // An empty one opens with nothing. There was no kit, for example, or a strict one, which
        // needs the master password.
        let is_old = |slot: Option<&Slot>, now: Option<&Slot>| {
            slot != now && slot.is_some_and(|slot| !slot.contents.is_empty())
        };
        Ok(OldSlots {
            password: is_old(header.slots.password(), self.slots.password()),
            kit: is_old(header.slots.recovery(), self.slots.recovery()),
        })
    }

    /// What a file of this vault contains, for [`Vault::changed_since`]. The client keeps it when
    /// the user has a new backup. It has the ids of the entries and devices, and ticks, but no
    /// names and no secrets.
    ///
    /// The errors are those of [`Vault::open_copy`].
    pub fn mark_of(&self, file: &[u8]) -> Result<Vec<u8>, Error> {
        let mark = Mark::of(&self.open_copy(file)?.shared);
        Ok(take(&mut *encode(&mark.to_value())?))
    }

    /// What this vault has now that a file did not have, by its mark. Only entries count that are
    /// not in the trash.
    ///
    /// **Not for a mark from before this device took a new id** ([`ToSave::AsNewDevice`]): it can
    /// cover a new secret of the other copy that the backup does not have. The client deletes the mark
    /// when it saves the new id.
    ///
    /// `NeedsNewerVersion` for a mark of another format, and `InvalidValue` for anything else
    /// that [`Vault::mark_of`] does not give.
    pub fn changed_since(&self, mark: &[u8]) -> Result<ChangedSince, Error> {
        let mark = decode(mark).and_then(Mark::from_value);
        let mark = mark.map_err(|error| match error {
            Error::NeedsNewerVersion | Error::OutOfMemory => error,
            _ => Error::InvalidValue,
        })?;
        let mut changed = ChangedSince::default();
        for (id, entry) in &self.shared.entries {
            if entry.in_trash() {
                continue;
            }
            if mark.lacks(*id, entry) {
                changed.important.push(*id);
            } else if !mark.covers(entry) {
                changed.others = changed.others.saturating_add(1);
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::{ChangedSince, OldSlots};
    use crate::Locks;
    use crate::cbor::Value;
    use crate::crypto::{HashSetting, VaultKey};
    use crate::testing::{A, B, BODY, C, at, example_slots, hex, seen, up};
    use crate::totp::{Algorithm, OtpSettings};
    use crate::vault::testing::{
        Machine, NOW, Other, T, World, code, entry, entry_of, example, example_saved, file,
        history, key, name, open, password, place, replaced, saved, secret, slots, text, versions,
        with_password,
    };
    use crate::{
        Approval, ClockReport, Credential, Edit, EntryId, EntryType, Error, Field, HistoryField,
        Kit, KitKind, NewHeader, Pick, Report, Shared, Vault, VaultId, fingerprint, open_file,
        read_header, seal_file,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const OLD: &str = crate::vault::testing::PASSWORD;
    const NEW: &str = "brisk-magpie";

    fn rewritten(vault: &Vault, file: &[u8]) -> Vec<u8> {
        vault.rewrite_copy(&mut Machine::at(NOW), file).unwrap()
    }

    /// Opens a file as somebody does who has the device.
    fn try_with(file: &[u8], credential: Credential<'_>) -> Option<Error> {
        let header = read_header(file).unwrap();
        let place = (header.vault, header.device);
        let saved = saved(file.to_vec());
        let clock = ClockReport::default();
        Vault::unlock(&Machine::at(NOW), &saved, place, credential, clock).err()
    }

    fn try_password(file: &[u8], password: &str) -> Option<Error> {
        let secret = secret();
        let secret = &secret;
        try_with(file, Credential::Password { password, secret })
    }

    // Earlier copies.

    #[test]
    fn rewritten_copy_opens_only_with_the_new_password_and_kit() {
        let env = &mut Machine::at(NOW);
        let old = example_saved().file;
        assert_eq!(try_password(&old, OLD), None);
        assert_eq!(try_with(&old, Credential::Recovery(&code())), None);

        let mut vault = example();
        vault
            .change_password(
                env,
                Approval::for_tests(&vault),
                NEW,
                HashSetting::LowMemory,
            )
            .unwrap();
        let Kit::Normal(new_code) = vault
            .new_kit(env, Approval::for_tests(&vault), KitKind::Normal)
            .unwrap()
            .kit
        else {
            panic!("another kind of kit");
        };
        let copy = rewritten(&vault, &old);
        let wrong = Some(Error::WrongCredential);
        assert_eq!(try_password(&copy, OLD), wrong);
        assert_eq!(try_with(&copy, Credential::Recovery(&code())), wrong);
        assert_eq!(try_password(&copy, NEW), None);
        assert_eq!(try_with(&copy, Credential::Recovery(&new_code)), None);

        // A strict kit: no code opens it alone.
        vault
            .new_kit(env, Approval::for_tests(&vault), KitKind::Strict)
            .unwrap();
        for file in [&old, &copy] {
            let copy = rewritten(&vault, file);
            for code in [&code(), &new_code] {
                assert_eq!(try_with(&copy, Credential::Recovery(code)), wrong);
            }
            assert_eq!(try_password(&copy, NEW), None);
        }
    }

    /// The password was changed on another device, and only a round brought it here.
    #[test]
    fn files_with_a_replaced_password_or_kit_are_found() {
        let (mut world, mut laptop) = World::new();
        let phone = world.join();
        world.sync(&mut laptop);
        let old = world.stored[&phone.device].clone();
        let of = |vault: &Vault| vault.old_slots(&old).unwrap();
        assert_eq!(of(&laptop), OldSlots::default());
        laptop
            .change_password(
                &mut world.env,
                Approval::for_tests(&laptop),
                NEW,
                HashSetting::LowMemory,
            )
            .unwrap();
        let only = |password, kit| OldSlots { password, kit };
        assert_eq!(of(&laptop), only(true, false));
        laptop
            .new_kit(
                &mut world.env,
                Approval::for_tests(&laptop),
                KitKind::Normal,
            )
            .unwrap();
        assert_eq!(of(&laptop), only(true, true));

        // A file from before there was a kit opens with none.
        laptop
            .new_kit(
                &mut world.env,
                Approval::for_tests(&laptop),
                KitKind::Strict,
            )
            .unwrap();
        let before = world.upload(&mut laptop).file;
        laptop
            .new_kit(
                &mut world.env,
                Approval::for_tests(&laptop),
                KitKind::Strict,
            )
            .unwrap();
        assert_eq!(laptop.old_slots(&before), Ok(only(false, false)));
        laptop
            .new_kit(
                &mut world.env,
                Approval::for_tests(&laptop),
                KitKind::Normal,
            )
            .unwrap();
        assert_eq!(laptop.old_slots(&before), Ok(only(false, false)));
        let normal = world.upload(&mut laptop).file;
        laptop
            .new_kit(
                &mut world.env,
                Approval::for_tests(&laptop),
                KitKind::Strict,
            )
            .unwrap();
        assert_eq!(laptop.old_slots(&normal), Ok(only(false, true)));

        let other = Other::new(B, 1).file_for(1, VaultId([9; 16]), &key());
        assert_eq!(laptop.old_slots(&other), Err(Error::WrongPlace));
        assert_eq!(laptop.old_slots(b"Y3PV"), Err(Error::Damaged));
    }

    #[test]
    fn copy_is_rewritten_with_a_password_and_kit_from_a_round() {
        let (mut world, mut vault, _, saved) = with_password();
        let mut phone = world.join();
        let env = &mut world.env;
        phone
            .change_password(
                env,
                Approval::for_tests(&phone),
                NEW,
                HashSetting::LowMemory,
            )
            .unwrap();
        phone
            .new_kit(env, Approval::for_tests(&phone), KitKind::Normal)
            .unwrap();
        world.upload(&mut phone);
        let reports = world.sync(&mut vault);
        assert!(matches!(
            reports[..],
            [Report::PasswordChanged { .. }, Report::KitChanged { .. }]
        ));

        // Nothing but writing it again closes the earlier copy.
        assert_eq!(try_password(&saved.file, OLD), None);
        let copy = rewritten(&vault, &saved.file);
        let wrong = Some(Error::WrongCredential);
        assert_eq!(try_password(&copy, OLD), wrong);
        assert_eq!(try_with(&copy, Credential::Recovery(&code())), wrong);
        assert_eq!(try_password(&copy, NEW), None);
    }

    #[test]
    fn rewritten_copy_is_the_same_file_with_other_slots() {
        let mut vault = example();
        vault.slots = replaced(1, at(B, T + 9));
        let mut other = Other::new(C, 7);
        // A slot that this vault does not have goes too: it opens the file.
        other.slots = slots(9, 5, 40);
        let old = other.file();
        let env = &mut Machine::at(NOW);
        env.given = [up(1, 32), up(0x41, 24)].concat();
        env.fills = 2;
        let copy = vault.rewrite_copy(env, &old).unwrap();
        assert_eq!((env.given.len(), env.fills), (0, 0));

        let (_, body) = open_file(&old, &key(), None).unwrap();
        let header = NewHeader {
            min_reader: 1,
            vault: place().0,
            device: C,
            sequence: 7,
            slots: vault.slots.clone(),
        };
        env.given = [up(1, 32), up(0x41, 24)].concat();
        env.fills = 2;
        assert!(copy == seal_file(env, &header, &key(), &body).unwrap());
        assert_ne!(fingerprint(&copy), fingerprint(&old));

        // Compared with the vault, both say the same.
        vault.shared.entries.clear();
        let [old, copy] = [old, copy].map(|file| vault.open_copy(&file).unwrap());
        let found = vault.compare(&old, Locks::default()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(vault.compare(&copy, Locks::default()).unwrap(), found);
    }

    /// Also contents that this version refuses, because they are never looked at.
    #[test]
    fn rewritten_copy_keeps_what_this_version_does_not_understand() {
        let mut vault = example();
        let mut other = Other::new(B, 3);
        let record = [(70, Field::Single(at(B, 5), text("later")))].into();
        other.shared.unknown = [(16, [(vec![1, 2, 3], record)].into())].into();
        let with_collection = other.file();
        assert!(vault.open_copy(&with_collection).is_ok());

        let newer = file(2, 4, example_slots(), b"not CBOR");
        let empty = file(u16::MAX, 5, example_slots(), b"");
        for read_only in [false, true] {
            vault.read_only = read_only;
            for file in [&with_collection, &newer, &empty] {
                let copy = rewritten(&vault, file);
                let [(old, body), (new, same)] =
                    [file, &copy].map(|file| open_file(file, &key(), None).unwrap());
                assert!(body == same);
                assert_eq!(new.min_reader, old.min_reader);
                assert_eq!((new.device, new.sequence), (old.device, old.sequence));
            }
        }
    }

    #[test]
    fn only_a_whole_file_of_this_vault_is_rewritten() {
        let vault = example();
        let refused = |file: &[u8]| {
            let error = vault.rewrite_copy(&mut Machine::at(NOW), file);
            assert_eq!(vault.mark_of(file).err(), error.clone().err());
            error.unwrap_err()
        };
        let other = Other::new(C, 7);
        let another = VaultId([9; 16]);
        assert_eq!(
            refused(&other.file_for(1, another, &key())),
            Error::WrongPlace
        );
        let wrong = VaultKey::from_bytes(&[7; 32]).unwrap();
        assert_eq!(
            refused(&other.file_for(1, place().0, &wrong)),
            Error::Damaged
        );
        // Another device id in the header.
        let mut changed = other.file();
        changed[23] ^= 1;
        assert_eq!(refused(&changed), Error::Damaged);
        assert_eq!(refused(b"nothing"), Error::UnknownFormat);
        assert_eq!(refused(&[]), Error::Damaged);

        let env = &mut Machine::at(NOW);
        env.fills = 1;
        let failed = vault.rewrite_copy(env, &other.file());
        assert_eq!(failed, Err(Error::RandomFailed));
    }

    /// The slots of the vault can be longer than the ones in the file.
    #[test]
    fn rewritten_copy_must_fit_in_a_file() {
        let body = vec![7; 511 * 32 * 1024 - 4];
        let largest = file(1, 1, example_slots(), &body);
        let mut vault = example();
        assert_eq!(rewritten(&vault, &largest).len(), largest.len());
        vault.slots = slots(9, 5, 33_000);
        let result = vault.rewrite_copy(&mut Machine::at(NOW), &largest);
        assert_eq!(result.err(), Some(Error::TooLarge));
    }

    // What a backup lacks.

    /// What a backup lacks after this change. It gets the entry of [`with_password`]. The one of
    /// the example is there too.
    fn after(change: impl FnOnce(&mut World, &mut Vault, EntryId)) -> ChangedSince {
        let (mut world, mut vault, id, saved) = with_password();
        let mark = vault.mark_of(&saved.file).unwrap();
        assert_eq!(vault.changed_since(&mark), Ok(ChangedSince::default()));
        change(&mut world, &mut vault, id);
        let found = vault.changed_since(&mark).unwrap();
        let file = vault.save(&mut world.env).unwrap().file;
        let mark = vault.mark_of(&file).unwrap();
        assert_eq!(vault.changed_since(&mark), Ok(ChangedSince::default()));
        found
    }

    fn important(ids: &[EntryId]) -> ChangedSince {
        ChangedSince {
            important: ids.to_vec(),
            others: 0,
        }
    }

    fn others(others: usize) -> ChangedSince {
        ChangedSince {
            important: vec![],
            others,
        }
    }

    fn otp() -> Edit {
        Edit::Otp(OtpSettings {
            secret: b"another secret".to_vec().into(),
            algorithm: Algorithm::Sha1,
            digits: 6,
            period: 30,
        })
    }

    #[test]
    fn mark_has_the_joined_list_and_the_live_entries() {
        let vault = example();
        let mark = vault.mark_of(&example_saved().file).unwrap();
        let expected = "
            83 01
            81 82 48 a1a2a3a4a5a6a7a8 1b 01a2ce8bd4000008
            81 50 f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff";
        assert_eq!(mark, hex(expected));

        // Lists of live, trashed and erased entries.
        let mut other = Other::new(B, 1);
        let named = |stamp| entry_of(2, &[(1, Field::Single(stamp, text("a")))]);
        let [live, gone, erased] = [1, 2, 3].map(|id| EntryId([id; 16]));
        // Even if a file has a later tick in the trash list, only the included list counts.
        let mut in_trash = named(at(B, 6));
        in_trash.trash = Some((NOW, seen(&[at(B, 8)])));
        other.shared.entries = [(live, named(at(A, 5))), (gone, in_trash)].into();
        other.shared.erased = [(erased, seen(&[at(A, 7), at(C, 3)]))].into();
        let mark = vault.mark_of(&other.file()).unwrap();
        let expected = "
            83 01
            83 82 48 a1a1a1a1a1a1a1a1 07 82 48 b1b1b1b1b1b1b1b1 06 82 48 c1c1c1c1c1c1c1c1 03
            81 50 01010101010101010101010101010101";
        assert_eq!(mark, hex(expected));

        other.shared = Shared::default();
        let mark = vault.mark_of(&other.file()).unwrap();
        assert_eq!(mark, hex("83 01 80 80"));
        assert_eq!(vault.changed_since(&mark), Ok(important(&[entry()])));
    }

    #[test]
    fn new_secrets_are_important() {
        for edit in [
            password("new"),
            password("start"),
            Edit::Notes("n".to_owned().into()),
        ] {
            let mut id = None;
            let found = after(|world, vault, entry| {
                id = Some(entry);
                vault
                    .edit(&world.env, entry, vec![edit, name("Mail")])
                    .unwrap();
            });
            assert_eq!(found, important(&[id.unwrap()]));
        }
        let found = after(|world, vault, _| {
            vault.edit(&world.env, entry(), vec![otp()]).unwrap();
        });
        assert_eq!(found, important(&[entry()]));

        // An earlier value that was picked again.
        let mut id = None;
        let found = after(|world, vault, entry| {
            id = Some(entry);
            let start = vault.reveal(entry, HistoryField::Password).unwrap()[0].stamp;
            let field = HistoryField::Password;
            vault
                .choose_version(&world.env, entry, field, start)
                .unwrap();
        });
        assert_eq!(found, important(&[id.unwrap()]));
    }

    #[test]
    fn new_entries_are_important() {
        let mut ids = vec![];
        let found = after(|world, vault, _| {
            for kind in [EntryType::Token, EntryType::Code] {
                ids.push(vault.add_entry(&mut world.env, kind, vec![]).unwrap());
            }
        });
        ids.sort();
        assert_eq!(found, important(&ids));
    }

    #[test]
    fn other_edits_are_counted_by_entry() {
        let site = || "https://mail.example".to_owned().into();
        let edits: [fn() -> Edit; 4] = [
            || name("Mail"),
            || Edit::Account(Some("me".to_owned().into())),
            || Edit::Icon(None),
            || Edit::IconHue(Some(7)),
        ];
        for edit in edits {
            let found = after(|world, vault, id| {
                vault.edit(&world.env, id, vec![edit()]).unwrap();
                vault.edit(&world.env, id, vec![edit()]).unwrap();
            });
            assert_eq!(found, others(1));
        }
        let found = after(|world, vault, id| {
            let address = site();
            let subdomains = true;
            let add = Edit::AddWebsite {
                address,
                subdomains,
            };
            vault.edit(&world.env, id, vec![add]).unwrap();
            vault
                .edit(&world.env, id, vec![Edit::RemoveWebsite(site())])
                .unwrap();
            vault
                .edit(&world.env, entry(), vec![name("Other")])
                .unwrap();
        });
        assert_eq!(found, others(2));

        // A cleared history: nothing is lost, but the backup still has the old values.
        let (world, mut vault, id, _) = with_password();
        vault.edit(&world.env, id, vec![password("new")]).unwrap();
        let file = vault.save(&mut Machine::at(NOW)).unwrap().file;
        let mark = vault.mark_of(&file).unwrap();
        let field = HistoryField::Password;
        vault.clear_history(&world.env, id, field).unwrap();
        assert_eq!(vault.changed_since(&mark), Ok(others(1)));

        // The vault, its devices and its keys are not entries.
        let found = after(|world, vault, _| {
            let env = &mut world.env;
            vault.rename_vault(env, "Other").unwrap();
            vault.rename_device(env, "Other").unwrap();
            vault
                .new_kit(env, Approval::for_tests(vault), KitKind::Strict)
                .unwrap();
        });
        assert_eq!(found, others(0));
    }

    #[test]
    fn trash_and_erase_lose_nothing() {
        let found = after(|world, vault, id| vault.trash(&world.env, id).unwrap());
        assert_eq!(found, others(0));
        // Also what was changed before.
        let found = after(|world, vault, id| {
            vault.edit(&world.env, id, vec![password("new")]).unwrap();
            vault.trash(&world.env, id).unwrap();
            vault.trash(&world.env, entry()).unwrap();
            vault.erase(&world.env, entry()).unwrap();
        });
        assert_eq!(found, others(0));
        let found = after(|world, vault, id| {
            vault.trash(&world.env, id).unwrap();
            vault.restore(&world.env, id).unwrap();
        });
        assert_eq!(found, others(1));
    }

    #[test]
    fn entry_from_the_trash_of_the_backup_is_important() {
        let (mut world, mut vault, id, _) = with_password();
        vault.trash(&world.env, id).unwrap();
        let file = vault.save(&mut world.env).unwrap().file;
        let mark = vault.mark_of(&file).unwrap();
        assert_eq!(vault.changed_since(&mark), Ok(others(0)));
        vault.restore(&world.env, id).unwrap();
        assert_eq!(vault.changed_since(&mark), Ok(important(&[id])));
    }

    #[test]
    fn erased_entries_that_are_back_count_by_what_is_new() {
        // The phone renames an entry that the laptop erases.
        let (mut world, mut vault, id, _) = with_password();
        let mut phone = world.join();
        phone.edit(&world.env, id, vec![name("Mail")]).unwrap();
        world.upload(&mut phone);
        let backup = vault.save(&mut world.env).unwrap().file;
        let mark = vault.mark_of(&backup).unwrap();
        vault.trash(&world.env, id).unwrap();
        vault.erase(&world.env, id).unwrap();
        assert_eq!(vault.changed_since(&mark), Ok(others(0)));
        world.sync(&mut vault);
        // The backup has its password.
        assert_eq!(vault.changed_since(&mark), Ok(others(1)));

        let (mut world, mut vault, id, saved) = with_password();
        let mark = vault.mark_of(&saved.file).unwrap();
        vault.trash(&world.env, id).unwrap();
        vault.erase(&world.env, id).unwrap();
        let copy = vault.open_copy(&saved.file).unwrap();
        let pick = Pick { id, fields: None };
        vault
            .bring_back(&mut world.env, &copy, &[pick], Locks::default())
            .unwrap();
        assert_eq!(vault.changed_since(&mark), Ok(important(&[id])));
    }

    /// The backup has a later edit of this device, but not the one of the phone.
    #[test]
    fn late_password_of_a_slow_device_is_important() {
        let (mut world, mut vault, id, _) = with_password();
        let mut phone = world.join();
        phone.edit(&world.env, id, vec![password("phone")]).unwrap();
        world.env.now += 5000;
        vault
            .edit(&world.env, id, vec![password("laptop")])
            .unwrap();
        let backup = world.upload(&mut vault).file;
        let mark = vault.mark_of(&backup).unwrap();
        world.upload(&mut phone);
        world.sync(&mut vault);
        let found = versions(&vault, id, HistoryField::Password);
        let conflict = |value: &str| (value.to_owned(), true);
        assert_eq!(found[..2], [conflict("laptop"), conflict("phone")]);
        assert_eq!(vault.changed_since(&mark), Ok(important(&[id])));

        // The same for a version that is replaced already.
        vault.edit(&world.env, id, vec![password("last")]).unwrap();
        assert_eq!(vault.changed_since(&mark), Ok(important(&[id])));

        // Another edit of the phone is only counted.
        let backup = world.upload(&mut vault).file;
        let mark = vault.mark_of(&backup).unwrap();
        world.sync(&mut phone);
        phone.edit(&world.env, id, vec![name("Mail")]).unwrap();
        world.upload(&mut phone);
        world.sync(&mut vault);
        assert_eq!(vault.changed_since(&mark), Ok(others(1)));
    }

    /// Why the client deletes the mark when the device takes a new id.
    #[test]
    fn only_a_new_mark_is_right_after_a_new_device_id() {
        let (mut world, mut first, id, saved) = with_password();
        let mut second = open(&world.env, &saved).unwrap();
        first.edit(&world.env, entry(), vec![otp()]).unwrap();
        world.upload(&mut first);
        world.env.now += 5000;
        second.edit(&world.env, id, vec![name("Mail")]).unwrap();
        let backup = second.save(&mut world.env).unwrap().file;
        let mark = second.mark_of(&backup).unwrap();
        world.sync(&mut second);
        assert_ne!(second.device, first.device);
        // The backup lacks the one-time code of the first copy, and has the name.
        assert_eq!(second.changed_since(&mark), Ok(others(1)));

        let backup = second.save(&mut world.env).unwrap().file;
        let mark = second.mark_of(&backup).unwrap();
        assert_eq!(second.changed_since(&mark), Ok(others(0)));
        world.env.now += 5000;
        first.edit(&world.env, id, vec![password("new")]).unwrap();
        world.upload(&mut first);
        world.sync(&mut second);
        assert_eq!(second.changed_since(&mark), Ok(important(&[id])));
    }

    /// Nobody here can say whether what only a later version understands is a secret.
    #[test]
    fn unknown_types_and_fields_are_important() {
        let mut vault = example();
        let mark = vault.mark_of(&example_saved().file).unwrap();
        let unknown = EntryId([1; 16]);
        let later = Field::Single(at(B, T + 20), Value::Uint(7));
        let new = entry_of(77, &[(99, later.clone())]);
        vault.shared.entries.insert(unknown, new);
        assert_eq!(vault.changed_since(&mark), Ok(important(&[unknown])));
        vault.shared.entries.remove(&unknown);
        let held = vault.shared.entries.get_mut(&entry()).unwrap();
        held.fields.insert(99, later);
        held.included.add(&at(B, T + 20));
        assert_eq!(vault.changed_since(&mark), Ok(important(&[entry()])));
        // As any other edit of such an entry, but not if the backup has it.
        let backup = vault.save(&mut Machine::at(NOW)).unwrap().file;
        let mark = vault.mark_of(&backup).unwrap();
        assert_eq!(vault.changed_since(&mark), Ok(others(0)));
        // A secret in a field that the type does not have, as after a merge of two types.
        let held = vault.shared.entries.get_mut(&entry()).unwrap();
        held.fields.insert(8, history(&[(at(C, 5), "token")]));
        held.included.add(&at(C, 5));
        assert_eq!(vault.changed_since(&mark), Ok(important(&[entry()])));
    }

    #[test]
    fn marks_of_another_form_are_refused() {
        let vault = example();
        let list = "81 82 48 a1a1a1a1a1a1a1a1 05";
        let id = "50 01010101010101010101010101010101";
        let good = format!("83 01 {list} 81 {id}");
        assert!(vault.changed_since(&hex(&good)).is_ok());
        for newer in [
            "83 02 80 80".to_owned(),
            "83 00 80 80".to_owned(),
            "81 02".to_owned(),
            format!("84 1b ffffffffffffffff {list} 81 {id} a0"),
        ] {
            let result = vault.changed_since(&hex(&newer));
            assert_eq!(result, Err(Error::NeedsNewerVersion), "{newer}");
        }
        for wrong in [
            String::new(),
            "80".to_owned(),
            "01".to_owned(),
            "a1 01 80".to_owned(),
            "83 41 01 80 80".to_owned(),
            "81 01".to_owned(),
            "82 01 80".to_owned(),
            "84 01 80 80 80".to_owned(),
            "83 01 80 80 00".to_owned(),
            "83 02 80".to_owned(),
            format!("83 01 81 {id} 80"),
            "83 01 81 82 48 a1a1a1a1a1a1a1a1 00 80".to_owned(),
            "83 01 80 81 41 01".to_owned(),
            format!("83 01 80 82 {id} {id}"),
            format!("83 01 80 82 50 02020202020202020202020202020202 {id}"),
            BODY.to_owned(),
        ] {
            let result = vault.changed_since(&hex(&wrong));
            assert_eq!(result, Err(Error::InvalidValue), "{wrong}");
        }
    }
}
