//! What a round looks at in the files before it merges the first one: steps 2, 3,
//! 5 and 6 of "One round" (section 7 of merging).

use std::collections::{BTreeMap, BTreeSet};

use super::large::Answers;
use super::rounds::Report;
use super::uploads::SavedFile;
use super::{StoredFile, Vault};
use crate::body::READER_VERSION;
use crate::carry::KnownFile;
use crate::file::{has_magic, open_body, short};
use crate::limits::{MAX_OWN_UPLOADS, MAX_UPLOAD_BYTES};
use crate::shared::RemovalMark;
use crate::{
    DeviceId, Error, Header, Known, Notes, Pairing, Shared, Upload, content_digest, decode_body,
    fingerprint, read_header,
};

/// A genuine file, without its contents: they are read again for merging, so that
/// only those of one file are in memory at any time.
pub(super) struct Found<'a> {
    pub stored: StoredFile<'a>,
    pub sequence: u64,
    pub short_fingerprint: [u8; 8],
    /// The slots fingerprint.
    pub slots: [u8; 32],
    /// Only of this device's own file.
    pub content_digest: Option<[u8; 32]>,
    /// The devices that it says were removed, except its own.
    marks: Vec<(DeviceId, RemovalMark)>,
    /// Those of them that do not count. A file that has any is only merged if the user
    /// wants the files of its device, which was removed.
    pub skipped_marks: Vec<DeviceId>,
    /// What it says about this device.
    claims: Vec<Claim>,
    /// Whether it tells the others that this device left the storage.
    pub has_notice: bool,
    /// The files in its notes 2, without backups.
    known: Vec<KnownFile>,
}

/// What the removal marks of a round lead to.
pub(super) struct Removals {
    /// The marks that count.
    pub marks: Vec<(DeviceId, RemovalMark)>,
    /// The files that were left out, by device and short fingerprint.
    pub dropped: Vec<(DeviceId, [u8; 8])>,
}

/// The contents of a genuine file.
pub(super) struct Contents {
    pub header: Header,
    pub shared: Shared,
    pub notes: Notes,
}

/// What a file says about a file of this device ("Copied devices").
struct Claim {
    /// 0 for a backup.
    sequence: u64,
    short_fingerprint: [u8; 8],
    /// The short fingerprints of the uploads that are listed with it.
    uploads: BTreeSet<[u8; 8]>,
    /// The greatest sequence that is known of it: its own, or for a backup that of the
    /// last listed upload.
    age: u64,
}

impl Claim {
    fn new(sequence: u64, short_fingerprint: [u8; 8], uploads: &[Upload]) -> Self {
        let last = uploads.last().map_or(0, |upload| upload.sequence);
        let uploads = uploads.iter().map(|upload| upload.short_fingerprint);
        Self {
            sequence,
            short_fingerprint,
            uploads: uploads.collect(),
            age: if sequence == 0 { last } else { sequence },
        }
    }

    /// Whether it is about this file of this device.
    fn is_about(&self, file: &Upload) -> bool {
        self.short_fingerprint == file.short_fingerprint
            && [0, file.sequence].contains(&self.sequence)
    }
}

/// Claims about one file, joined.
struct File {
    sequence: u64,
    uploads: BTreeSet<[u8; 8]>,
}

/// Magic, format version and object type.
const START_BYTES: usize = 7;

impl Vault {
    /// Reads a file of this vault from storage, or says why it cannot be merged. The
    /// only error is `OutOfMemory`.
    pub(super) fn read_stored(
        &self,
        stored: &StoredFile<'_>,
    ) -> Result<Result<Contents, Report>, Error> {
        self.read_file(stored, false)
    }

    /// The same, also for a backup: only that can be over 4 MiB.
    pub(super) fn read_file(
        &self,
        stored: &StoredFile<'_>,
        is_backup: bool,
    ) -> Result<Result<Contents, Report>, Error> {
        let StoredFile { device, bytes } = *stored;
        let is_large = !is_backup && bytes.len() > MAX_UPLOAD_BYTES;
        let start = read_header(bytes.get(..START_BYTES).unwrap_or(bytes));
        let is_other = matches!(start, Err(Error::UnknownFormat | Error::NeedsNewerVersion));
        // A later version can have a higher limit, so a large one is not overwritten.
        if has_magic(bytes) && (is_large || is_other) {
            return Ok(Err(Report::NotRecognised(device)));
        }
        if is_large {
            return Ok(Err(Report::Unreadable(device)));
        }
        let contents = read_header(bytes).and_then(|header| {
            header.check_place(Some((self.id, device)))?;
            let body = open_body(bytes, &header, &self.key)?;
            if header.min_reader > READER_VERSION {
                return Err(Error::NeedsNewerVersion);
            }
            let (shared, notes) = decode_body(&body, header.min_reader, device)?;
            Ok(Contents {
                header,
                shared,
                notes,
            })
        });
        match contents {
            Ok(contents) => Ok(Ok(contents)),
            Err(Error::OutOfMemory) => Err(Error::OutOfMemory),
            Err(Error::NeedsNewerVersion) => Ok(Err(Report::NeedsNewerVersion(device))),
            Err(_) => Ok(Err(Report::Unreadable(device))),
        }
    }

    /// Step 2 of a round for one file.
    pub(super) fn look_at<'a>(
        &self,
        stored: StoredFile<'a>,
        is_backup: bool,
    ) -> Result<Result<Found<'a>, Report>, Error> {
        let Contents {
            header,
            shared,
            notes,
        } = match self.read_file(&stored, is_backup)? {
            Ok(contents) => contents,
            Err(report) => return Ok(Err(report)),
        };
        let is_own = stored.device == self.device;
        let short_fingerprint = short(&fingerprint(stored.bytes));
        let claims = if is_own {
            vec![Claim::new(
                header.sequence,
                short_fingerprint,
                &notes.uploads,
            )]
        } else {
            let records = notes.known.get(&self.device).into_iter().flatten();
            let claim =
                |file: &Known| Claim::new(file.sequence, file.short_fingerprint, &file.recent);
            records.map(claim).collect()
        };
        Ok(Ok(Found {
            stored,
            sequence: header.sequence,
            short_fingerprint,
            slots: header.slots.fingerprint(),
            content_digest: is_own
                .then(|| content_digest(&shared, &header.slots))
                .transpose()?,
            marks: shared
                .removals()
                .filter(|(device, _)| *device != stored.device)
                .collect(),
            skipped_marks: vec![],
            claims,
            has_notice: notes.moved.is_some(),
            known: known_files(&notes).collect(),
        }))
    }

    /// Step 3 of a round: gives the marks that count, and drops the files that they
    /// match, except those that the user wants all the same.
    pub(super) fn take_marks(&self, files: &mut Vec<Found<'_>>, answers: &Answers) -> Removals {
        // The marks of this vault come without a file, and are never skipped.
        let mut marks: Vec<_> = self.shared.removals().map(|mark| (mark, None)).collect();
        for file in files.iter() {
            let source = Some(file.stored.device);
            marks.extend(file.marks.iter().map(|mark| (*mark, source)));
        }
        // The earliest removal comes first.
        marks.sort_by_key(|((device, mark), _)| (mark.date_ms, *device, *mark));

        let mut matched = BTreeSet::new();
        let mut taken = vec![];
        for ((device, mark), source) in marks {
            if let Some(source) = source.filter(|source| matched.contains(source)) {
                let mut files = files.iter_mut();
                if let Some(file) = files.find(|file| file.stored.device == source) {
                    file.skipped_marks.push(device);
                }
                continue;
            }
            // This can match this device's own file too. That makes no difference: the
            // mark ends the round.
            let mut of_device = files.iter().filter(|file| file.stored.device == device);
            if of_device.any(|file| file.sequence > mark.sequence) {
                matched.insert(device);
            }
            taken.push((device, mark));
        }
        let mut dropped = vec![];
        files.retain(|file| {
            let device = file.stored.device;
            let stays = !matched.contains(&device) || answers.merges_removed(device);
            if !stays {
                dropped.push((device, file.short_fingerprint));
            }
            stays
        });
        Removals {
            marks: taken,
            dropped,
        }
    }

    /// Step 5 of a round: the saved file as an upload, if a file shows that it left this
    /// device, but notes 1 does not have it. A copy of this device did that.
    pub(super) fn saved_file_left(&self, files: &[Found<'_>]) -> Option<Upload> {
        let left = |saved: &SavedFile| {
            files.iter().any(|file| {
                if file.stored.device == self.device {
                    return fingerprint(file.stored.bytes) == saved.state.file;
                }
                let mut claims = file.claims.iter();
                claims.any(|claim| claim.is_about(&saved.upload))
            })
        };
        let mut uploads = self.possibly_saved().filter(left).map(|saved| saved.upload);
        uploads.find(|upload| !self.is_own_upload(upload.short_fingerprint))
    }

    /// Step 5 of a round, "Copied devices": if a file knows a file with this device's id
    /// that did not leave this device, the greatest tick that both copies have in common.
    /// `ours` is notes 1 in this round.
    pub(super) fn find_copy(
        &self,
        files: &[Found<'_>],
        ours: &[Upload],
    ) -> Result<Option<u64>, Error> {
        let mut unknown: BTreeMap<[u8; 8], File> = BTreeMap::new();
        for file in files {
            for claim in &file.claims {
                if self.is_harmless(file, claim, ours)? {
                    continue;
                }
                let same = unknown.entry(claim.short_fingerprint).or_insert(File {
                    sequence: 0,
                    uploads: BTreeSet::new(),
                });
                same.sequence = same.sequence.max(claim.sequence);
                same.uploads.extend(&claim.uploads);
            }
        }

        // A file follows only from files with lower sequences, so those come first. Each
        // passes on what it has in common with this device.
        let ticks: BTreeMap<_, _> = ours
            .iter()
            .map(|upload| (upload.short_fingerprint, upload.tick))
            .collect();
        let mut in_order: Vec<_> = unknown.iter().collect();
        in_order.sort_by_key(|(_, file)| file.sequence);
        let mut commons: BTreeMap<[u8; 8], u64> = BTreeMap::new();
        let mut followed = BTreeSet::new();
        for (short_fingerprint, file) in in_order {
            let mut common = 0;
            for listed in &file.uploads {
                common = ticks.get(listed).copied().unwrap_or(0).max(common);
                let is_lower = |other: &File| other.sequence < file.sequence;
                if unknown.get(listed).is_some_and(is_lower) {
                    common = commons.get(listed).copied().unwrap_or(0).max(common);
                    followed.insert(*listed);
                }
            }
            commons.insert(*short_fingerprint, common);
        }
        commons.retain(|short_fingerprint, _| !followed.contains(short_fingerprint));
        Ok(commons.into_values().min())
    }

    /// Whether a claim is no sign of a copy.
    fn is_harmless(&self, file: &Found<'_>, claim: &Claim, ours: &[Upload]) -> Result<bool, Error> {
        let mut uploads = ours.iter();
        if uploads.any(|upload| upload.short_fingerprint == claim.short_fingerprint) {
            return Ok(true);
        }
        let first = ours.first().filter(|_| ours.len() >= MAX_OWN_UPLOADS);
        if first.is_none_or(|first| claim.age >= first.sequence) {
            return Ok(false);
        }
        // Too old to know.
        if file.stored.device != self.device {
            return Ok(true);
        }
        let Ok(mut own) = self.read_stored(&file.stored)? else {
            return Ok(false);
        };
        own.shared.clear_removal(self.device);
        let shared = self.shared.merge(&own.shared);
        let slots = self.slots.merge(&own.header.slots);
        match content_digest(&shared, &slots) {
            // Then it is not what the vault has. Only step 9 refuses because of size.
            Err(Error::TooLarge) => Ok(false),
            merged => Ok(merged? == content_digest(&self.shared, &self.slots)?),
        }
    }

    /// The known files of all devices ("Older and missing files").
    pub(super) fn known_files(
        &self,
        files: &[Found<'_>],
        pairing: Option<&Pairing>,
    ) -> BTreeSet<KnownFile> {
        let theirs = files.iter().flat_map(|file| &file.known);
        let carried = pairing.into_iter().flat_map(|pairing| &pairing.devices);
        let known = theirs.chain(carried).copied();
        known.chain(known_files(&self.notes)).collect()
    }

    /// Step 6 of a round. `shared` has the removals of this round.
    pub(super) fn replays(
        &self,
        files: &[Found<'_>],
        known: &BTreeSet<KnownFile>,
        shared: &Shared,
    ) -> Vec<Report> {
        let replay = |file: &Found<'_>| {
            let device = file.stored.device;
            if device == self.device {
                return None;
            }
            let from =
                |sequence| known.range((device, sequence, [0; 8])..=(device, u64::MAX, [0xff; 8]));
            let (_, newest, _) = from(0).next_back()?;
            if *newest > file.sequence && !shared.is_removed(device) {
                return Some(Report::OlderThanKnown(device));
            }
            let is_other = from(file.sequence).any(|(_, sequence, short_fingerprint)| {
                *sequence == file.sequence && *short_fingerprint != file.short_fingerprint
            });
            is_other.then_some(Report::DifferentThanKnown(device))
        };
        files.iter().filter_map(replay).collect()
    }
}

/// A backup is none: nobody says that it was ever in storage.
fn known_files(notes: &Notes) -> impl Iterator<Item = KnownFile> {
    notes.known.iter().flat_map(|(device, files)| {
        let file = |file: &Known| (*device, file.sequence, file.short_fingerprint);
        files.iter().filter(|file| !file.is_backup()).map(file)
    })
}

/// Copied devices. The rest of what a round looks at is tested in `rounds`.
#[cfg(test)]
mod tests {
    use crate::cbor::Value;
    use crate::limits::{MAX_BODY_ITEMS, MAX_OWN_UPLOADS};
    use crate::testing::{A, B, C, at, with_lock};
    use crate::vault::testing::{
        Machine, NOW, Other, T, World, entry, example, key, name, open, password, passwords, place,
        short_of, single, snapshot, text, with_password,
    };
    use crate::{
        Answers, DeviceId, Edit, EntryType, Error, Field, HistoryField, Known, LocalPurpose,
        Report, RoundOutcome, StoredFile, ToSave, Upload, UploadNeed, Vault, open_local,
        seal_local,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn own() -> DeviceId {
        place().1
    }

    fn upload(sequence: u64, number: u8, tick: u64) -> Upload {
        Upload {
            sequence,
            short_fingerprint: [number; 8],
            tick,
        }
    }

    /// What notes say about a file of this device.
    fn claim(sequence: u64, number: u8, recent: &[Upload]) -> Known {
        Known {
            sequence,
            short_fingerprint: [number; 8],
            latest_date: 0,
            recent: recent.to_vec(),
        }
    }

    /// Another device's file with these claims about this one.
    fn claiming(device: DeviceId, mut claims: Vec<Known>) -> Other {
        claims.sort_by_key(|claim| claim.short_fingerprint);
        let mut other = Other::new(device, 1);
        other.notes.known = [(own(), claims)].into();
        other
    }

    /// Runs a round that must be complete, and gives the new id if there is one.
    fn merge(vault: &mut Vault, files: &[&Other]) -> Option<DeviceId> {
        let bytes: Vec<_> = files
            .iter()
            .map(|file| (file.device, file.file()))
            .collect();
        let files: Vec<_> = bytes
            .iter()
            .map(|(device, bytes)| StoredFile {
                device: *device,
                bytes,
            })
            .collect();
        let env = &mut Machine::at(NOW);
        // Another new id each time.
        env.fills = vault.notes.last_tick;
        let round = vault.prepare_round(env, &files, None, Answers::default());
        let round = round.unwrap();
        assert_eq!(*round.outcome(), RoundOutcome::Complete);
        let old = vault.device;
        let new = match vault.finish(round).unwrap() {
            ToSave::AsNewDevice { old: was, new } => {
                assert_eq!(was, old);
                Some(new)
            }
            _ => None,
        };
        assert_eq!(vault.device, new.unwrap_or(old));
        new
    }

    /// Two edits by this device at ticks 100 and 200, in a field that this version
    /// does not know: which of them moved to the new id tells what `common` was.
    fn with_edits(mut vault: Vault) -> Vault {
        for (field, tick) in [(50, 100), (51, 200)] {
            let field = (field, Field::Single(at(own(), tick), Value::Null));
            vault.shared.settings.extend([field]);
        }
        vault
    }

    fn author(vault: &Vault, field: u64) -> DeviceId {
        match &vault.shared.settings[&field] {
            Field::Single(stamp, _) => stamp.device,
            other => panic!("another kind: {other:?}"),
        }
    }

    #[test]
    fn known_uploads_are_no_sign_of_a_copy() {
        let ours = [upload(1, 1, 50), upload(2, 2, 150)];
        let mut vault = with_edits(example());
        vault.notes.uploads = ours.to_vec();
        let b = claiming(B, vec![claim(1, 1, &[]), claim(2, 2, &ours[..1])]);
        assert_eq!(merge(&mut vault, &[&b, &Other::new(C, 9)]), None);
        assert_eq!(author(&vault, 51), own());
    }

    /// `common` is the greatest tick of the uploads in both lists, and with several
    /// unknown claims the smallest of those.
    #[test]
    fn split_starts_after_the_last_common_upload() {
        let ours = [upload(1, 1, 50), upload(2, 2, 100), upload(3, 3, 150)];
        let both = |numbers: &[u8]| {
            let theirs = numbers.iter().map(|number| match number {
                9 => upload(4, 9, 999),
                number => ours[usize::from(*number) - 1],
            });
            theirs.collect::<Vec<_>>()
        };
        // Of the edits with ticks 100 and 200, which ones move?
        for (claims, moved) in [
            (vec![both(&[1, 2, 9])], [false, true]),
            (vec![both(&[1, 2, 3, 9])], [false, true]),
            (vec![both(&[1])], [true, true]),
            (vec![both(&[9])], [true, true]),
            (vec![both(&[])], [true, true]),
            (vec![both(&[1, 2]), both(&[1])], [true, true]),
            (vec![both(&[1, 2, 3]), both(&[1, 2])], [false, true]),
        ] {
            let mut vault = with_edits(example());
            vault.notes.uploads = ours.to_vec();
            // In one file, and each in a file of its own.
            let claims = claims.iter().zip(20..);
            let claims: Vec<_> = claims
                .map(|(uploads, number)| claim(7, number, uploads))
                .collect();
            for files in [
                vec![claiming(B, claims.clone())],
                vec![
                    claiming(B, claims[..1].to_vec()),
                    claiming(C, claims[claims.len() - 1..].to_vec()),
                ],
            ] {
                let mut vault = open_again(&mut vault);
                let files: Vec<_> = files.iter().collect();
                let new = merge(&mut vault, &files).unwrap();
                let expected = moved.map(|moved| if moved { new } else { own() });
                assert_eq!([50, 51].map(|field| author(&vault, field)), expected);
            }
        }
    }

    /// How many of three edits, with the ticks 40, 100 and 200, keep the old id when
    /// this device reads these files. It has uploads with the ticks 50, 150 and 250.
    /// None if it does not split.
    fn kept(files: &[&Other]) -> Option<usize> {
        let mut vault = with_edits(example());
        let first = Field::Single(at(own(), 40), Value::Null);
        vault.shared.settings.insert(49, first);
        vault.notes.uploads = OURS.map(ours).to_vec();
        merge(&mut vault, files)?;
        let fields = [49, 50, 51].into_iter();
        Some(
            fields
                .filter(|field| author(&vault, *field) == own())
                .count(),
        )
    }

    const OURS: [u8; 3] = [1, 2, 3];

    fn ours(number: u8) -> Upload {
        let sequence = u64::from(number);
        upload(sequence, number, sequence * 100 - 50)
    }

    /// Two copies went on after an upload that both know. Only the last file of each
    /// line counts, and it has in common what any file on its line has.
    #[test]
    fn only_the_last_claim_of_a_line_counts() {
        let list = |numbers: &[u8]| {
            let uploads = numbers.iter().map(|number| match number {
                1..=3 => ours(*number),
                _ => upload(u64::from(*number), *number, 999),
            });
            uploads.collect::<Vec<_>>()
        };
        for (what, claims, expected) in [
            (
                "one after the other",
                vec![(5, 50, &[1][..]), (6, 60, &[50])],
                1,
            ),
            (
                "over several steps",
                vec![(7, 70, &[60]), (5, 50, &[2]), (6, 60, &[50])],
                2,
            ),
            (
                "the greatest of a line",
                vec![(5, 50, &[1]), (6, 60, &[2, 50])],
                2,
            ),
            (
                "one that others follow from does not count",
                vec![(5, 50, &[]), (6, 60, &[2, 50])],
                2,
            ),
            (
                "the smallest of two lines",
                vec![(5, 50, &[2]), (6, 60, &[50]), (6, 61, &[1])],
                1,
            ),
            (
                "a line that forks",
                vec![(5, 50, &[1]), (6, 60, &[3, 50]), (6, 61, &[50])],
                1,
            ),
            // Only a greater sequence follows.
            (
                "the same sequence",
                vec![(6, 50, &[1]), (6, 60, &[3, 50])],
                1,
            ),
            (
                "a lower sequence",
                vec![(7, 50, &[1]), (6, 60, &[3, 50])],
                1,
            ),
            // Records of backups.
            ("after a backup", vec![(0, 50, &[1]), (6, 60, &[50])], 1),
            (
                "after a backup with less",
                vec![(0, 50, &[]), (6, 60, &[2, 50])],
                2,
            ),
            ("a backup later", vec![(5, 50, &[1]), (0, 60, &[3, 50])], 1),
            // What is known does not count, but it is on the line.
            ("known", vec![(1, 1, &[]), (6, 60, &[1])], 1),
        ] {
            let claims = claims.into_iter();
            let claims =
                claims.map(|(sequence, number, uploads)| claim(sequence, number, &list(uploads)));
            let claims: Vec<_> = claims.collect();
            let (first, rest) = (claims[..1].to_vec(), claims[1..].to_vec());
            for files in [
                vec![claiming(B, claims.clone())],
                vec![claiming(B, first.clone()), claiming(C, rest.clone())],
                vec![claiming(B, rest), claiming(C, first)],
            ] {
                let files: Vec<_> = files.iter().collect();
                assert_eq!(kept(&files), Some(expected), "{what}");
            }
        }
    }

    /// Two devices can remember different uploads of one file, or one of them a backup
    /// of it.
    #[test]
    fn claims_about_one_file_are_joined() {
        for (first, second, expected) in [
            (claim(5, 50, &[ours(1)]), claim(5, 50, &[ours(2)]), 2),
            (claim(0, 50, &[ours(1)]), claim(5, 50, &[ours(1)]), 1),
        ] {
            for files in [
                [
                    claiming(B, vec![first.clone()]),
                    claiming(C, vec![second.clone()]),
                ],
                [
                    claiming(B, vec![second.clone()]),
                    claiming(C, vec![first.clone()]),
                ],
            ] {
                assert_eq!(kept(&[&files[0], &files[1]]), Some(expected));
            }
        }
        // With its sequence, the file follows from another one.
        let line = claiming(A, vec![claim(4, 40, &[ours(1)])]);
        let backup = claiming(B, vec![claim(0, 50, &[ours(2), upload(4, 40, 9)])]);
        let file = claiming(C, vec![claim(5, 50, &[])]);
        assert_eq!(kept(&[&line, &backup]), Some(1));
        assert_eq!(kept(&[&line, &backup, &file]), Some(2));
    }

    /// The example: the copy knows upload 1. Its own file 25 lists that, and B's notes
    /// know file 26, whose last 20 uploads are 6 to 25.
    #[test]
    fn own_file_shows_what_a_record_no_longer_lists() {
        let mut file = Other::new(own(), 25);
        let later = (102..=124).map(|number| upload(u64::from(number) - 100, number, 999));
        file.notes.uploads = [ours(1)].into_iter().chain(later).collect();
        let mut listed = file.notes.uploads[5..].to_vec();
        listed.push(Upload {
            sequence: 25,
            short_fingerprint: short_of(&file.file()),
            tick: 999,
        });
        assert_eq!((listed.len(), listed[0].sequence), (20, 6));
        let b = claiming(B, vec![claim(26, 126, &listed)]);
        assert_eq!(kept(&[&b, &file]), Some(1));
        assert_eq!(kept(&[&file]), Some(1));
        // Without the own file nothing shows it.
        assert_eq!(kept(&[&b]), Some(0));
    }

    fn open_again(vault: &mut Vault) -> Vault {
        let env = &mut Machine::at(NOW);
        let saved = vault.save(env).unwrap();
        open(env, &saved).unwrap()
    }

    /// Everything that a split changes in the notes and the device records.
    #[test]
    fn split_starts_a_new_device() {
        let (mut world, mut vault) = World::new();
        vault.notes.known = [(C, vec![claim(1, 5, &[])])].into();
        vault.notes.unknown = [(16, Value::Bool(true))].into();
        let copied = vault.save(&mut world.env).unwrap();
        let last_tick = vault.notes.last_tick;
        vault
            .edit(&world.env, entry(), vec![name("theirs")])
            .unwrap();
        world.upload(&mut vault);

        let env = &mut world.env;
        env.now = NOW + 1000;
        let mut copy = open(env, &copied).unwrap();
        env.given = vec![0xd1; 8];
        let new = DeviceId([0xd1; 8]);
        let (reports, to_save) = world.round(&mut copy);
        let missing = Report::Missing(C);
        assert_eq!(reports, [missing]);
        assert_eq!(to_save, ToSave::AsNewDevice { old: own(), new });
        assert_eq!(copy.device(), new);

        let notes = &copy.notes;
        assert_eq!(notes.uploads, []);
        assert_eq!(notes.uploaded, None);
        assert_eq!(notes.unknown, vault.notes.unknown);
        // The file under the old id is that of another device now.
        assert_eq!(notes.known.keys().collect::<Vec<_>>(), [&own(), &C]);
        let file = &notes.known[&own()][0];
        assert_eq!(file.short_fingerprint, short_of(&world.stored[&own()]));
        assert_eq!(file.recent, vault.notes.uploads[..1]);
        assert_eq!(file.latest_date, NOW);

        // Its record, with one tick for each field.
        let first = (NOW + 1000) * 65_536;
        assert!(first > last_tick);
        let record = &copy.shared.devices[&new.0[..]];
        let fields: Vec<_> = record.keys().map(|field| single(record, *field)).collect();
        assert_eq!(
            fields,
            [
                (first, text("Laptop")),
                (first + 1, Value::Uint(NOW + 1000)),
                (first + 2, Value::Uint(2)),
            ]
        );
        assert_eq!(notes.last_tick, first + 2);
        assert_eq!(copy.shared.devices.len(), 2);

        // Its next file is the first one of the new device.
        let first = copy.save(&mut world.env).unwrap();
        assert_eq!(copy.needs_upload(&world.env), Ok(UploadNeed::Now));
        world.upload_saved(&mut copy, &first);
        assert_eq!(copy.notes.uploads[0].sequence, 1);
        assert_eq!(world.sync(&mut vault), [missing]);
        assert_eq!(vault.device(), own());
        assert_eq!(world.sync(&mut copy), [missing]);
        assert_eq!(copy.shared, vault.shared);
    }

    /// The old record has no name, and the clock is not used while it looks wrong.
    #[test]
    fn split_without_a_name() {
        let mut vault = example();
        let record = vault.shared.devices.get_mut(&own().0[..]).unwrap();
        record.remove(&1);
        vault.clock = crate::ClockCheck::Wrong;
        let new = merge(&mut vault, &[&claiming(B, vec![claim(1, 1, &[])])]).unwrap();
        let record = &vault.shared.devices[&new.0[..]];
        assert_eq!(record.keys().collect::<Vec<_>>(), [&2, &3]);
        assert_eq!(single(record, 2), (T + 9, Value::Uint(NOW)));
        assert_eq!(single(record, 3), (T + 10, Value::Uint(2)));
    }

    /// The example of "Copied devices". The table of it is a test of `Shared`.
    #[test]
    fn split_saves_an_edit_that_would_be_erased() {
        let account = |text: &str| Edit::Account(Some(text.to_owned().into()));
        let (mut world, mut other) = World::new();
        let env = &mut world.env;
        let edits = vec![name("Mail"), password("x")];
        let e = other.add_entry(env, EntryType::Password, edits).unwrap();
        world.upload(&mut other);
        let mut b = world.join();
        world.sync(&mut other);
        world.env.now += 1;
        let copied = world.upload(&mut other);

        // This copy writes a password, and erases another entry.
        world.env.now += 1;
        let mut this = open(&world.env, &copied).unwrap();
        this.edit(&world.env, e, vec![password("y")]).unwrap();
        this.trash(&world.env, entry()).unwrap();
        this.erase(&world.env, entry()).unwrap();
        // The other copy renames the entry, and B puts it in the trash.
        world.env.now += 1;
        other.edit(&world.env, e, vec![name("Post")]).unwrap();
        world.upload(&mut other);
        world.sync(&mut b);
        b.edit(&world.env, e, vec![account("me")]).unwrap();
        b.trash(&world.env, e).unwrap();
        world.upload(&mut b);

        assert_eq!(world.round(&mut this).0, []);
        assert_ne!(this.device(), own());
        let list = this.list();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].id, list[0].in_trash), (e, None));
        assert_eq!(*list[0].name, "Post");
        let versions = this.reveal(e, HistoryField::Password).unwrap();
        let current = versions.iter().find(|version| version.current).unwrap();
        assert_eq!(*current.value, "y");
        assert_eq!(current.stamp.device, this.device());
    }

    #[test]
    fn claims_from_long_ago_are_ignored() {
        let first = 5;
        let last = first + u64::try_from(MAX_OWN_UPLOADS).unwrap() - 1;
        let list = |last| (first..=last).map(|n| upload(n, 1, n)).collect::<Vec<_>>();
        let full = list(last);
        for (uploads, sequence, is_ignored) in [
            (&full, first - 1, true),
            (&full, first, false),
            (&full, last + 1, false),
            // The list is not full, so it has every upload there was.
            (&list(last - 1), first - 1, false),
        ] {
            let mut vault = example();
            vault.notes.uploads.clone_from(uploads);
            let mut b = claiming(B, vec![claim(sequence, 9, &[])]);
            let edit = Field::Single(at(B, 3), Value::Null);
            b.shared.settings.insert(60, edit);
            assert_eq!(merge(&mut vault, &[&b]).is_none(), is_ignored);

            // The own file, first with nothing new.
            let mut ours = Other::new(own(), sequence);
            let mut vault = example();
            vault.notes.uploads.clone_from(uploads);
            assert_eq!(merge(&mut vault, &[&ours]).is_none(), is_ignored);

            let mut other_kit = ours.clone();
            let (env, stamp) = (&mut Machine::at(0), at(own(), T + 50));
            let slots = &mut other_kit.slots;
            slots
                .set_recovery(env, place().0, stamp, None, with_lock(&key()))
                .unwrap();
            let edit = Field::Single(at(own(), 3), Value::Null);
            ours.shared.settings.insert(50, edit);
            for ours in [&ours, &other_kit] {
                let mut vault = example();
                vault.notes.uploads.clone_from(uploads);
                assert!(merge(&mut vault, &[ours]).is_some());
            }
        }
    }

    /// A backup has no sequence. The uploads before it tell how old it is.
    #[test]
    fn backups_from_long_ago_are_ignored() {
        let last = 4 + u64::try_from(MAX_OWN_UPLOADS).unwrap();
        let list = |last| (5..=last).map(|n| upload(n, 1, n)).collect::<Vec<_>>();
        let full = list(last);
        for (uploads, before, is_ignored) in [
            (&full, &[][..], true),
            (&full, &[3, 4], true),
            (&full, &[4, 5], false),
            (&list(last - 1), &[4], false),
        ] {
            let before = before.iter().map(|sequence| upload(*sequence, 8, 1));
            let before: Vec<_> = before.collect();
            let mut vault = example();
            vault.notes.uploads.clone_from(uploads);
            let b = claiming(B, vec![claim(0, 9, &before)]);
            assert_eq!(merge(&mut vault, &[&b]).is_none(), is_ignored);
        }
    }

    /// The own file has news, so it counts although it is old. That B remembers it too
    /// changes nothing.
    #[test]
    fn old_own_file_counts_also_if_another_device_remembers_it() {
        let mut ours = Other::new(own(), 4);
        for has_news in [false, true] {
            if has_news {
                let edit = Field::Single(at(own(), 3), Value::Null);
                ours.shared.settings.insert(50, edit);
            }
            let b = claiming(B, vec![ours.known()]);
            for files in [vec![&b], vec![&ours], vec![&ours, &b]] {
                let mut vault = example();
                vault.notes.uploads = (5..1005).map(|n| upload(n, 1, n)).collect();
                let splits = has_news && files[0].device == own();
                assert_eq!(merge(&mut vault, &files).is_some(), splits);
            }
        }
    }

    /// The saved file left this device if its sequence and short fingerprint are in a
    /// record, or if there is a backup of it.
    #[test]
    fn record_of_the_saved_file_is_no_sign_of_a_copy() {
        for (sequence, changed, splits) in
            [(2, 0, false), (0, 0, false), (3, 0, true), (2, 1, true)]
        {
            let mut vault = example();
            let env = &mut Machine::at(NOW);
            let saved = vault.save(env).unwrap();
            assert_eq!(crate::read_header(&saved.file).unwrap().sequence, 2);
            let mut file = claim(sequence, 0, &[]);
            file.short_fingerprint = short_of(&saved.file);
            file.short_fingerprint[7] ^= changed;
            let new = merge(&mut vault, &[&claiming(B, vec![file])]);
            assert_eq!(new.is_some(), splits, "{sequence} {changed}");
            let uploads: Vec<_> = vault.notes.uploads.iter().map(|u| u.sequence).collect();
            assert_eq!(uploads, if splits { vec![] } else { vec![2] });
        }
    }

    /// Merged with the old own file, the vault has more items than the format allows.
    /// Only step 9 refuses for size, after the split.
    #[test]
    fn old_own_file_that_makes_the_vault_too_large_has_news() {
        let filler = |field| {
            // Each fits, but not two of them.
            let items = vec![Value::Uint(0); MAX_BODY_ITEMS - 1_900_000];
            (field, Field::Single(at(own(), 1), Value::Array(items)))
        };
        let mut vault = example();
        vault.notes.uploads = (5..1005).map(|n| upload(n, 1, n)).collect();
        vault.notes.uploaded = Some((1004, [1; 32]));
        vault.shared.settings.extend([filler(50)]);
        let mut ours = Other::new(own(), 4);
        ours.shared.settings.extend([filler(51)]);
        let files = [StoredFile {
            device: own(),
            bytes: &ours.file(),
        }];
        let env = &mut Machine::at(NOW);
        let round = vault.prepare_round(env, &files, None, Answers::default());
        let round = round.unwrap();
        let refused = RoundOutcome::Refused(Error::TooLarge);
        assert_eq!(*round.outcome(), refused);
        // This is how one can see the split: without it, storage only went back.
        assert_eq!(round.reports().collect::<Vec<_>>(), []);
        assert_eq!(vault.finish(round), Ok(ToSave::File));
        assert_eq!(vault.notes.uploaded, None);
        assert_eq!(vault.device, own());
    }

    /// "As it was before the round": a removal that comes with the same round, or a
    /// mark of the own file for itself, is not something new in the own file.
    #[test]
    fn old_own_file_is_compared_with_the_vault_before_the_round() {
        let mark = crate::shared::RemovalMark {
            sequence: 1,
            short_fingerprint: [1; 8],
            date_ms: 1,
        };
        let uploads: Vec<_> = (5..1005).map(|n| upload(n, 1, n)).collect();
        for (in_own_file, splits) in [(own(), false), (C, true)] {
            let mut ours = Other::new(own(), 4);
            ours.shared.set_removal(in_own_file, mark);
            let mut b = Other::new(B, 1);
            b.shared.set_removal(C, mark);
            let mut vault = example();
            vault.notes.uploads.clone_from(&uploads);
            assert_eq!(merge(&mut vault, &[&ours, &b]).is_some(), splits);
        }
    }

    // Stories. "Copy" is the one that notices.

    #[test]
    fn restored_copy_of_yesterday_keeps_the_passwords_of_both() {
        let (mut world, mut vault, id, yesterday) = with_password();
        vault.edit(&world.env, id, vec![password("today")]).unwrap();
        world.upload(&mut vault);

        let env = &world.env;
        let mut copy = open(env, &yesterday).unwrap();
        copy.edit(env, id, vec![password("again")]).unwrap();
        // Both have the same stamps now.
        let new = [&vault, &copy].map(|vault| vault.shared.entries[&id].included.clone());
        assert_eq!(new[0], new[1]);
        assert_eq!(world.sync(&mut copy), []);
        assert_ne!(copy.device(), own());
        let all = ["again", "start", "today"];
        assert_eq!(passwords(&copy, id), all);
        assert_eq!(copy.list().iter().flat_map(|e| &e.conflicts).count(), 1);
        world.sync(&mut vault);
        assert_eq!(passwords(&vault, id), all);
        assert_eq!(vault.device(), own());
    }

    /// Only B's notes know about the other copy.
    #[test]
    fn copy_is_found_through_the_notes_of_others() {
        let (mut world, mut vault, id, yesterday) = with_password();
        let mut b = world.join();
        vault.edit(&world.env, id, vec![password("today")]).unwrap();
        world.upload(&mut vault);
        world.sync(&mut b);
        world.upload(&mut b);
        world.stored.remove(&own());

        let mut copy = open(&world.env, &yesterday).unwrap();
        copy.edit(&world.env, id, vec![password("again")]).unwrap();
        // The old id is this device's own in this round, so it is not missing.
        assert_eq!(world.sync(&mut copy), []);
        assert_ne!(copy.device(), own());
        assert_eq!(passwords(&copy, id), ["again", "start", "today"]);
    }

    /// The other copy's edit travels on through two devices that merged it, and its
    /// own file is gone.
    #[test]
    fn clone_edit_relayed_by_two_devices_still_causes_a_split() {
        let (mut world, mut vault, id, yesterday) = with_password();
        let mut b = world.join();
        let mut c = world.join();
        vault.edit(&world.env, id, vec![password("today")]).unwrap();
        world.upload(&mut vault);
        world.sync(&mut b);
        // C never sees the file itself.
        world.stored.remove(&own());
        world.sync(&mut c);
        world.upload(&mut c);
        world.stored.remove(&b.device());

        let mut copy = open(&world.env, &yesterday).unwrap();
        copy.edit(&world.env, id, vec![password("again")]).unwrap();
        world.sync(&mut copy);
        assert_ne!(copy.device(), own());
        assert_eq!(passwords(&copy, id), ["again", "start", "today"]);
    }

    /// The notes of B list only the last 20 uploads, none of which the copy knows.
    /// So every edit gets the new id, also those that B cleared.
    #[test]
    fn clone_after_21_uploads_keeps_a_password_cleared_elsewhere() {
        let (mut world, mut vault, id, yesterday) = with_password();
        let mut b = world.join();
        for number in 0..21 {
            let edit = name(&number.to_string());
            vault.edit(&world.env, id, vec![edit]).unwrap();
            world.upload(&mut vault);
        }
        world.sync(&mut b);
        let env = &world.env;
        b.edit(env, id, vec![password("of b")]).unwrap();
        b.clear_history(env, id, HistoryField::Password).unwrap();
        world.upload(&mut b);
        assert_eq!(passwords(&b, id), ["of b"]);
        world.stored.remove(&own());

        let mut copy = open(&world.env, &yesterday).unwrap();
        copy.edit(&world.env, id, vec![password("of the copy")])
            .unwrap();
        world.sync(&mut copy);
        assert_ne!(copy.device(), own());
        assert_eq!(passwords(&copy, id), ["of b", "of the copy", "start"]);
    }

    /// Each overwrites the file of the other. B has seen both.
    #[test]
    fn two_copies_uploading_at_once_keep_both_passwords() {
        let (mut world, mut vault, id, saved) = with_password();
        let mut copy = open(&world.env, &saved).unwrap();
        let mut b = world.join();
        for (vault, text) in [(&mut vault, "first"), (&mut copy, "second")] {
            vault.edit(&world.env, id, vec![password(text)]).unwrap();
            world.upload(vault);
            world.sync(&mut b);
        }
        assert_eq!(b.notes.known[&own()].len(), 2);
        world.upload(&mut b);

        // Both learn from B that they are not alone.
        for _ in 0..2 {
            for vault in [&mut vault, &mut copy, &mut b] {
                world.sync(vault);
            }
        }
        for vault in [&vault, &copy, &b] {
            assert_eq!(passwords(vault, id), ["first", "second", "start"]);
        }
        assert_ne!(vault.device(), copy.device());
        assert!(vault.device() != own() || copy.device() != own());
    }

    // What is no copy.

    #[test]
    fn long_absence_is_not_a_copy() {
        let (mut world, mut vault, ..) = with_password();
        let mut b = world.join();
        // B is offline for 30 uploads.
        for _ in 0..30 {
            vault.edit(&world.env, entry(), vec![name("new")]).unwrap();
            world.upload(&mut vault);
        }
        assert_eq!(world.sync(&mut vault), []);
        assert_eq!(vault.device(), own());
        assert_eq!(world.sync(&mut b), []);
    }

    #[test]
    fn saves_without_an_upload_are_not_a_copy() {
        let (mut world, mut vault, ..) = with_password();
        let mut b = world.join();
        for _ in 0..25 {
            vault.edit(&world.env, entry(), vec![name("new")]).unwrap();
            vault.save(&mut world.env).unwrap();
        }
        world.sync(&mut vault);
        world.sync(&mut b);
        world.sync(&mut vault);
        assert_eq!(vault.device(), own());
    }

    /// A crash after *started*: the file arrived or not. The same if another file was
    /// saved before the upload ended.
    #[test]
    fn interrupted_upload_is_not_a_copy() {
        for arrived in [true, false] {
            for saved_again in [true, false] {
                let (mut world, mut vault, ..) = with_password();
                let mut b = world.join();
                let env = &mut world.env;
                vault.edit(env, entry(), vec![name("new")]).unwrap();
                let mut saved = vault.save(env).unwrap();
                (saved, _) = vault.start_upload(&saved);
                if arrived {
                    world.stored.insert(own(), saved.file.clone());
                }
                if saved_again {
                    vault
                        .edit(&world.env, entry(), vec![name("newer")])
                        .unwrap();
                    saved = vault.save(&mut world.env).unwrap();
                }
                world.sync(&mut b);

                let mut vault = open(&world.env, &saved).unwrap();
                assert_eq!(world.sync(&mut vault), []);
                assert_eq!(vault.device(), own());
                world.sync(&mut b);
                assert_eq!(vault.shared, b.shared);
            }
        }
    }

    // After a split.

    #[test]
    fn local_secret_moves_to_the_new_id() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let old = vault.device();
        let sealed = seal_local(
            env,
            vault.key(),
            vault.id(),
            old,
            LocalPurpose::Storage,
            b"login",
        )
        .unwrap();
        let new = merge(&mut vault, &[&claiming(B, vec![claim(1, 1, &[])])]).unwrap();
        let login =
            open_local(vault.key(), vault.id(), old, LocalPurpose::Storage, &sealed).unwrap();
        let moved = seal_local(
            env,
            vault.key(),
            vault.id(),
            new,
            LocalPurpose::Storage,
            &login,
        )
        .unwrap();
        let read = |sealed| {
            let device = vault.device();
            open_local(
                vault.key(),
                vault.id(),
                device,
                LocalPurpose::Storage,
                sealed,
            )
        };
        assert_eq!(read(&moved).unwrap()[..], b"login"[..]);
        assert_eq!(read(&sealed).err(), Some(Error::Damaged));
    }

    #[test]
    fn two_splits_leave_a_record_of_each_id() {
        let mut vault = example();
        let first = merge(&mut vault, &[&claiming(B, vec![claim(1, 1, &[])])]).unwrap();
        // A claim about the first id is no longer about this device.
        let again = claiming(B, vec![claim(1, 1, &[])]);
        assert_eq!(merge(&mut vault, &[&again]), None);
        let mut b = Other::new(B, 2);
        b.notes.known = [(first, vec![claim(1, 2, &[])])].into();
        let second = merge(&mut vault, &[&b]);
        let second = second.unwrap();
        let devices = vault.shared.devices.keys();
        let mut expected = [own(), first, second].map(|device| device.0.to_vec());
        expected.sort();
        assert_eq!(devices.cloned().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn old_copy_of_a_removed_device_does_not_come_back() {
        let (mut world, mut vault, id, yesterday) = with_password();
        let mut b = world.join();
        vault.edit(&world.env, id, vec![password("today")]).unwrap();
        world.upload(&mut vault);
        world.sync(&mut b);
        world.remove(&mut b, own());
        world.upload(&mut b);

        let mut copy = open(&world.env, &yesterday).unwrap();
        let before = snapshot(&copy);
        let round = world.prepare(&copy);
        assert_eq!(*round.outcome(), RoundOutcome::Removed);
        let reports: Vec<_> = round.reports().collect();
        assert_eq!(reports, [Report::RemovedHere]);
        copy.finish(round).unwrap();
        assert_eq!(copy.shared, before.shared);
        assert!(copy.is_removed());
    }
}
