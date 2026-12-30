//! One round with files that can be anything ("One round", section 7 of merging).

use std::collections::BTreeSet;

use y3p_core::test_tools::test_snapshot;
use y3p_core::{
    Answer, Answers, ClockReport, DeviceId, Error, Notes, RemovedEntries, Report, Round,
    RoundOutcome, Shared, Slots, StoredFile, ToSave, fingerprint, read_header,
};

use crate::contents::look_at;
use crate::files::{NewFile, reopen};
use crate::world::{Client, DEVICES, VAULT, world};
use crate::{Input, Machine, NOW, part};

const DAY: u64 = 86_400_000;

/// The choices in the first byte of an input.
#[derive(Clone, Copy, Default)]
pub(crate) struct Choices {
    /// A place in the saved vaults of the world.
    pub ours: usize,
    pub knows_list: bool,
    /// The user keeps what the round would remove.
    pub keeps: bool,
    /// The client stops the round, also if it is complete.
    pub stops: bool,
    /// Whether storage says a time, whether that shows a wrong clock, or a jump does.
    pub clock: u8,
    /// The user wants the late files of all removed devices.
    pub merges_removed: bool,
}

impl Choices {
    fn read(byte: u8) -> Self {
        Self {
            ours: usize::from(byte & 3) % 3,
            knows_list: byte & 4 != 0,
            keeps: byte & 8 != 0,
            stops: byte & 16 != 0,
            clock: byte >> 5 & 3,
            merges_removed: byte & 128 != 0,
        }
    }

    pub fn byte(self) -> u8 {
        let ours = u8::try_from(self.ours).unwrap();
        let bits = [self.knows_list, self.keeps, self.stops].map(u8::from);
        let last = u8::from(self.merges_removed);
        ours | bits[0] << 2 | bits[1] << 3 | bits[2] << 4 | self.clock << 5 | last << 7
    }

    fn clock(self) -> ClockReport {
        ClockReport {
            storage_ms: match self.clock {
                1 => Some(NOW),
                2 => Some(NOW + 40 * DAY),
                _ => None,
            },
            jumped_ms: if self.clock == 3 { u64::MAX } else { 0 },
        }
    }
}

// How a file in an input is made, in the byte that also says which device it is of.
/// The bytes are the file. Otherwise they are the contents, which are sealed.
const RAW: u8 = 4;
/// It has the slots from after a changed password.
const NEWER_SLOTS: u8 = 8;
/// Its own slots come before the contents.
const OWN_SLOTS: u8 = 16;
/// It needs a later version.
const NEWER_READER: u8 = 32;
/// Its sequence has 8 bytes.
const LONG_SEQUENCE: u8 = 64;

fn read_file(input: &mut Input<'_>) -> (DeviceId, Vec<u8>) {
    let how = input.byte();
    let device = DEVICES[usize::from(how & 3)];
    let has = |bit| how & bit != 0;
    if has(RAW) {
        return (device, input.part().to_vec());
    }
    let world = world();
    let sequence = if has(LONG_SEQUENCE) {
        input.number::<8>()
    } else {
        input.byte().into()
    };
    let slots = if has(OWN_SLOTS) {
        input.part().to_vec()
    } else if has(NEWER_SLOTS) {
        world.newer_slots.clone()
    } else {
        read_header(&world.saved[0].file).unwrap().slots.to_bytes()
    };
    let file = NewFile {
        min_reader: if has(NEWER_READER) { 2 } else { 1 },
        vault: VAULT,
        device,
        sequence,
        slots: &slots,
    };
    (device, file.seal(input.part()))
}

/// The input that makes the same file, which has a sequence below 256.
pub(crate) fn write_file(device: DeviceId, file: &[u8], body: &[u8]) -> Vec<u8> {
    let number = DEVICES.iter().position(|other| *other == device);
    let number = u8::try_from(number.unwrap()).unwrap();
    let header = read_header(file).unwrap();
    let is_newer = header.slots.to_bytes() == world().newer_slots;
    let how = number | if is_newer { NEWER_SLOTS } else { 0 };
    let sequence = u8::try_from(header.sequence).unwrap();
    [&[how, sequence][..], &part(body)].concat()
}

/// What an input led to. Only for tests of the seeds.
#[derive(Debug, PartialEq)]
pub struct Ended {
    pub outcome: RoundOutcome,
    pub to_save: ToSave,
    /// Whether the round asked before.
    pub asked: bool,
    pub reports: Vec<Report>,
}

type Snapshot = (Shared, Slots, Notes);

/// The choices, a bit for every device in the list of storage, then up to 5 files. Gives
/// how the round ended, or `None` if it has two files of one device.
pub fn round(data: &[u8]) -> Option<Ended> {
    let world = world();
    let mut input = Input(data);
    let choices = Choices::read(input.byte());
    let listed = input.byte();
    let listed = (0..).zip(DEVICES).filter(|(at, _)| listed >> at & 1 == 1);
    let listed: Vec<_> = listed.map(|(_, device)| device).collect();
    let listed = choices.knows_list.then_some(&listed[..]);
    let mut files = vec![];
    while !input.0.is_empty() && files.len() < 5 {
        files.push(read_file(&mut input));
    }
    let files: Vec<_> = files
        .iter()
        .map(|(device, bytes)| StoredFile {
            device: *device,
            bytes,
        })
        .collect();

    let clock = choices.clock();
    let saved = &world.saved[choices.ours];
    let device = read_header(&saved.file).unwrap().device;
    let client = &mut Client::open(saved, device, clock);
    // A new id must not be one that the input has already.
    let env = &mut Machine::new(data);

    let before = test_snapshot(&client.vault);
    let mut answers = Answers::default();
    if choices.merges_removed {
        DEVICES
            .iter()
            .for_each(|device| answers.merge_removed(*device));
    }
    let prepared = client.vault.prepare_round(env, &files, listed, answers);
    assert!(test_snapshot(&client.vault) == before);
    let devices: BTreeSet<_> = files.iter().map(|file| file.device).collect();
    if devices.len() < files.len() {
        assert_eq!(prepared.err(), Some(Error::InvalidValue));
        return None;
    }
    let mut prepared = prepared.unwrap();

    let mut asked = None;
    if let RoundOutcome::Ask(entries) = prepared.outcome() {
        let entries = entries.clone();
        let mut answers = prepared.take_answers().unwrap();
        end(client, &mut prepared, false);
        let answer = if choices.keeps {
            Answer::Keep
        } else {
            Answer::Accept
        };
        answers.add(&entries, answer);
        let again = client.vault.prepare_round(env, &files, listed, answers);
        prepared = again.unwrap();
        assert!(!matches!(prepared.outcome(), RoundOutcome::Ask(_)));
        asked = Some(entries);
    }
    let outcome = prepared.outcome().clone();
    let to_save = end(client, &mut prepared, choices.stops);
    let reports: Vec<_> = prepared.reports().collect();
    let is_late = |report: &Report| matches!(report, Report::RemovedDeviceChanged(_));
    assert!(!choices.merges_removed || !reports.iter().any(is_late));

    let (shared, ..) = test_snapshot(&client.vault);
    look_at(&shared);
    let is_finished = outcome == RoundOutcome::Complete && !choices.stops;
    if let Some(entries) = asked.as_ref().filter(|_| choices.keeps && is_finished) {
        assert!(are_visible(&shared, entries));
    }
    client.save();
    reopen(&client.vault, &client.saved, clock);
    Some(Ended {
        outcome,
        to_save,
        asked: asked.is_some(),
        reports,
    })
}

/// Finishes or stops a round, and saves what it gives.
fn end(client: &mut Client, round: &mut Round, stops: bool) -> ToSave {
    let is_complete = *round.outcome() == RoundOutcome::Complete;
    let is_removed = *round.outcome() == RoundOutcome::Removed;
    let (before, device) = (test_snapshot(&client.vault), client.vault.device());
    let to_save = if stops {
        client.vault.stop_round(round, Some(&client.saved))
    } else {
        client.vault.finish_round(round, Some(&client.saved))
    };
    let to_save = to_save.unwrap();
    assert_eq!(client.vault.is_removed(), is_removed);
    if stops || !is_complete {
        assert_eq!(client.vault.device(), device);
        check_left(client, before, is_removed);
    } else if let ToSave::AsNewDevice { old, new } = to_save {
        assert_eq!((old, new), (device, client.vault.device()));
        assert!(!DEVICES.contains(&new));
    } else {
        assert_eq!(client.vault.device(), device);
    }
    client.save_round(to_save);
    to_save
}

/// "All or nothing": a round that did not get to its end changes only notes 7, and adds the
/// saved file to notes 1. A removal is saved beside the vault, and then nothing else.
fn check_left(client: &Client, before: Snapshot, is_removed: bool) {
    let (shared, slots, mut notes) = test_snapshot(&client.vault);
    if !is_removed {
        notes.uploaded = before.2.uploaded;
        let last = notes.uploads.last().copied();
        if notes.uploads.len() > before.2.uploads.len() {
            notes.uploads.pop();
            let file = fingerprint(&client.saved.file);
            assert!(file.starts_with(&last.unwrap().short_fingerprint));
        }
    }
    assert!((shared, slots, notes) == before);
}

/// Whether all of these are there.
fn are_visible(shared: &Shared, entries: &RemovedEntries) -> bool {
    let is_visible = |id| {
        let entry = shared.entries.get(id);
        entry.is_some_and(|entry| !entry.in_trash())
    };
    entries.keys().all(is_visible)
}
