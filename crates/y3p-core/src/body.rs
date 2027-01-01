//! The contents of a vault file to and from CBOR, and their digest (sections 8
//! and 9 of the format).

use std::collections::BTreeMap;
use std::mem::take;
use std::ops::RangeBounds;

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::cbor::{Value, bytes, compare, decode, encode, encode_parts, items};
use crate::codes::is_kit_id;
use crate::crypto::{LABEL_PREFIX, clear_stack_after};
use crate::edit::{
    SITE_PASSKEY, SITE_PASSKEY_INFO, SITE_RECOVERY_CODES, USED_RECOVERY_CODES, can_have_any_value,
    is_known, is_secret,
};
use crate::limits::{MAX_KNOWN_UPLOADS, MAX_OTP_SECRET_BYTES, MAX_OWN_UPLOADS, MAX_TICK};
use crate::lock::{LOCKED, can_be_sealed, is_sealed};
use crate::shared::is_erased;
use crate::site_passkey::{is_info, is_secret_value};
use crate::site_recovery_codes::{self, is_mark};
use crate::{DeviceId, Entry, EntryId, Error, Field, Record, Seen, Shared, Slots, Stamp, Version};

/// A file with a greater minimum reader version has parts that this version does
/// not understand.
pub(crate) const READER_VERSION: u16 = 1;

/// The first key in the body and in the notes that a later version can use while
/// this one still reads the file.
const FIRST_FREE_KEY: u64 = 16;

/// One upload of a file, as notes remember it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Upload {
    pub sequence: u64,
    /// The first 8 bytes of the fingerprint.
    pub short_fingerprint: [u8; 8],
    /// The last tick in the notes of that file.
    pub tick: u64,
}

/// A file of another device that this vault includes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// 0 for a backup that was restored: nobody says that it was ever in storage.
    pub sequence: u64,
    pub short_fingerprint: [u8; 8],
    /// The latest date in the notes of that file.
    pub latest_date: u64,
    /// The last 20 uploads in the notes of that file.
    pub recent: Vec<Upload>,
}

/// What a device writes down for itself. Never merged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    /// The last 1,000 files whose upload was started, by ascending sequence.
    pub uploads: Vec<Upload>,
    /// The files of each other device, by ascending short fingerprint. Normally
    /// one, or more if the device was copied or a backup of it was restored.
    pub known: BTreeMap<DeviceId, Vec<Known>>,
    pub last_tick: u64,
    /// The greatest time seen while the clock looked right, in milliseconds.
    pub latest_date: u64,
    /// 1 storage moved or 2 fresh keys, and the date.
    pub moved: Option<(u64, u64)>,
    /// Sequence and content digest of the last finished upload.
    pub uploaded: Option<(u64, [u8; 32])>,
    /// What only a later version understands, by its key.
    pub unknown: BTreeMap<u64, Value>,
}

impl Known {
    pub(crate) fn is_backup(&self) -> bool {
        self.sequence == 0
    }

    fn lists(&self, short_fingerprint: [u8; 8]) -> bool {
        let mut recent = self.recent.iter();
        recent.any(|upload| upload.short_fingerprint == short_fingerprint)
    }

    /// Whether it is this file, or lists it.
    fn includes(&self, short_fingerprint: [u8; 8]) -> bool {
        self.short_fingerprint == short_fingerprint || self.lists(short_fingerprint)
    }
}

impl Notes {
    /// The newest known file of another device: the one with the greatest
    /// sequence, then the greatest short fingerprint. Never a backup.
    pub(crate) fn newest_known(&self, device: DeviceId) -> Option<&Known> {
        let files = self.known.get(&device)?.iter();
        let files = files.filter(|file| !file.is_backup());
        files.max_by_key(|file| (file.sequence, file.short_fingerprint))
    }

    /// Whether this file of another device was merged: it is a known file, or a newer one
    /// lists it. A backup does not count.
    pub(crate) fn knows(&self, device: DeviceId, short_fingerprint: [u8; 8]) -> bool {
        let mut files = self.known.get(&device).into_iter().flatten();
        files.any(|file| !file.is_backup() && file.includes(short_fingerprint))
    }

    /// The same, but a backup counts too: what is in it was merged.
    pub(crate) fn includes(&self, device: DeviceId, short_fingerprint: [u8; 8]) -> bool {
        let mut files = self.known.get(&device).into_iter().flatten();
        files.any(|file| file.includes(short_fingerprint))
    }

    /// Adds a file whose upload was started, unless it is there already, and
    /// keeps the last 1,000.
    pub(crate) fn add_upload(&mut self, upload: Upload) {
        if self.uploads.contains(&upload) {
            return;
        }
        self.uploads.push(upload);
        let too_many = self.uploads.len().saturating_sub(MAX_OWN_UPLOADS);
        self.uploads.drain(..too_many);
    }

    /// Writes down a file of another device that this vault includes ("Remembering
    /// files", section 7 of merging). `file.recent` are all uploads that are listed
    /// with it. `own` is the id of this device.
    ///
    /// A backup never takes the place of a file, and never keeps one out.
    pub(crate) fn remember(&mut self, own: DeviceId, device: DeviceId, mut file: Known) {
        if device == own {
            return;
        }
        // Whether the first one counts for what happens to the second one.
        let counts = |one: &Known, other: &Known| !one.is_backup() || other.is_backup();
        let files = self.known.entry(device).or_default();
        let mut held = files.iter();
        if held.any(|held| counts(held, &file) && held.lists(file.short_fingerprint)) {
            return;
        }
        let is_same = |held: &Known| held.short_fingerprint == file.short_fingerprint;
        files.retain(|held| {
            let is_replaced = is_same(held) && held.is_backup() && !file.is_backup();
            !is_replaced && !(counts(&file, held) && file.lists(held.short_fingerprint))
        });
        if !files.iter().any(is_same) {
            let too_many = file.recent.len().saturating_sub(MAX_KNOWN_UPLOADS);
            file.recent.drain(..too_many);
            files.push(file);
            files.sort_by_key(|file| file.short_fingerprint);
        }
    }

    /// Notes the greatest time seen, if there is one: none while the clock looks
    /// wrong.
    pub(crate) fn note_date(&mut self, clock_ms: Option<u64>) {
        self.latest_date = clock_ms.unwrap_or(0).max(self.latest_date);
    }

    /// The latest dates in the known files of other devices.
    pub(crate) fn others_dates(&self) -> Vec<u64> {
        let files = self.known.values().flatten();
        files.map(|file| file.latest_date).collect()
    }
}

/// Reads the contents of a genuine file, with the checks of section 8 of the
/// format in their order.
///
/// `min_reader` is the minimum reader version in the header. Above 1, keys and
/// field kinds that this version does not know are left out instead of refused.
/// Such contents are only for showing: written again, they would lose what was
/// left out.
///
/// `device` is the device id in the header. The notes never name it.
pub fn decode_body(
    bytes: &[u8],
    min_reader: u16,
    device: DeviceId,
) -> Result<(Shared, Notes), Error> {
    #[cfg(feature = "test-tools")]
    return crate::test_tools::decode_once(bytes, (min_reader, device), || {
        read_body(bytes, min_reader, device)
    });
    #[cfg(not(feature = "test-tools"))]
    read_body(bytes, min_reader, device)
}

fn read_body(bytes: &[u8], min_reader: u16, device: DeviceId) -> Result<(Shared, Notes), Error> {
    let reader = Reader {
        newer: min_reader > READER_VERSION,
    };
    // Steps 1 to 7, each for the whole body before the next one.
    let mut body = pairs(decode(bytes)?, &[1, 2, 3, 4, 5])?;
    reader.refuse_newer(&body, 6..FIRST_FREE_KEY)?;
    let notes = pairs(required(&mut body, 5)?, &[1, 2, 3, 4])?;
    // Not used, and refused in a newer file too.
    if find(&notes, 5).is_some() {
        return Err(Error::InvalidContents);
    }
    reader.refuse_newer(&notes, 8..FIRST_FREE_KEY)?;
    let entries = rows(required(&mut body, 3)?)?
        .into_iter()
        .map(|[id, entry]| Ok((EntryId(self::bytes(id)?), pairs(entry, &[])?)))
        .collect::<Result<Vec<_>, Error>>()?;
    for (_, entry) in &entries {
        reader.refuse_newer(entry, 5..)?;
    }

    // Step 8.
    let ascending = entries.is_sorted_by(|(a, _), (b, _)| a < b);
    let shared = Shared {
        settings: reader.record(required(&mut body, 1)?)?,
        devices: reader.collection(required(&mut body, 2)?)?,
        entries: entries
            .into_iter()
            .map(|(id, entry)| Ok((id, reader.entry(entry)?)))
            .collect::<Result<_, Error>>()?,
        erased: keyed_rows(required(&mut body, 4)?)?
            .into_iter()
            .map(|[id, list]| Ok((EntryId(self::bytes(id)?), Seen::from_value(list)?)))
            .collect::<Result<_, Error>>()?,
        unknown: free_keys(body)
            .map(|(key, records)| Ok((key, reader.collection(records)?)))
            .collect::<Result<_, Error>>()?,
    };
    let notes = read_notes(notes)?;
    if ascending && is_valid_shared(&shared) && is_valid_notes(&notes, device) {
        Ok((shared, notes))
    } else {
        Err(Error::InvalidContents)
    }
}

/// Writes the contents of a file with minimum reader version 1.
///
/// Refuses everything that [`decode_body`] would refuse, with `InvalidContents`,
/// or `TooLarge` for too many items. It checks the contents themselves and does
/// not read the result back. Not checked: the size of the file, and the limits
/// that only count when editing. `device` is the device id for the header.
///
/// Not for contents that were read with a minimum reader version above 1: parts
/// of them can be left out, and this function cannot notice.
pub fn encode_body(
    shared: &Shared,
    notes: &Notes,
    device: DeviceId,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    if !is_valid_shared(shared) || !is_valid_notes(notes, device) {
        return Err(Error::InvalidContents);
    }
    encode(&body_value(shared, Some(notes)))
}

/// How many bytes [`encode_body`] gives, without its checks except for `TooLarge`.
pub(crate) fn body_length(shared: &Shared, notes: &Notes) -> Result<usize, Error> {
    encoded_length(&body_value(shared, Some(notes)))
}

/// How many bytes of the contents an entry takes, without its id. One that no file
/// can hold, which no vault has, counts as endless.
pub(crate) fn entry_length(entry: &Entry) -> usize {
    encoded_length(&entry_value(entry)).unwrap_or(usize::MAX)
}

fn encoded_length(value: &Value) -> Result<usize, Error> {
    let mut length = 0_usize;
    encode_parts(value, |part| length = length.saturating_add(part.len()))?;
    Ok(length)
}

/// The content digest (section 9 of the format). Two vaults with the same shared
/// contents and slots have the same one, whatever their notes.
///
/// For contents that [`encode_body`] accepts: this makes no checks except those
/// of the encoding. Not for contents that were read with a minimum reader version
/// above 1: parts of them can be left out, and this function cannot notice.
pub fn content_digest(shared: &Shared, slots: &Slots) -> Result<[u8; 32], Error> {
    let body = body_value(shared, None);
    // The hash keeps the last contents that it got on the stack.
    clear_stack_after(|| {
        let mut hash = Sha256::new()
            .chain_update(LABEL_PREFIX)
            .chain_update(b"digest");
        encode_parts(&body, |part| hash.update(part))?;
        Ok(hash.chain_update(slots.to_bytes()).finalize().into())
    })
}

/// The pairs of a map, by ascending key.
type Pairs = Vec<(u64, Value)>;

/// A map without key 0 and with all of these.
fn pairs(value: Value, required: &[u64]) -> Result<Pairs, Error> {
    let pairs = value.into_map().ok_or(Error::InvalidContents)?;
    if find(&pairs, 0).is_some() || required.iter().any(|key| find(&pairs, *key).is_none()) {
        return Err(Error::InvalidContents);
    }
    Ok(pairs)
}

/// Where a key is.
fn find(pairs: &[(u64, Value)], key: u64) -> Option<usize> {
    pairs.binary_search_by_key(&key, |(key, _)| *key).ok()
}

/// Takes the value of a key, and leaves `null` there.
fn optional(pairs: &mut Pairs, key: u64) -> Option<Value> {
    let at = find(pairs, key)?;
    pairs.get_mut(at).map(|(_, value)| take(value))
}

fn required(pairs: &mut Pairs, key: u64) -> Result<Value, Error> {
    optional(pairs, key).ok_or(Error::InvalidContents)
}

/// The keys that a later version can use without raising the minimum reader
/// version.
fn free_keys(pairs: Pairs) -> impl Iterator<Item = (u64, Value)> {
    pairs.into_iter().filter(|(key, _)| *key >= FIRST_FREE_KEY)
}

/// The arrays in an array, each of exactly `N` items.
fn rows<const N: usize>(value: Value) -> Result<Vec<[Value; N]>, Error> {
    let rows = value.into_array().ok_or(Error::InvalidContents)?;
    rows.into_iter().map(items).collect()
}

/// `[[key, value], ...]` in ascending order of the encoded keys, without repeats.
fn keyed_rows(value: Value) -> Result<Vec<[Value; 2]>, Error> {
    let rows = rows(value)?;
    if !rows.is_sorted_by(|[a, _], [b, _]| compare(a, b).is_lt()) {
        return Err(Error::InvalidContents);
    }
    Ok(rows)
}

fn uint(value: &Value) -> Result<u64, Error> {
    match value {
        Value::Uint(number) => Ok(*number),
        _ => Err(Error::InvalidContents),
    }
}

/// Reads the parts that a later version can add to.
struct Reader {
    /// The file says that it needs a newer version, so what this one does not
    /// know is left out.
    newer: bool,
}

impl Reader {
    /// Refuses these keys. In a newer file they stay, and nobody asks for them.
    fn refuse_newer(&self, pairs: &Pairs, keys: impl RangeBounds<u64>) -> Result<(), Error> {
        if !self.newer && pairs.iter().any(|(key, _)| keys.contains(key)) {
            return Err(Error::NeedsNewerVersion);
        }
        Ok(())
    }

    fn record(&self, value: Value) -> Result<Record, Error> {
        let fields = value.into_map().ok_or(Error::InvalidContents)?;
        fields
            .into_iter()
            .filter(|(_, field)| !(self.newer && Field::is_unknown_kind(field)))
            .map(|(number, field)| Ok((number, Field::from_value(field)?)))
            .collect()
    }

    fn collection(&self, value: Value) -> Result<BTreeMap<Vec<u8>, Record>, Error> {
        let record = |[id, record]: [Value; 2]| {
            let mut id = id.into_bytes().ok_or(Error::InvalidContents)?;
            Ok((take(&mut *id), self.record(record)?))
        };
        keyed_rows(value)?.into_iter().map(record).collect()
    }

    fn entry(&self, mut entry: Pairs) -> Result<Entry, Error> {
        let trash = |value| {
            let [date, list] = items(value)?;
            Ok::<_, Error>((uint(&date)?, Seen::from_value(list)?))
        };
        Ok(Entry {
            kind: uint(&required(&mut entry, 1)?)?,
            included: Seen::from_value(required(&mut entry, 2)?)?,
            fields: self.record(required(&mut entry, 3)?)?,
            trash: optional(&mut entry, 4).map(trash).transpose()?,
        })
    }
}

fn read_notes(mut notes: Pairs) -> Result<Notes, Error> {
    let mut known: BTreeMap<DeviceId, Vec<Known>> = BTreeMap::new();
    for [device, sequence, short_fingerprint, latest_date, recent] in
        rows(required(&mut notes, 2)?)?
    {
        let device = DeviceId(bytes(device)?);
        // The order of the files of one device is checked with the other rules.
        if known.keys().next_back() > Some(&device) {
            return Err(Error::InvalidContents);
        }
        known.entry(device).or_default().push(Known {
            sequence: uint(&sequence)?,
            short_fingerprint: bytes(short_fingerprint)?,
            latest_date: uint(&latest_date)?,
            recent: read_uploads(recent)?,
        });
    }
    let moved = |value| {
        let [kind, date] = items(value)?;
        Ok::<_, Error>((uint(&kind)?, uint(&date)?))
    };
    let uploaded = |value| {
        let [sequence, digest] = items(value)?;
        Ok::<_, Error>((uint(&sequence)?, bytes(digest)?))
    };
    Ok(Notes {
        uploads: read_uploads(required(&mut notes, 1)?)?,
        known,
        last_tick: uint(&required(&mut notes, 3)?)?,
        latest_date: uint(&required(&mut notes, 4)?)?,
        moved: optional(&mut notes, 6).map(moved).transpose()?,
        uploaded: optional(&mut notes, 7).map(uploaded).transpose()?,
        unknown: free_keys(notes).collect(),
    })
}

fn read_uploads(value: Value) -> Result<Vec<Upload>, Error> {
    let upload = |[sequence, short_fingerprint, tick]: [Value; 3]| {
        Ok(Upload {
            sequence: uint(&sequence)?,
            short_fingerprint: bytes(short_fingerprint)?,
            tick: uint(&tick)?,
        })
    };
    rows(value)?.into_iter().map(upload).collect()
}

/// The rules of step 8 that the types do not already ensure, for reading and for
/// writing.
fn is_valid_shared(shared: &Shared) -> bool {
    let mut devices = shared.devices.iter();
    let mut entries = shared.entries.iter();
    let mut unknown = shared.unknown.iter();
    is_valid_record(&shared.settings, Table::Settings)
        && devices.all(|(id, record)| id.len() == 8 && is_valid_record(record, Table::Device))
        && entries
            .all(|(id, entry)| !is_erased(&shared.erased, *id, entry) && is_valid_entry(entry))
        && shared.erased.values().all(Seen::is_valid)
        && unknown.all(|(key, records)| {
            let mut records = records.values();
            *key >= FIRST_FREE_KEY && records.all(|record| is_valid_record(record, Table::Unknown))
        })
}

fn is_valid_entry(entry: &Entry) -> bool {
    let trash = entry.trash.as_ref();
    let covers = |stamp: &Stamp| entry.included.covers(stamp);
    entry.included.is_valid()
        && trash.is_none_or(|(_, list)| list.is_valid())
        && is_valid_record(&entry.fields, Table::Entry)
        && entry.fields.values().flat_map(Field::stamps).all(covers)
}

fn is_valid_record(record: &Record, table: Table) -> bool {
    let mut fields = record.iter();
    fields.all(|(number, field)| field.is_valid() && table.allows(*number, field))
}

/// The tables of known fields.
#[derive(Clone, Copy)]
enum Table {
    Settings,
    Device,
    Entry,
    /// For collections that only a later version understands.
    Unknown,
}

impl Table {
    /// Whether a field is of the kind in the table, and holds only values and
    /// keys that the table allows. Unknown fields can be anything.
    fn allows(self, number: u64, field: &Field) -> bool {
        match (self, number, field) {
            (Self::Settings, 1, Field::Single(_, name)) => is_text(name),
            (Self::Settings, 3, Field::Items(kits)) => kits
                .iter()
                .all(|(key, (_, kit))| is_bytes(&key.0, 32) && is_null_or(kit, is_kit)),

            (Self::Device, 1, Field::Single(_, name)) => is_text(name),
            (Self::Device, 2, Field::Single(_, date)) => is_uint(date, ..),
            (Self::Device, 3, Field::Single(_, version)) => is_uint(version, ..=0xffff),
            (Self::Device, 4, Field::Mark(removed)) => is_removal(removed),

            (Self::Entry, 1..=4 | 9 | SITE_PASSKEY_INFO, Field::Single(_, value)) => {
                is_entry_value(number, value)
            }
            (Self::Entry, _, Field::History(history)) if is_secret(number) => {
                let mut versions = history.versions.values();
                versions.all(|Version { value, .. }| match is_sealed(value) {
                    true => can_be_sealed(value),
                    false => can_have_any_value(number) || is_entry_value(number, value),
                })
            }
            (Self::Entry, 10, Field::Items(websites)) => websites
                .iter()
                .all(|(address, (_, value))| is_text(&address.0) && is_entry_value(number, value)),

            (Self::Entry, USED_RECOVERY_CODES, Field::Items(codes)) => {
                codes.iter().all(|(id, (_, value))| is_mark(id, value))
            }

            (Self::Entry, LOCKED, Field::Single(_, value)) => is_uint(value, ..=1),

            _ => !self.knows(number),
        }
    }

    fn knows(self, number: u64) -> bool {
        match self {
            Self::Settings => matches!(number, 1 | 3),
            Self::Device => (1..=4).contains(&number),
            Self::Entry => is_known(number),
            Self::Unknown => false,
        }
    }
}

/// Whether the settings, a device or another collection has something that only a later
/// version understands.
pub(crate) fn has_unknown_outside_entries(shared: &Shared) -> bool {
    let has_unknown =
        |record: &Record, table: Table| !record.keys().all(|field| table.knows(*field));
    has_unknown(&shared.settings, Table::Settings)
        || { shared.devices.values() }.any(|device| has_unknown(device, Table::Device))
        || shared.unknown.values().any(|records| !records.is_empty())
}

/// Whether a known field of an entry can hold this value: a single, a version in
/// a history, or the value of a website.
pub(crate) fn is_entry_value(number: u64, value: &Value) -> bool {
    match number {
        1..=3 => is_null_or(value, is_text),
        4 => is_null_or(value, |hue| is_uint(hue, ..360)),
        5 | 7 | 8 => is_text(value),
        6 => is_one_time_code(value),
        9 => is_null_or(value, |day| is_uint(day, ..)),
        10 => is_null_or(value, |value| is_uint(value, ..=1)),
        SITE_PASSKEY => is_secret_value(value),
        SITE_PASSKEY_INFO => is_info(value),
        SITE_RECOVERY_CODES => site_recovery_codes::from_value(value).is_some(),
        USED_RECOVERY_CODES => *value == Value::Uint(1),
        _ => false,
    }
}

fn is_text(value: &Value) -> bool {
    matches!(value, Value::Text(_))
}

fn is_bytes(value: &Value, length: usize) -> bool {
    matches!(value, Value::Bytes(bytes) if bytes.len() == length)
}

fn is_uint(value: &Value, range: impl RangeBounds<u64>) -> bool {
    matches!(value, Value::Uint(number) if range.contains(number))
}

fn is_null_or(value: &Value, is_allowed: impl Fn(&Value) -> bool) -> bool {
    matches!(value, Value::Null) || is_allowed(value)
}

/// The items of an array, or none.
fn parts(value: &Value) -> &[Value] {
    match value {
        Value::Array(parts) => parts,
        _ => &[],
    }
}

/// `[kit id, type, created date]`.
fn is_kit(value: &Value) -> bool {
    matches!(parts(value), [Value::Text(id), kind, date]
        if is_kit_id(id) && is_uint(kind, 1..=2) && is_uint(date, ..))
}

/// `[sequence, short fingerprint, date]` of the newest known file. If there is
/// none, both the sequence and the fingerprint are zero.
fn is_removal(value: &Value) -> bool {
    matches!(parts(value), [sequence, Value::Bytes(fingerprint), date]
        if fingerprint.len() == 8
            && (is_uint(sequence, 1..) || is_uint(sequence, ..1) && *fingerprint == [0; 8])
            && is_uint(date, ..))
}

/// `[secret, algorithm, digits, period]`.
fn is_one_time_code(value: &Value) -> bool {
    matches!(parts(value), [Value::Bytes(secret), algorithm, digits, period]
        if (1..=MAX_OTP_SECRET_BYTES).contains(&secret.len())
            && is_uint(algorithm, 1..=3)
            && is_uint(digits, 6..=8)
            && is_uint(period, 1..=300))
}

/// The rules of step 8 for the notes of this device, for reading and for writing.
fn is_valid_notes(notes: &Notes, device: DeviceId) -> bool {
    let mut known = notes.known.iter();
    is_valid_uploads(&notes.uploads, MAX_OWN_UPLOADS)
        && known.all(|(id, files)| {
            let mut each = files.iter();
            *id != device
                && !files.is_empty()
                && files.is_sorted_by(|a, b| a.short_fingerprint < b.short_fingerprint)
                && each.all(|file| is_valid_uploads(&file.recent, MAX_KNOWN_UPLOADS))
        })
        && notes.last_tick <= MAX_TICK
        && notes.moved.is_none_or(|(kind, _)| matches!(kind, 1 | 2))
        && notes.uploaded.is_none_or(|(sequence, _)| sequence > 0)
        && notes.unknown.keys().all(|key| *key >= FIRST_FREE_KEY)
}

fn is_valid_uploads(uploads: &[Upload], most: usize) -> bool {
    let mut each = uploads.iter();
    uploads.len() <= most
        && uploads.is_sorted_by(|a, b| a.sequence < b.sequence)
        && each.all(|upload| upload.sequence > 0 && upload.tick <= MAX_TICK)
}

/// The body in the form and order of the format, with a copy of every value.
/// Without the notes it is what the content digest covers.
fn body_value(shared: &Shared, notes: Option<&Notes>) -> Value {
    let entries = shared.entries.iter();
    let erased = shared.erased.iter();
    let unknown = shared.unknown.iter();
    let known = [
        (1, record_value(&shared.settings)),
        (2, collection_value(&shared.devices)),
        (
            3,
            array(entries.map(|(id, entry)| array([bytes_value(&id.0), entry_value(entry)]))),
        ),
        (
            4,
            array(erased.map(|(id, list)| array([bytes_value(&id.0), list.to_value()]))),
        ),
    ];
    let notes = notes.map(|notes| (5, notes_value(notes)));
    let unknown = unknown.map(|(key, records)| (*key, collection_value(records)));
    Value::Map(known.into_iter().chain(notes).chain(unknown).collect())
}

fn array(items: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(items.into_iter().collect())
}

fn bytes_value(bytes: &[u8]) -> Value {
    Value::Bytes(bytes.to_vec())
}

fn record_value(record: &Record) -> Value {
    let fields = record.iter();
    Value::Map(
        fields
            .map(|(number, field)| (*number, field.to_value()))
            .collect(),
    )
}

fn collection_value(records: &BTreeMap<Vec<u8>, Record>) -> Value {
    // An encoded id starts with its length.
    let mut records: Vec<_> = records.iter().collect();
    records.sort_by_key(|(id, _)| (id.len(), *id));
    let records = records.into_iter();
    array(records.map(|(id, record)| array([bytes_value(id), record_value(record)])))
}

fn entry_value(entry: &Entry) -> Value {
    let known = [
        (1, Value::Uint(entry.kind)),
        (2, entry.included.to_value()),
        (3, record_value(&entry.fields)),
    ];
    let trash = entry.trash.iter();
    let trash = trash.map(|(date, list)| (4, array([Value::Uint(*date), list.to_value()])));
    Value::Map(known.into_iter().chain(trash).collect())
}

fn notes_value(notes: &Notes) -> Value {
    let known = notes.known.iter().flat_map(|(device, files)| {
        files.iter().map(|file| {
            array([
                bytes_value(&device.0),
                Value::Uint(file.sequence),
                bytes_value(&file.short_fingerprint),
                Value::Uint(file.latest_date),
                uploads_value(&file.recent),
            ])
        })
    });
    let required = [
        (1, uploads_value(&notes.uploads)),
        (2, array(known)),
        (3, Value::Uint(notes.last_tick)),
        (4, Value::Uint(notes.latest_date)),
    ];
    let moved = notes.moved.iter();
    let moved = moved.map(|(kind, date)| (6, array([Value::Uint(*kind), Value::Uint(*date)])));
    let uploaded = notes.uploaded.iter();
    let uploaded = uploaded
        .map(|(sequence, digest)| (7, array([Value::Uint(*sequence), bytes_value(digest)])));
    let unknown = notes.unknown.iter();
    let unknown = unknown.map(|(key, value)| (*key, value.clone()));
    let optional = moved.chain(uploaded).chain(unknown);
    Value::Map(required.into_iter().chain(optional).collect())
}

fn uploads_value(uploads: &[Upload]) -> Value {
    array(uploads.iter().map(|upload| {
        array([
            Value::Uint(upload.sequence),
            bytes_value(&upload.short_fingerprint),
            Value::Uint(upload.tick),
        ])
    }))
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::{Known, Notes, Upload, body_value, content_digest, decode_body, encode_body};
    use crate::cbor::{Value, encode};
    use crate::limits::{MAX_BODY_ITEMS, MAX_TICK};
    use crate::testing::{A, B, BODY, C, N as OWN, at, example_slots, hex, seen};
    use crate::{
        DeviceId, Entry, EntryId, Error, Field, History, ItemKey, Record, Seen, Shared, Stamp,
        Version,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    // Short ways to write CBOR values.

    fn uint(number: u64) -> Value {
        Value::Uint(number)
    }

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    /// The same byte `count` times.
    fn bytes(byte: u8, count: usize) -> Value {
        Value::Bytes(vec![byte; count])
    }

    fn list<const N: usize>(items: [Value; N]) -> Value {
        Value::Array(items.into())
    }

    fn map<const N: usize>(pairs: [(u64, Value); N]) -> Value {
        Value::Map(pairs.into())
    }

    fn device(device: DeviceId) -> Value {
        Value::Bytes(device.0.to_vec())
    }

    fn stamp(id: DeviceId, tick: u64) -> Value {
        list([uint(tick), device(id)])
    }

    /// One pair in a list of seen edits.
    fn edit(id: DeviceId, tick: u64) -> Value {
        list([device(id), uint(tick)])
    }

    fn single(tick: u64, value: Value) -> Value {
        list([uint(0), stamp(A, tick), value])
    }

    /// A history with one version.
    fn history(tick: u64, value: Value) -> Value {
        let version = list([stamp(A, tick), value, list([])]);
        list([uint(1), list([]), list([version])])
    }

    fn mark(value: Value) -> Value {
        list([uint(2), value])
    }

    fn item(key: Value, tick: u64, value: Value) -> Value {
        list([key, stamp(A, tick), value])
    }

    fn upload(sequence: u64, fingerprint: u8, tick: u64) -> Value {
        list([uint(sequence), bytes(fingerprint, 8), uint(tick)])
    }

    fn code(secret: usize, algorithm: u64, digits: u64, period: u64) -> Value {
        let numbers = [algorithm, digits, period].map(uint);
        Value::Array([bytes(1, secret)].into_iter().chain(numbers).collect())
    }

    /// A body with everything that section 8 of the format describes, and things
    /// that only a later version understands. [`full_contents`] is the same.
    fn full() -> Value {
        let kit = list([text("7K3Q"), uint(1), uint(1000)]);
        let later_item = list([bytes(1, 16), device(B), uint(5)]);
        let settings = map([
            (1, single(1, text("Home"))),
            (
                3,
                list([
                    uint(3),
                    list([
                        item(bytes(1, 32), 3, kit),
                        item(bytes(2, 32), 4, Value::Null),
                    ]),
                ]),
            ),
            (
                4,
                list([uint(3), list([item(later_item, 5, Value::Bool(true))])]),
            ),
            (20, mark(Value::Null)),
        ]);
        let laptop = map([
            (1, single(6, text("Laptop"))),
            (2, single(7, uint(1000))),
            (3, single(8, uint(1))),
            (4, mark(list([uint(9), bytes(1, 8), uint(2000)]))),
        ]);
        let passwords = list([
            uint(1),
            list([edit(A, 10)]),
            list([
                list([stamp(B, 9), text("one"), list([edit(A, 10)])]),
                list([stamp(A, 17), text("two"), list([edit(A, 10), edit(B, 9)])]),
            ]),
        ]);
        let websites = list([
            uint(3),
            list([
                item(text("b.example"), 20, uint(0)),
                item(text("aa.example"), 21, uint(1)),
                item(text("bb.example"), 22, Value::Null),
            ]),
        ]);
        let entry = map([
            (1, uint(2)),
            (2, list([edit(A, 30), edit(B, 9)])),
            (
                3,
                map([
                    (1, single(11, text("Mail"))),
                    (2, single(12, text("me"))),
                    (3, single(13, text("star"))),
                    (4, single(14, uint(200))),
                    (5, history(15, text("notes"))),
                    (6, history(16, code(20, 1, 6, 30))),
                    (7, passwords),
                    (8, history(18, text("token"))),
                    (9, single(19, uint(20_000))),
                    (10, websites),
                    (11, single(23, Value::Bool(false))),
                ]),
            ),
            (4, list([uint(3000), list([edit(A, 29)])])),
        ]);
        let later_entry = map([(1, uint(9)), (2, list([])), (3, map([]))]);
        let known = |id, sequence, fingerprint, uploads| {
            let fingerprint = bytes(fingerprint, 8);
            list([device(id), uint(sequence), fingerprint, uint(4000), uploads])
        };
        let notes = map([
            (1, list([upload(1, 9, 0), upload(3, 1, 25)])),
            (
                2,
                list([
                    known(B, 8, 1, list([])),
                    known(B, 7, 2, list([upload(5, 4, 1), upload(6, 3, 2)])),
                    known(C, 1, 1, list([])),
                ]),
            ),
            (3, uint(30)),
            (4, uint(5000)),
            (6, list([uint(1), uint(6000)])),
            (7, list([uint(3), bytes(5, 32)])),
            (16, text("later")),
            (17, Value::Null),
        ]);
        map([
            (1, settings),
            (
                2,
                list([list([device(A), laptop]), list([device(B), map([])])]),
            ),
            (
                3,
                list([
                    list([bytes(1, 16), entry]),
                    list([bytes(2, 16), later_entry]),
                ]),
            ),
            (
                4,
                list([
                    list([bytes(3, 16), list([edit(A, 5)])]),
                    list([bytes(4, 16), list([])]),
                ]),
            ),
            (5, notes),
            (
                16,
                list([
                    list([bytes(2, 1), map([(1, single(24, text("x")))])]),
                    list([bytes(1, 2), map([])]),
                ]),
            ),
            (40, list([])),
        ])
    }

    fn full_contents() -> (Shared, Notes) {
        let single = |tick, value| Field::Single(at(A, tick), value);
        let history = |stamp, value| {
            let seen = Seen::default();
            Field::History(History {
                cleared: Seen::default(),
                versions: [(stamp, Version { value, seen })].into(),
            })
        };
        let items = |items: &[(Value, u64, Value)]| {
            let item = |(key, tick, value): &(Value, u64, Value)| {
                (ItemKey(key.clone()), (at(A, *tick), value.clone()))
            };
            Field::Items(items.iter().map(item).collect())
        };
        let version = |value, list: &[Stamp]| Version {
            value: text(value),
            seen: seen(list),
        };
        let passwords = History {
            cleared: seen(&[at(A, 10)]),
            versions: [
                (at(B, 9), version("one", &[at(A, 10)])),
                (at(A, 17), version("two", &[at(A, 10), at(B, 9)])),
            ]
            .into(),
        };
        let kit = list([text("7K3Q"), uint(1), uint(1000)]);
        let later_item = list([bytes(1, 16), device(B), uint(5)]);
        let laptop = [
            (1, single(6, text("Laptop"))),
            (2, single(7, uint(1000))),
            (3, single(8, uint(1))),
            (4, Field::Mark(list([uint(9), bytes(1, 8), uint(2000)]))),
        ];
        let entry = Entry {
            kind: 2,
            included: seen(&[at(A, 30), at(B, 9)]),
            fields: [
                (1, single(11, text("Mail"))),
                (2, single(12, text("me"))),
                (3, single(13, text("star"))),
                (4, single(14, uint(200))),
                (5, history(at(A, 15), text("notes"))),
                (6, history(at(A, 16), code(20, 1, 6, 30))),
                (7, Field::History(passwords)),
                (8, history(at(A, 18), text("token"))),
                (9, single(19, uint(20_000))),
                (
                    10,
                    items(&[
                        (text("aa.example"), 21, uint(1)),
                        (text("b.example"), 20, uint(0)),
                        (text("bb.example"), 22, Value::Null),
                    ]),
                ),
                (11, single(23, Value::Bool(false))),
            ]
            .into(),
            trash: Some((3000, seen(&[at(A, 29)]))),
        };
        let later_entry = Entry {
            kind: 9,
            included: Seen::default(),
            fields: Record::new(),
            trash: None,
        };
        let shared = Shared {
            settings: [
                (1, single(1, text("Home"))),
                (
                    3,
                    items(&[(bytes(1, 32), 3, kit), (bytes(2, 32), 4, Value::Null)]),
                ),
                (4, items(&[(later_item, 5, Value::Bool(true))])),
                (20, Field::Mark(Value::Null)),
            ]
            .into(),
            devices: [(A.0.to_vec(), laptop.into()), (B.0.to_vec(), Record::new())].into(),
            entries: [(EntryId([1; 16]), entry), (EntryId([2; 16]), later_entry)].into(),
            erased: [
                (EntryId([3; 16]), seen(&[at(A, 5)])),
                (EntryId([4; 16]), Seen::default()),
            ]
            .into(),
            unknown: [
                (
                    16,
                    [
                        (vec![1, 1], Record::new()),
                        (vec![2], [(1, single(24, text("x")))].into()),
                    ]
                    .into(),
                ),
                (40, [].into()),
            ]
            .into(),
        };

        let upload = |sequence, fingerprint, tick| Upload {
            sequence,
            short_fingerprint: [fingerprint; 8],
            tick,
        };
        let known = |sequence, fingerprint, recent| Known {
            sequence,
            short_fingerprint: [fingerprint; 8],
            latest_date: 4000,
            recent,
        };
        let notes = Notes {
            uploads: vec![upload(1, 9, 0), upload(3, 1, 25)],
            known: [
                (
                    B,
                    vec![
                        known(8, 1, vec![]),
                        known(7, 2, vec![upload(5, 4, 1), upload(6, 3, 2)]),
                    ],
                ),
                (C, vec![known(1, 1, vec![])]),
            ]
            .into(),
            last_tick: 30,
            latest_date: 5000,
            moved: Some((1, 6000)),
            uploaded: Some((3, [5; 32])),
            unknown: [(16, text("later")), (17, Value::Null)].into(),
        };
        (shared, notes)
    }

    // Changes to a value. A path has the index in each array, and the key in each
    // map.

    fn at_path<'a>(value: &'a mut Value, path: &[u64]) -> &'a mut Value {
        path.iter().fold(value, |value, step| match value {
            Value::Array(items) => &mut items[usize::try_from(*step).unwrap()],
            Value::Map(pairs) => {
                let pair = pairs.iter_mut().find(|(key, _)| key == step);
                &mut pair.unwrap_or_else(|| panic!("no key {step}")).1
            }
            _ => panic!("nothing in here"),
        })
    }

    /// Replaces the value at this path, or adds it.
    fn set(body: &mut Value, path: &[u64], new: Value) {
        let (last, path) = path.split_last().unwrap();
        match at_path(body, path) {
            Value::Array(items) => {
                let at = usize::try_from(*last).unwrap();
                assert!(at <= items.len(), "{at}");
                items.splice(at..items.len().min(at + 1), [new]);
            }
            Value::Map(pairs) => {
                pairs.retain(|(key, _)| key != last);
                pairs.push((*last, new));
            }
            _ => panic!("nothing in here"),
        }
    }

    fn remove(body: &mut Value, path: &[u64]) {
        let (last, path) = path.split_last().unwrap();
        match at_path(body, path) {
            Value::Array(items) => drop(items.remove(usize::try_from(*last).unwrap())),
            Value::Map(pairs) => {
                let before = pairs.len();
                pairs.retain(|(key, _)| key != last);
                assert_eq!(pairs.len() + 1, before, "no key {last}");
            }
            _ => panic!("nothing in here"),
        }
    }

    fn swap(body: &mut Value, path: &[u64], a: usize, b: usize) {
        let Value::Array(items) = at_path(body, path) else {
            panic!("not an array");
        };
        items.swap(a, b);
    }

    /// The full body with this value at this path.
    fn with(path: &[u64], new: Value) -> Value {
        let mut body = full();
        set(&mut body, path, new);
        body
    }

    fn read(body: &Value, min_reader: u16) -> Result<(Shared, Notes), Error> {
        decode_body(&encode(body).unwrap(), min_reader, OWN)
    }

    /// The body is refused as invalid, whatever the minimum reader version.
    fn assert_invalid(body: &Value, why: &str) {
        for min_reader in [1, 2] {
            let result = read(body, min_reader);
            assert_eq!(result, Err(Error::InvalidContents), "{why}, {min_reader}");
        }
    }

    /// The body is read, and written again as the same bytes.
    fn assert_valid(body: &Value, why: &str) {
        let bytes = encode(body).unwrap();
        for min_reader in [1, 2] {
            let (shared, notes) = decode_body(&bytes, min_reader, OWN)
                .unwrap_or_else(|error| panic!("{why}, {min_reader}: {error}"));
            assert!(
                encode_body(&shared, &notes, OWN) == Ok(bytes.clone()),
                "{why}"
            );
        }
    }

    // Paths in the full body.
    const SETTINGS: u64 = 1;
    const DEVICES: u64 = 2;
    const ENTRIES: u64 = 3;
    const ERASED: u64 = 4;
    const NOTES: u64 = 5;
    /// The first entry, and its record.
    const ENTRY: [u64; 3] = [ENTRIES, 0, 1];
    const FIELDS: [u64; 4] = [ENTRIES, 0, 1, 3];
    /// The record of the first device.
    const LAPTOP: [u64; 3] = [DEVICES, 0, 1];

    fn path(start: &[u64], rest: &[u64]) -> Vec<u64> {
        [start, rest].concat()
    }

    /// The device in the worked example.
    const EXAMPLE: DeviceId = DeviceId([0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8]);

    /// The worked example in section 12 of the format.
    fn example() -> (Shared, Notes) {
        const T: u64 = 1_798_761_600_000 * 65_536;
        let date = || uint(1_798_761_600_000);
        let device = EXAMPLE;
        let single = |after, value| Field::Single(at(device, T + after), value);
        let kit_key = hex("2e768b94f6ada7e26aaa21c17facae794dba168086b9e565414f67229befdf50");
        let kit = (at(device, T + 3), list([text("7K3Q"), uint(1), date()]));
        let secret = Value::Bytes(b"12345678901234567890".to_vec());
        let mut code = History::default();
        let value = list([secret, uint(1), uint(6), uint(30)]);
        code.write(at(device, T + 8), value).unwrap();
        let entry = Entry {
            kind: 1,
            included: seen(&[at(device, T + 8)]),
            fields: [(1, single(7, text("Example"))), (6, Field::History(code))].into(),
            trash: None,
        };
        let id = hex("f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff");
        let laptop = [
            (1, single(4, text("Laptop"))),
            (2, single(5, date())),
            (3, single(6, uint(2))),
        ];
        let shared = Shared {
            settings: [
                (1, single(0, text("Home"))),
                (
                    3,
                    Field::Items([(ItemKey(Value::Bytes(kit_key)), kit)].into()),
                ),
            ]
            .into(),
            devices: [(device.0.to_vec(), laptop.into())].into(),
            entries: [(EntryId(id.try_into().unwrap()), entry)].into(),
            ..Shared::default()
        };
        let notes = Notes {
            last_tick: T + 8,
            latest_date: 1_798_761_600_000,
            ..Notes::default()
        };
        (shared, notes)
    }

    #[test]
    fn worked_example_reads_and_writes_the_same_bytes() {
        let (shared, notes) = example();
        assert_eq!(hex(BODY).len(), 356);
        assert_eq!(**encode_body(&shared, &notes, EXAMPLE).unwrap(), hex(BODY));
        assert_eq!(decode_body(&hex(BODY), 1, EXAMPLE), Ok((shared, notes)));
    }

    #[test]
    fn worked_example_has_the_same_digest() {
        let (shared, _) = example();
        assert_eq!(encode(&body_value(&shared, None)).unwrap().len(), 330);
        assert_eq!(example_slots().to_bytes().len(), 427);
        let digest = hex("ecc38c17dc5666ca3bb5579c16c4dbaccc11d3401fdb0b23796f7f2e439d1b51");
        let found = content_digest(&shared, &example_slots()).unwrap();
        assert_eq!(found[..], digest);
    }

    /// Also: unknown keys of the body and the notes come back as they were.
    #[test]
    fn every_part_reads_and_writes() {
        let bytes = encode(&full()).unwrap();
        let (shared, notes) = full_contents();
        assert_eq!(
            decode_body(&bytes, 1, OWN),
            Ok((shared.clone(), notes.clone()))
        );
        assert_eq!(
            decode_body(&bytes, 2, OWN),
            Ok((shared.clone(), notes.clone()))
        );
        assert!(encode_body(&shared, &notes, OWN) == Ok(bytes));
    }

    #[test]
    fn digest_covers_shared_contents_and_slots_but_not_notes() {
        let by_hand = |body: &Value, slots: &[u8]| -> [u8; 32] {
            let mut body = body.clone();
            remove(&mut body, &[NOTES]);
            let parts = [b"y3p/1/digest", &encode(&body).unwrap()[..], slots].concat();
            Sha256::digest(parts).into()
        };
        let slots = example_slots();
        let digest = |body: &Value| content_digest(&read(body, 1).unwrap().0, &slots);
        let before = digest(&full());
        assert_eq!(before, Ok(by_hand(&full(), &slots.to_bytes())));

        for (path, new) in [
            (vec![NOTES, 1], list([])),
            (vec![NOTES, 3], uint(31)),
            (vec![NOTES, 7], list([uint(4), bytes(6, 32)])),
            (vec![NOTES, 16], text("other")),
        ] {
            assert_eq!(digest(&with(&path, new)), before, "{path:?}");
        }
        for (path, new) in [
            (vec![SETTINGS, 1, 2], text("Work")),
            (vec![DEVICES, 1, 1, 1], single(1, text("PC"))),
            (path(&FIELDS, &[1, 2]), text("Post")),
            (path(&ENTRY, &[4, 0]), uint(3001)),
            (vec![ERASED, 1, 1], list([edit(A, 1)])),
            (vec![16, 1, 0], bytes(3, 2)),
            (vec![41], list([])),
        ] {
            let body = with(&path, new);
            assert_ne!(digest(&body), before, "{path:?}");
            assert_eq!(digest(&body), Ok(by_hand(&body, &slots.to_bytes())));
        }

        let mut others = slots.to_bytes();
        *others.last_mut().unwrap() ^= 1;
        let (shared, _) = full_contents();
        let other_slots = crate::Slots::from_bytes(&others).unwrap();
        let found = content_digest(&shared, &other_slots);
        assert_eq!(found, Ok(by_hand(&full(), &others)));
        assert_ne!(found, before);
    }

    /// A shorter id comes first in the file, but not in the memory of the core.
    #[test]
    fn unknown_ids_of_any_length_are_in_encoded_order() {
        let collection = |ids: &[&[u8]]| {
            let record = |id: &&[u8]| list([Value::Bytes(id.to_vec()), map([])]);
            Value::Array(ids.iter().map(record).collect())
        };
        let long = [0; 300];
        let ids: [&[u8]; 6] = [&[], &[2], &[1, 1], &[1, 2], &[0, 0, 0], &long];
        let body = with(&[16], collection(&ids));
        assert_valid(&body, "ascending");
        let (shared, _) = read(&body, 1).unwrap();
        assert_eq!(shared.unknown[&16].len(), 6);
        let slots = example_slots();
        let mut without_notes = body;
        remove(&mut without_notes, &[NOTES]);
        let hashed = [
            b"y3p/1/digest",
            &encode(&without_notes).unwrap()[..],
            &slots.to_bytes(),
        ]
        .concat();
        let digest = content_digest(&shared, &slots).unwrap();
        assert_eq!(digest[..], Sha256::digest(hashed)[..]);

        for (why, ids) in [
            ("byte order", [&[1, 1][..], &[2]]),
            ("descending", [&[2], &[1]]),
            ("repeat", [&[2], &[2]]),
            ("empty id last", [&[2], &[]]),
        ] {
            assert_invalid(&with(&[16], collection(&ids)), why);
        }
    }

    #[test]
    fn newer_parts_are_left_out_if_the_file_says_so() {
        // A field of a kind that this version does not know.
        let later = |kind| list([uint(kind), text("anything"), Value::Null]);
        let mut body = full();
        for (path, new) in [
            (vec![6], Value::Null),
            (vec![15], text("x")),
            (vec![NOTES, 9], Value::Null),
            (vec![NOTES, 15], text("x")),
            (path(&ENTRY, &[5]), Value::Null),
            (path(&ENTRY, &[u64::MAX]), text("x")),
            (vec![SETTINGS, 21], later(4)),
            (path(&LAPTOP, &[5]), later(u64::MAX)),
            (path(&FIELDS, &[12]), later(4)),
            (vec![16, 1, 1, 3], list([uint(4)])),
        ] {
            let alone = with(&path, new.clone());
            assert_eq!(read(&alone, 2), Ok(full_contents()), "{path:?}");
            assert_eq!(read(&alone, u16::MAX), Ok(full_contents()), "{path:?}");
            let error = if matches!(new, Value::Array(_)) {
                Error::InvalidContents
            } else {
                Error::NeedsNewerVersion
            };
            assert_eq!(read(&alone, 1), Err(error), "{path:?}");
            set(&mut body, &path, new);
        }
        assert_eq!(read(&body, 2), Ok(full_contents()));

        // Known fields too.
        let (mut shared, notes) = full_contents();
        shared.settings.remove(&1);
        shared
            .entries
            .get_mut(&EntryId([1; 16]))
            .unwrap()
            .fields
            .remove(&7);
        let mut body = with(&[SETTINGS, 1], later(4));
        set(&mut body, &path(&FIELDS, &[7]), later(5));
        assert_eq!(read(&body, 1), Err(Error::InvalidContents));
        assert_eq!(read(&body, 2), Ok((shared, notes)));
    }

    #[test]
    fn unknown_fields_only_need_a_good_form() {
        let settings: &[u64] = &[SETTINGS];
        let records = [settings, &LAPTOP, &FIELDS, &[16, 0, 1]];
        for record in records {
            // The settings have no field 2.
            let gap = (record == settings).then_some(2);
            for number in [0, 11, 21, u64::MAX].into_iter().chain(gap) {
                let place = path(record, &[number]);
                for (why, field) in [
                    ("single", single(1, map([(5, Value::Null)]))),
                    ("history", history(1, uint(1))),
                    ("mark", mark(list([]))),
                    ("items", list([uint(3), list([item(uint(1), 1, uint(9))])])),
                ] {
                    assert_valid(&with(&place, field), &format!("{why} at {place:?}"));
                }
                for (why, field) in [
                    ("nothing", list([])),
                    ("no value", list([uint(2)])),
                    ("no stamp", list([uint(0), uint(1)])),
                    ("tick 0", single(0, uint(1))),
                    ("one part more", list([uint(2), uint(1), uint(1)])),
                    ("not a field", uint(1)),
                    ("null", Value::Null),
                    ("text as kind", list([text("4")])),
                ] {
                    assert_invalid(&with(&place, field), &format!("{why} at {place:?}"));
                }
            }
        }
    }

    /// Every stamp in the record of an entry: in a single, a version, an item, and
    /// in unknown fields. Seen and cleared lists do not count.
    #[test]
    fn included_list_covers_every_stamp_in_the_record() {
        let places: [&[u64]; 6] = [
            &[1, 1],
            &[7, 2, 1, 0],
            &[10, 1, 0, 1],
            &[11, 1],
            &[12, 2, 0, 0],
            &[13, 1, 0, 1],
        ];
        let mut body = full();
        set(&mut body, &path(&FIELDS, &[12]), history(1, uint(1)));
        let items = list([uint(3), list([item(uint(1), 1, uint(1))])]);
        set(&mut body, &path(&FIELDS, &[13]), items);
        assert_valid(&body, "more unknown fields");
        for place in places {
            let place = path(&FIELDS, place);
            let mut changed = body.clone();
            set(&mut changed, &place, stamp(A, 30));
            assert_valid(&changed, &format!("the last one, {place:?}"));
            for beyond in [stamp(A, 31), stamp(B, 11), stamp(C, 1)] {
                let mut changed = body.clone();
                set(&mut changed, &place, beyond);
                assert_invalid(&changed, &format!("{place:?}"));
            }
        }
        for (why, place) in [("seen", vec![7, 2, 1, 2]), ("cleared", vec![5, 1])] {
            let place = path(&FIELDS, &place);
            assert_valid(&with(&place, list([edit(C, 99)])), why);
        }
        assert_invalid(&with(&path(&ENTRY, &[2]), list([])), "empty list");
        let trash = list([uint(1), list([edit(A, 99), edit(C, 9)])]);
        assert_valid(&with(&path(&ENTRY, &[4]), trash), "trash list ahead");
    }

    #[test]
    fn histories_hold_no_cleared_version() {
        let cleared = path(&FIELDS, &[7, 1]);
        for (why, edits, valid) in [
            ("none", list([]), true),
            ("just before", list([edit(A, 16), edit(B, 8)]), true),
            ("the last one", list([edit(A, 17)]), false),
            ("a later one", list([edit(A, 18)]), false),
            ("the first one", list([edit(B, 9)]), false),
        ] {
            let body = with(&cleared, edits);
            if valid {
                assert_valid(&body, why);
            } else {
                assert_invalid(&body, why);
            }
        }
        let mut body = full();
        swap(&mut body, &path(&FIELDS, &[7, 2]), 0, 1);
        assert_invalid(&body, "descending versions");
    }

    #[test]
    fn entry_with_an_erased_id_has_something_that_is_not_erased() {
        for (number, ticks, is_erased) in [
            (1, [30, 9], true),
            (1, [29, 9], false),
            (1, [30, 8], false),
            (2, [1, 1], true),
        ] {
            let mut body = with(&[ERASED, 0, 0], bytes(number, 16));
            let seen = list([edit(A, ticks[0]), edit(B, ticks[1])]);
            set(&mut body, &[ERASED, 0, 1], seen);
            if is_erased {
                assert_invalid(&body, "erased");
                set(&mut body, &[ERASED, 0, 0], bytes(0, 16));
                assert_valid(&body, "another id");
            } else {
                assert_valid(&body, "came back");
            }
        }
    }

    /// Whatever is in it, and also in a file that needs a newer version.
    #[test]
    fn notes_5_is_refused() {
        for value in [list([]), list([uint(20_819)]), uint(1), Value::Null] {
            let mut body = with(&[NOTES, 5], value);
            for min_reader in [1, 2, u16::MAX] {
                assert_eq!(read(&body, min_reader), Err(Error::InvalidContents));
            }
            // Refused before a key of a later version.
            set(&mut body, &[NOTES, 9], Value::Null);
            assert_eq!(read(&body, 1), Err(Error::InvalidContents));
        }
    }

    /// In a file of B or C, these notes would name the device itself.
    #[test]
    fn notes_do_not_name_the_device_itself() {
        let bytes = encode(&full()).unwrap();
        let (shared, notes) = decode_body(&bytes, 1, OWN).unwrap();
        for device in [B, C] {
            for min_reader in [1, 2] {
                let read = decode_body(&bytes, min_reader, device);
                assert_eq!(read, Err(Error::InvalidContents));
            }
            let written = encode_body(&shared, &notes, device);
            assert!(written == Err(Error::InvalidContents));
        }
        // Named elsewhere, but not in the notes.
        let contents = (shared.clone(), notes.clone());
        assert_eq!(decode_body(&bytes, 1, A), Ok(contents));
        assert!(encode_body(&shared, &notes, A) == Ok(bytes));
    }

    /// It would write nothing, so the device would be gone after reading.
    #[test]
    fn known_device_without_files_is_not_written() {
        let (shared, mut notes) = full_contents();
        notes.known.insert(A, vec![]);
        let written = encode_body(&shared, &notes, OWN);
        assert!(written == Err(Error::InvalidContents));
    }

    /// Contents that only code can make: nobody would be able to read them.
    #[test]
    fn encode_refuses_what_decode_would() {
        type Change = fn(&mut Shared, &mut Notes);
        fn entry(shared: &mut Shared) -> &mut Entry {
            shared.entries.get_mut(&EntryId([1; 16])).unwrap()
        }
        fn password(shared: &mut Shared) -> &mut History {
            match entry(shared).fields.get_mut(&7).unwrap() {
                Field::History(history) => history,
                _ => panic!("another kind"),
            }
        }
        fn beyond() -> Seen {
            seen(&[at(A, MAX_TICK + 1)])
        }
        fn wrong() -> Field {
            Field::Single(at(A, 0), Value::Null)
        }
        let changes: &[(&str, Change)] = &[
            ("wrong kind in settings", |shared, _| {
                shared.settings.insert(1, Field::Mark(text("x")));
            }),
            ("wrong value in a device", |shared, _| {
                let field = Field::Single(at(A, 1), uint(65_536));
                shared.devices.get_mut(&A.0[..]).unwrap().insert(3, field);
            }),
            ("tick 0 in settings", |shared, _| {
                shared.settings.insert(30, wrong());
            }),
            ("tick 0 in a device", |shared, _| {
                shared
                    .devices
                    .get_mut(&A.0[..])
                    .unwrap()
                    .insert(30, wrong());
            }),
            ("tick 0 in an unknown collection", |shared, _| {
                let collection = shared.unknown.get_mut(&16).unwrap();
                collection.get_mut(&[2][..]).unwrap().insert(30, wrong());
            }),
            ("tick 0 in an entry", |shared, _| {
                entry(shared).fields.insert(30, wrong());
            }),
            ("tick 0 in an item", |shared, _| {
                let item = (ItemKey(text("x")), (at(A, 0), Value::Null));
                entry(shared).fields.insert(30, Field::Items([item].into()));
            }),
            ("tick 2^63 in a single", |shared, _| {
                let field = Field::Single(at(A, MAX_TICK + 1), Value::Null);
                shared.settings.insert(30, field);
            }),
            ("tick 0 in a version", |shared, _| {
                let version = password(shared).versions[&at(B, 9)].clone();
                password(shared).versions.insert(at(C, 0), version);
                entry(shared).included.add(&at(C, 1));
            }),
            ("device id of 9 bytes", |shared, _| {
                shared.devices.insert(vec![0; 9], Record::new());
            }),
            ("wrong value in an entry", |shared, _| {
                let field = Field::Single(at(A, 1), uint(360));
                entry(shared).fields.insert(4, field);
            }),
            ("a stamp that is not included", |shared, _| {
                let field = Field::Single(at(C, 1), text("x"));
                entry(shared).fields.insert(1, field);
            }),
            ("cleared version", |shared, _| {
                password(shared).cleared.add(&at(B, 9));
            }),
            ("tick 2^63 in an included list", |shared, _| {
                entry(shared).included = beyond().join(&seen(&[at(B, 9)]));
            }),
            ("tick 2^63 in a trash list", |shared, _| {
                entry(shared).trash = Some((1, beyond()));
            }),
            ("tick 2^63 in an erased list", |shared, _| {
                shared.erased.insert(EntryId([5; 16]), beyond());
            }),
            ("tick 2^63 in a cleared list", |shared, _| {
                password(shared).cleared = seen(&[at(C, MAX_TICK + 1)]);
            }),
            ("tick 0 in a seen list", |shared, _| {
                let version = password(shared).versions.get_mut(&at(B, 9));
                version.unwrap().seen = seen(&[at(C, 0)]);
            }),
            ("erased entry", |shared, _| {
                let list = shared.entries[&EntryId([1; 16])].included.clone();
                shared.erased.insert(EntryId([1; 16]), list);
            }),
            ("key 6", |shared, _| {
                shared.unknown.insert(6, [].into());
            }),
            ("key 15", |shared, _| {
                shared.unknown.insert(15, [].into());
            }),
            ("key 1 twice", |shared, _| {
                shared.unknown.insert(1, [].into());
            }),
            ("notes key 0", |_, notes| {
                notes.unknown.insert(0, Value::Null);
            }),
            ("notes key 5", |_, notes| {
                notes.unknown.insert(5, list([]));
            }),
            ("notes key 15", |_, notes| {
                notes.unknown.insert(15, Value::Null);
            }),
            ("map key twice", |_, notes| {
                let map = map([(1, Value::Null), (1, Value::Null)]);
                notes.unknown.insert(16, map);
            }),
            ("nesting", |_, notes| {
                let deep = (0..15).fold(Value::Null, |inner, _| list([inner]));
                notes.unknown.insert(16, deep);
            }),
            ("sequence 0", |_, notes| notes.uploads[0].sequence = 0),
            ("descending uploads", |_, notes| notes.uploads.swap(0, 1)),
            ("tick 2^63 of an upload", |_, notes| {
                notes.uploads[0].tick = MAX_TICK + 1;
            }),
            ("1,001 uploads", |_, notes| {
                let upload = |sequence| Upload {
                    sequence,
                    ..notes.uploads[0]
                };
                notes.uploads = (1..=1001).map(upload).collect();
            }),
            ("21 uploads of a known file", |_, notes| {
                let upload = |sequence| Upload {
                    sequence,
                    ..notes.uploads[0]
                };
                let uploads = (1..=21).map(upload).collect();
                notes.known.get_mut(&C).unwrap()[0].recent = uploads;
            }),
            ("upload of a known file with sequence 0", |_, notes| {
                let upload = Upload {
                    sequence: 0,
                    ..notes.uploads[0]
                };
                notes.known.get_mut(&C).unwrap()[0].recent = vec![upload];
            }),
            ("descending known files", |_, notes| {
                notes.known.get_mut(&B).unwrap().swap(0, 1);
            }),
            ("last tick 2^63", |_, notes| notes.last_tick = MAX_TICK + 1),
            ("unknown notice", |_, notes| notes.moved = Some((3, 1))),
            ("upload with sequence 0", |_, notes| {
                notes.uploaded = Some((0, [1; 32]));
            }),
        ];
        for (why, change) in changes {
            let (mut shared, mut notes) = full_contents();
            change(&mut shared, &mut notes);
            let refused = encode_body(&shared, &notes, OWN);
            assert!(refused == Err(Error::InvalidContents), "{why}");
            // It really is what a reader refuses.
            let written = encode(&body_value(&shared, Some(&notes)));
            let read = written.and_then(|bytes| decode_body(&bytes, 1, OWN));
            assert!(read.is_err(), "{why}");
        }
    }

    #[test]
    fn too_many_items_are_refused() {
        fn count(value: &Value) -> usize {
            1 + match value {
                Value::Array(items) => items.iter().map(count).sum(),
                Value::Map(pairs) => pairs.iter().map(|(_, value)| 1 + count(value)).sum(),
                _ => 0,
            }
        }
        let (shared, mut notes) = full_contents();
        // Key 18, the array, and what is in it.
        let left = MAX_BODY_ITEMS - count(&full()) - 2;
        notes
            .unknown
            .insert(18, Value::Array(vec![Value::Null; left]));
        assert!(encode_body(&shared, &notes, OWN).is_ok());
        notes
            .unknown
            .insert(18, Value::Array(vec![Value::Null; left + 1]));
        assert!(encode_body(&shared, &notes, OWN) == Err(Error::TooLarge));
    }

    #[test]
    fn debug_shows_no_contents() {
        let (_, mut notes) = full_contents();
        notes.unknown.insert(18, text("secret"));
        let debug = format!("{notes:?}");
        assert!(debug.contains("Text"), "{debug}");
        assert!(!debug.contains("secret") && !debug.contains("later"));
    }

    /// A vault as people have it: on 3 devices, with 2 older passwords in every
    /// password entry, and full notes.
    fn realistic(codes: u64, passwords: u64) -> (Shared, Notes) {
        let devices = [A, B, C];
        let mut tick = 1_798_761_600_000 * 65_536;
        let mut next = |number: u64| {
            tick += 5_000_000_000;
            at(devices[usize::try_from(number % 3).unwrap()], tick)
        };
        // Different in every entry, and as long as real ones.
        let random = |number: u64, version: u64| {
            let hash = Sha256::digest([number.to_be_bytes(), version.to_be_bytes()].concat());
            <[u8; 32]>::from(hash)
        };
        let mut shared = Shared::default();
        shared
            .settings
            .insert(1, Field::Single(next(0), text("Home")));
        for (number, (id, name)) in (0..).zip(devices.iter().zip(["Laptop", "Phone", "Desktop"])) {
            let record = [
                (1, Field::Single(next(number), text(name))),
                (2, Field::Single(next(number), uint(1_798_761_600_000))),
                (3, Field::Single(next(number), uint(1))),
            ];
            shared.devices.insert(id.0.to_vec(), record.into());
        }
        for number in 0..codes + passwords {
            let is_code = number < codes;
            let name = format!("Example Service {number}");
            let account = format!("first.last+{number}@mail.example");
            let mut fields = Record::from([
                (1, Field::Single(next(number), text(&name))),
                (2, Field::Single(next(number), text(&account))),
            ]);
            let mut history = History::default();
            for version in 0..if is_code { 1 } else { 3 } {
                let random = random(number, version);
                let value = if is_code {
                    list([
                        Value::Bytes(random[..20].to_vec()),
                        uint(1),
                        uint(6),
                        uint(30),
                    ])
                } else {
                    // 20 characters.
                    text(
                        &random[..10]
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<String>(),
                    )
                };
                history.write(next(number + version), value).unwrap();
            }
            fields.insert(if is_code { 6 } else { 7 }, Field::History(history));
            let address = format!("https://login.service-{number}.example");
            let website = (ItemKey(text(&address)), (next(number), uint(1)));
            fields.insert(10, Field::Items([website].into()));
            if number % 10 == 0 {
                let mut notes = History::default();
                let value = text("Recovery codes are in the safe. Ask support to reset.");
                notes.write(next(number), value).unwrap();
                fields.insert(5, Field::History(notes));
            }
            let mut included = Seen::default();
            for field in fields.values() {
                match field {
                    Field::Single(stamp, _) => included.add(stamp),
                    Field::History(history) => {
                        history
                            .versions
                            .keys()
                            .for_each(|stamp| included.add(stamp));
                    }
                    Field::Mark(_) => {}
                    Field::Items(items) => {
                        items.values().for_each(|(stamp, _)| included.add(stamp));
                    }
                }
            }
            let id = random(number, 99)[..16].try_into().unwrap();
            let entry = Entry {
                kind: if is_code { 1 } else { 2 },
                included,
                fields,
                trash: None,
            };
            shared.entries.insert(EntryId(id), entry);
        }
        let last = next(0).tick;
        let upload = |sequence| Upload {
            sequence,
            short_fingerprint: random(sequence, 100)[..8].try_into().unwrap(),
            tick: last - 5_000_000 * (1000 - sequence),
        };
        let known = Known {
            sequence: 1000,
            short_fingerprint: [1; 8],
            latest_date: 1_798_761_600_000,
            recent: (981..=1000).map(upload).collect(),
        };
        let notes = Notes {
            uploads: (1..=1000).map(upload).collect(),
            known: [(B, vec![known.clone()]), (C, vec![known])].into(),
            last_tick: last,
            latest_date: 1_798_761_600_000,
            uploaded: Some((1000, random(0, 101))),
            ..Notes::default()
        };
        (shared, notes)
    }

    #[test]
    fn size_of_1000_entries() {
        let (shared, notes) = realistic(600, 400);
        assert_eq!(shared.entries.len(), 1000);
        let bytes = encode_body(&shared, &notes, OWN).unwrap();
        println!("1,000 entries: {} bytes", bytes.len());
        assert!(bytes.len() < 1_572_864, "{}", bytes.len());
        assert_eq!(decode_body(&bytes, 1, OWN), Ok((shared, notes)));
    }

    // Remembering files (section 7 of merging).

    /// A file with its short fingerprint, and those of the uploads listed with it.
    fn known(sequence: u64, fingerprint: u8, listed: &[u8]) -> Known {
        let uploads = listed.iter().zip(1..);
        Known {
            sequence,
            short_fingerprint: [fingerprint; 8],
            latest_date: 7,
            recent: uploads
                .map(|(fingerprint, sequence)| Upload {
                    sequence,
                    short_fingerprint: [*fingerprint; 8],
                    tick: sequence,
                })
                .collect(),
        }
    }

    /// The short fingerprints of the files that notes have of B.
    fn remembered(notes: &Notes) -> Vec<u8> {
        let files = notes.known.get(&B).into_iter().flatten();
        files.map(|file| file.short_fingerprint[0]).collect()
    }

    /// The example of the spec, with 10, 11 and 12 for f10, f11 and f12, and 111 for
    /// g11.
    #[test]
    fn newer_file_takes_the_place_of_those_it_lists() {
        let mut notes = Notes::default();
        notes.remember(OWN, B, known(11, 11, &[10]));
        notes.remember(OWN, B, known(12, 12, &[10, 11]));
        assert_eq!(remembered(&notes), [12]);
        // C's file brings the record for f11.
        notes.remember(OWN, B, known(11, 11, &[10]));
        assert_eq!(remembered(&notes), [12]);
        // A copy of B, made after file 10.
        notes.remember(OWN, B, known(11, 111, &[10]));
        assert_eq!(remembered(&notes), [12, 111]);

        // Again changes nothing, and only a file that lists them takes their place.
        let before = notes.clone();
        notes.remember(OWN, B, known(12, 12, &[10, 11]));
        notes.remember(OWN, B, known(11, 111, &[10]));
        assert_eq!(notes, before);
        notes.remember(OWN, B, known(99, 13, &[]));
        assert_eq!(remembered(&notes), [12, 13, 111]);
        notes.remember(OWN, B, known(3, 14, &[12, 111]));
        assert_eq!(remembered(&notes), [13, 14]);
    }

    /// The second example of the spec, with 0xbb for b.
    #[test]
    fn backup_is_remembered_beside_the_files() {
        let (backup, file) = (known(0, 0xbb, &[10, 11]), known(11, 11, &[10]));
        for order in [[&backup, &file], [&file, &backup]] {
            let mut notes = Notes::default();
            for known in order {
                notes.remember(OWN, B, known.clone());
            }
            assert_eq!(notes.known[&B], [file.clone(), backup.clone()][..]);
            assert_eq!(notes.newest_known(B), Some(&file));
            for known in [&known(12, 12, &[10, 11, 0xbb]), &backup, &file] {
                notes.remember(OWN, B, known.clone());
                assert_eq!(remembered(&notes), [12]);
            }
        }

        // The backup was also uploaded, as file 12: that replaces its record.
        let mut notes = Notes::default();
        for sequence in [0, 12, 0] {
            notes.remember(OWN, B, known(sequence, 0xbb, &[10, 11]));
            let expected = known(sequence.max(notes.known[&B][0].sequence), 0xbb, &[10, 11]);
            assert_eq!(notes.known[&B], [expected]);
        }
        assert_eq!(notes.known[&B][0].sequence, 12);

        // Among backups the newer one stays.
        for order in [[0xbb, 0xcc], [0xcc, 0xbb]] {
            let mut notes = Notes::default();
            for number in order {
                let listed = if number == 0xcc {
                    &[10, 0xbb][..]
                } else {
                    &[10]
                };
                notes.remember(OWN, B, known(0, number, listed));
            }
            assert_eq!(remembered(&notes), [0xcc]);
            assert_eq!(notes.newest_known(B), None);
        }
    }

    #[test]
    fn files_are_remembered_for_each_other_device() {
        let mut notes = Notes::default();
        notes.remember(OWN, B, known(1, 1, &[]));
        notes.remember(OWN, A, known(2, 2, &[1]));
        notes.remember(OWN, OWN, known(3, 3, &[]));
        let files = [(A, vec![known(2, 2, &[1])]), (B, vec![known(1, 1, &[])])];
        assert_eq!(notes.known, files.into());
    }

    /// All uploads of the file count for what it replaces, but only the last 20 are
    /// kept.
    #[test]
    fn last_20_uploads_of_a_file_are_remembered() {
        let mut notes = Notes::default();
        notes.remember(OWN, B, known(1, 1, &[]));
        let all: Vec<u8> = (1..=22).collect();
        notes.remember(OWN, B, known(23, 23, &all));
        assert_eq!(remembered(&notes), [23]);
        let recent = &notes.known[&B][0].recent;
        assert_eq!(*recent, known(23, 23, &all).recent[2..]);
        notes.remember(OWN, B, known(3, 3, &[1, 2]));
        assert_eq!(remembered(&notes), [23]);
        // An older file that is no longer listed gets a second record.
        notes.remember(OWN, B, known(2, 2, &[1]));
        assert_eq!(remembered(&notes), [2, 23]);
    }
}
