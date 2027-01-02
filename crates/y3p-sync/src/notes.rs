//! What sync found out and the user should know, until they dismiss it.

use std::collections::BTreeSet;

use y3p_client::{Note, SyncNotes};
use y3p_core::{DeviceId, Report};

/// The kinds of notes, for the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NoteKind {
    Missing,
    Older,
    Unreadable,
    Newer,
    RemovedChanged,
    Lost,
    Back,
}

impl From<&Note> for NoteKind {
    fn from(note: &Note) -> Self {
        match note {
            Note::Missing(_) => Self::Missing,
            Note::Older(_) => Self::Older,
            Note::Unreadable(_) => Self::Unreadable,
            Note::Newer(_) => Self::Newer,
            Note::RemovedChanged(_) => Self::RemovedChanged,
            Note::Lost => Self::Lost,
            Note::Back(_) => Self::Back,
        }
    }
}

/// Those that each sync says again, as long as they are so, with the device.
fn lasting(note: &Note) -> Option<DeviceId> {
    match note {
        Note::Missing(device)
        | Note::Unreadable(device)
        | Note::Newer(device)
        | Note::RemovedChanged(device) => Some(*device),
        Note::Older(_) | Note::Lost | Note::Back(_) => None,
    }
}

/// What a sync says about the device `own`, in other words.
fn note_of(report: &Report, own: DeviceId) -> Option<Note> {
    match Note::of(report)? {
        // A newer version of itself stops sync, and that is said there.
        Note::Newer(device) if device == own => None,
        Note::Missing(device)
        | Note::Older(device)
        | Note::Unreadable(device)
        | Note::RemovedChanged(device)
            if device == own =>
        {
            Some(Note::Lost)
        }
        note => Some(note),
    }
}

/// `unread`: the devices whose files could not be read, once a sync has read all others.
pub(crate) fn add(
    notes: &mut SyncNotes,
    reports: &[Report],
    unread: Option<&BTreeSet<DeviceId>>,
    own: DeviceId,
) {
    let found: BTreeSet<_> = reports
        .iter()
        .filter_map(|report| note_of(report, own))
        .collect();
    // Only a whole round says that something is over, and nothing about what it could not read. While it
    // could not read a file, it does not say what is missing.
    let is_over = |note: &Note| {
        let (Some(unread), Some(device)) = (unread, lasting(note)) else {
            return false;
        };
        let is_open = if matches!(note, Note::Missing(_)) {
            !unread.is_empty()
        } else {
            unread.contains(&device)
        };
        !is_open && !found.contains(note)
    };
    notes.shown.retain(|note| !is_over(note));
    notes.hidden.retain(|note| !is_over(note));
    let new = found.iter().filter(|note| !notes.hidden.contains(note));
    notes.shown.extend(new);
}

pub(crate) fn dismiss(notes: &mut SyncNotes, kind: NoteKind) {
    let SyncNotes { shown, hidden } = notes;
    let is_gone = |note: &&Note| NoteKind::from(*note) == kind;
    hidden.extend(
        shown
            .iter()
            .filter(is_gone)
            .filter(|note| lasting(note).is_some()),
    );
    shown.retain(|note| !is_gone(&note));
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use y3p_client::{Note, SyncNotes};
    use y3p_core::{DeviceId, EntryId, Report};

    use super::{NoteKind, add, dismiss};

    const OWN: DeviceId = DeviceId([1; 8]);
    const A: DeviceId = DeviceId([2; 8]);
    const B: DeviceId = DeviceId([3; 8]);

    fn shown(notes: &SyncNotes) -> Vec<Note> {
        notes.shown.iter().copied().collect()
    }

    fn whole(notes: &mut SyncNotes, reports: &[Report], unread: &[DeviceId]) {
        let unread: BTreeSet<_> = unread.iter().copied().collect();
        add(notes, reports, Some(&unread), OWN);
    }

    #[test]
    fn what_lasts_stays_only_while_it_lasts_and_the_rest_until_it_is_dismissed() {
        let mut notes = SyncNotes::default();
        let back = EntryId([4; 16]);
        whole(
            &mut notes,
            &[
                Report::Missing(A),
                Report::OlderThanKnown(B),
                Report::EntryCameBack(back),
                Report::RemovedHere,
            ],
            &[],
        );
        let all = [Note::Missing(A), Note::Older(B), Note::Back(back)];
        assert_eq!(shown(&notes), all);
        // A sync that stopped or failed takes nothing back.
        add(&mut notes, &[], None, OWN);
        assert_eq!(shown(&notes), all);
        whole(&mut notes, &[], &[]);
        assert_eq!(shown(&notes), all[1..]);
        dismiss(&mut notes, NoteKind::Older);
        dismiss(&mut notes, NoteKind::Back);
        assert_eq!(notes, SyncNotes::default());
    }

    #[test]
    fn what_was_dismissed_is_said_again_only_after_it_was_over() {
        let mut notes = SyncNotes::default();
        whole(&mut notes, &[Report::Unreadable(A)], &[]);
        dismiss(&mut notes, NoteKind::Unreadable);
        whole(&mut notes, &[Report::Unreadable(A)], &[]);
        assert!(shown(&notes).is_empty());
        // Nobody knows more about it.
        whole(&mut notes, &[], &[A]);
        whole(&mut notes, &[Report::Unreadable(A)], &[]);
        assert!(shown(&notes).is_empty());
        whole(&mut notes, &[], &[]);
        whole(&mut notes, &[Report::Unreadable(A)], &[]);
        assert_eq!(shown(&notes), [Note::Unreadable(A)]);
    }

    #[test]
    fn nothing_is_over_while_a_file_could_not_be_read() {
        let mut notes = SyncNotes::default();
        whole(
            &mut notes,
            &[Report::Missing(A), Report::NotRecognised(A)],
            &[],
        );
        whole(&mut notes, &[], &[B]);
        assert_eq!(shown(&notes), [Note::Missing(A)]);
        whole(&mut notes, &[], &[]);
        assert!(shown(&notes).is_empty());
    }

    #[test]
    fn the_own_file_is_only_lost() {
        let mut notes = SyncNotes::default();
        let reports = [
            Report::Missing(OWN),
            Report::StorageWentBack,
            Report::Unreadable(OWN),
            Report::NeedsNewerVersion(OWN),
        ];
        whole(&mut notes, &reports, &[]);
        assert_eq!(shown(&notes), [Note::Lost]);
    }
}
