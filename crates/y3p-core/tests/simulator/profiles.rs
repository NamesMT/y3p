//! What the runs are like. Most profiles are small and stress one thing: few entries that
//! several devices change at the same time find more mistakes than long runs.

/// What can happen in one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    // What the user does in an open vault.
    Edit,
    AddEntry,
    Trash,
    TrashMany,
    Restore,
    Erase,
    ClearHistory,
    ChooseVersion,
    /// Compares with a backup or the old vault of a removed device, and takes some of it.
    BringBack,
    Rename,
    NewKit,
    NewPassword,
    // The extra lock.
    LockEntry,
    UnlockEntry,
    /// Somebody with the vault key writes a file by hand.
    Forge,
    // What a client does.
    Sync,
    /// Without a round before it.
    Upload,
    /// More uploads than a record in the notes can list.
    ManyUploads,
    Save,
    /// Keeps the saved file as an earlier copy on the device.
    KeepCopy,
    Close,
    // Devices.
    Join,
    Remove,
    /// A removed device joins as a new one.
    JoinAgain,
    Copy,
    /// A copy and its original make the same kind of edit at the same time.
    EditOnBothCopies,
    Export,
    /// Without the client: the device does not know this backup.
    CopyFile,
    RestoreBackup,
    /// Remember the state of a disk, or go back to an earlier one.
    Image,
    Lose,
    // The world.
    ChangeClock,
    LateUpload,
    /// Storage loses a file, or damages it for good.
    SpoilFile,
    // Another storage.
    /// Compares with the vault from before fresh keys.
    BringFromOld,
    Move,
    Follow,
    LookAtOld,
    FinishMove,
}

impl Action {
    /// Whether it changes the vault. A device that was removed refuses all of these.
    pub fn is_edit(self) -> bool {
        matches!(
            self,
            Edit | AddEntry
                | Trash
                | TrashMany
                | Restore
                | Erase
                | ClearHistory
                | ChooseVersion
                | BringBack
                | BringFromOld
                | Rename
                | NewKit
                | NewPassword
                | LockEntry
                | UnlockEntry
                | Forge
                | ManyUploads
        )
    }
}

#[derive(Debug)]
pub struct Profile {
    pub name: &'static str,
    pub steps: u32,
    /// The devices at the start, and how many there can be with copies and restored ones.
    pub devices: usize,
    /// How often the first one is copied before anything else happens.
    pub copies: usize,
    pub most_devices: usize,
    pub tabs: usize,
    pub entries: usize,
    /// How often each action happens, compared with the others.
    pub actions: &'static [(Action, u32)],
    // Chances in percent.
    /// That time passes before a step. At the same time, copies use the same ticks.
    pub time: u32,
    /// That others do something between two steps of a client.
    pub pause: u32,
    pub crash: u32,
    pub failed_saves: u32,
    pub failed_uploads: u32,
    /// That a file in storage is not listed, not downloaded, damaged or an old one.
    pub wrong_reads: u32,
    /// That a round leaves out some of the files.
    pub partial_rounds: u32,
    /// That storage obeys the condition of an upload, for the whole run or until a move.
    pub conditions: u32,
    /// Whether weeks can pass between two steps.
    pub long_waits: bool,
    /// What must have happened in many runs. Otherwise the profile tests nothing.
    pub expects: &'static [&'static str],
}

use Action::*;

const BASE: Profile = Profile {
    name: "",
    steps: 60,
    devices: 3,
    copies: 0,
    most_devices: 3,
    tabs: 1,
    entries: 2,
    actions: &[],
    time: 40,
    pause: 5,
    crash: 0,
    failed_saves: 0,
    failed_uploads: 0,
    wrong_reads: 0,
    partial_rounds: 0,
    conditions: 0,
    long_waits: false,
    expects: &[],
};

/// For directed sequences, where nothing happens by chance.
pub static DIRECTED: Profile = Profile {
    name: "directed",
    devices: 2,
    entries: 1,
    ..BASE
};

/// Every edit, by devices that are always right.
pub static EDITS: Profile = Profile {
    name: "edits",
    actions: &[
        (Edit, 30),
        (AddEntry, 2),
        (Trash, 10),
        (Restore, 6),
        (Erase, 9),
        (ClearHistory, 5),
        (ChooseVersion, 5),
        (LockEntry, 6),
        (UnlockEntry, 3),
        (Sync, 45),
    ],
    expects: &["erased entry is back"],
    ..BASE
};

/// Two tabs of each device, which are often closed in the middle of something, and disks
/// that do not always work.
pub static TABS: Profile = Profile {
    name: "tabs",
    devices: 2,
    most_devices: 4,
    tabs: 2,
    pause: 30,
    crash: 3,
    failed_saves: 12,
    failed_uploads: 15,
    actions: &[
        (Edit, 35),
        (Trash, 5),
        (Restore, 3),
        (Erase, 4),
        (LockEntry, 4),
        (UnlockEntry, 2),
        (Save, 5),
        (Close, 8),
        (Sync, 35),
        (Upload, 10),
        (Export, 3),
        (Copy, 1),
        (Remove, 1),
        (JoinAgain, 4),
        (LateUpload, 5),
    ],
    expects: &[
        "stale tab",
        "oldest version removed",
        "save without a reply, or failed",
        "late upload",
    ],
    ..BASE
};

/// Storage that forgets, damages and hides files, and uploads that arrive late.
pub static STORAGE: Profile = Profile {
    name: "storage",
    failed_uploads: 25,
    wrong_reads: 25,
    actions: &[
        (Edit, 30),
        (Trash, 6),
        (Restore, 3),
        (Erase, 5),
        (LockEntry, 3),
        (UnlockEntry, 2),
        (Sync, 45),
        (Upload, 10),
        (LateUpload, 8),
        (SpoilFile, 4),
    ],
    expects: &[
        "wrong answer of storage",
        "late upload",
        "file in storage spoiled",
    ],
    ..BASE
};

/// Copies of a device, and copies of copies, which use the same stamps.
pub static COPIES: Profile = Profile {
    name: "copies",
    steps: 45,
    devices: 2,
    most_devices: 5,
    time: 20,
    pause: 20,
    failed_uploads: 10,
    actions: &[
        (Edit, 25),
        (EditOnBothCopies, 15),
        (AddEntry, 1),
        (Trash, 8),
        (Restore, 3),
        (Erase, 6),
        (ClearHistory, 4),
        (LockEntry, 5),
        (UnlockEntry, 2),
        (Copy, 5),
        (Sync, 35),
        (Upload, 12),
    ],
    expects: &["copy becomes a new device", "two uploads at once"],
    ..BASE
};

/// Backups that are restored elsewhere, also of copies.
pub static BACKUPS: Profile = Profile {
    name: "backups",
    steps: 45,
    devices: 2,
    most_devices: 5,
    time: 20,
    actions: &[
        (Edit, 25),
        (EditOnBothCopies, 16),
        (Trash, 6),
        (Restore, 2),
        (Erase, 5),
        (LockEntry, 5),
        (UnlockEntry, 2),
        (Copy, 3),
        (Export, 8),
        (RestoreBackup, 5),
        (BringBack, 16),
        (Save, 5),
        (Sync, 30),
        (Upload, 6),
    ],
    expects: &[
        "backup restored",
        "value brought back",
        "whole entry brought back",
        "erased or missing entry brought back",
        "losing value of a conflict brought back",
    ],
    ..BASE
};

/// Removed devices, also copies, which join as new ones or never come back, and devices that
/// remove each other.
pub static REMOVALS: Profile = Profile {
    name: "removals",
    steps: 45,
    most_devices: 5,
    time: 25,
    pause: 10,
    failed_uploads: 20,
    actions: &[
        (Edit, 25),
        (EditOnBothCopies, 10),
        (Trash, 7),
        (Erase, 6),
        (LockEntry, 4),
        (UnlockEntry, 2),
        (Copy, 3),
        (Remove, 6),
        (JoinAgain, 8),
        (BringBack, 6),
        (Sync, 35),
        (Upload, 8),
        (LateUpload, 2),
        (Lose, 2),
    ],
    expects: &[
        "device removed",
        "removed device joined",
        "late file of a removed device merged",
        "device lost",
        "whole entry brought back",
    ],
    ..BASE
};

/// A copied device that is removed while both copies have edits with the same stamps, with
/// backups of both. Storage also loses files that the other copy has not read. Most of the
/// losses that section 11 of merging allows are here.
pub static REMOVED_COPIES: Profile = Profile {
    name: "removed_copies",
    steps: 30,
    devices: 2,
    copies: 1,
    most_devices: 5,
    entries: 1,
    time: 15,
    pause: 15,
    failed_uploads: 20,
    actions: &[
        (Edit, 8),
        (EditOnBothCopies, 25),
        (Trash, 4),
        (Restore, 2),
        (Erase, 5),
        (LockEntry, 3),
        (UnlockEntry, 1),
        (Save, 5),
        (Copy, 2),
        (Remove, 8),
        (JoinAgain, 8),
        (Export, 5),
        (RestoreBackup, 5),
        (BringBack, 6),
        (Sync, 30),
        (Upload, 10),
        (LateUpload, 3),
        (SpoilFile, 4),
    ],
    expects: &[
        "device removed",
        "removed device joined",
        "backup restored",
        "file in storage spoiled",
    ],
    ..BASE
};

/// Clocks that are off by hours or months, jump or stand still, on devices of which some
/// learn the time of storage.
///
/// Only unit tests check these rules: a clock that is behind the dates of other devices
/// looks wrong, and which of these dates count if storage tells the time; ticks do not use
/// a clock that looks wrong.
pub static CLOCKS: Profile = Profile {
    name: "clocks",
    long_waits: true,
    time: 70,
    actions: &[
        (Edit, 30),
        (Trash, 10),
        (Restore, 4),
        (Erase, 6),
        (ChangeClock, 10),
        (Close, 10),
        (Export, 2),
        (RestoreBackup, 1),
        (Sync, 35),
    ],
    most_devices: 4,
    expects: &[
        "clock looks wrong",
        "clock months ahead",
        "clock months behind",
    ],
    ..BASE
};

/// Many entries that are removed at once, with a second tab that has to wait, and with
/// removed devices and saves that fail.
pub static LARGE: Profile = Profile {
    name: "large",
    steps: 40,
    devices: 2,
    most_devices: 3,
    tabs: 2,
    entries: 13,
    pause: 25,
    crash: 1,
    failed_saves: 5,
    actions: &[
        (Edit, 15),
        (AddEntry, 5),
        (TrashMany, 8),
        (Restore, 15),
        (Erase, 10),
        (Copy, 1),
        (Remove, 2),
        (JoinAgain, 6),
        (Close, 5),
        (Sync, 45),
    ],
    expects: &[
        "large removal",
        "large removal after a device was removed",
        "removed device joined",
        "save without a reply, or failed",
        "entry kept",
        "round waits for an answer in another tab",
    ],
    ..BASE
};

/// Names, passwords and kits, and new devices that join with them.
pub static SETTINGS: Profile = Profile {
    name: "settings",
    steps: 40,
    devices: 2,
    most_devices: 5,
    actions: &[
        (Edit, 10),
        (Rename, 25),
        (NewKit, 12),
        (NewPassword, 1),
        (LockEntry, 5),
        (KeepCopy, 3),
        (Join, 8),
        (Copy, 1),
        (Remove, 1),
        (JoinAgain, 2),
        (Sync, 35),
    ],
    expects: &[
        "device joined",
        "device joined with a kit",
        "device joined with a pairing code",
    ],
    ..BASE
};

/// Entries with the extra lock, which one device puts on or takes off while others edit them, and
/// everything that can bring an old plain value back: backups, earlier copies and images of disks,
/// and copied devices. Somebody with the vault key also writes files by hand.
pub static LOCKS: Profile = Profile {
    name: "locks",
    steps: 50,
    devices: 3,
    most_devices: 5,
    pause: 10,
    failed_uploads: 10,
    actions: &[
        (Edit, 30),
        (EditOnBothCopies, 3),
        (LockEntry, 14),
        (UnlockEntry, 8),
        (Forge, 3),
        (ChooseVersion, 6),
        (ClearHistory, 2),
        (Trash, 4),
        (Restore, 3),
        (Erase, 3),
        (BringBack, 8),
        (KeepCopy, 5),
        (NewPassword, 3),
        (NewKit, 3),
        (Export, 4),
        (RestoreBackup, 2),
        (Copy, 1),
        (Image, 2),
        (Sync, 35),
        (Upload, 5),
    ],
    expects: &[
        "passkey added",
        "passkey kept to the end",
        "entry locked",
        "partly locked entry locked again",
        "entry locked for nothing",
        "entry partly locked after a merge",
        "entry unlocked for good",
        "entry not unlocked because of a conflict",
        "locked entry edited with the key",
        "refused without the key",
        "sealed version picked without the key",
        "plain version of a locked entry picked",
        "plain version sealed in place",
        "equal values sealed with the same bytes",
        "earlier copy sealed",
        "sealed value stays, although a file has it plain",
        "value brought back into a locked entry",
        "entry locked by bringing it back",
        "lock key from the kit",
        "lock key from an earlier file",
        "new master password",
        "field 16 forged",
        "plain value forged",
        "plain value of a device that had not heard of the lock",
    ],
    ..BASE
};

/// One device id with more uploads than the notes of others can list.
pub static UPLOADS: Profile = Profile {
    name: "uploads",
    steps: 25,
    devices: 2,
    most_devices: 4,
    actions: &[
        (Edit, 20),
        (EditOnBothCopies, 6),
        (Trash, 10),
        (Erase, 10),
        (ManyUploads, 5),
        (Copy, 6),
        (Image, 6),
        (Sync, 35),
    ],
    expects: &["more than 20 uploads", "copy becomes a new device"],
    ..BASE
};

/// The vault moves to another storage, sometimes more than once. Others follow late, and go on
/// in the old one until then. Half of the storages obey conditions. Devices are copied, but
/// none is removed or lost: `two_copies_on_two_storages_are_removed` in `stories` is why.
pub static MOVES: Profile = Profile {
    name: "moves",
    steps: 70,
    most_devices: 5,
    tabs: 2,
    time: 30,
    pause: 15,
    crash: 1,
    failed_saves: 4,
    failed_uploads: 20,
    wrong_reads: 5,
    partial_rounds: 15,
    conditions: 50,
    actions: &[
        (Edit, 30),
        (EditOnBothCopies, 6),
        (Trash, 5),
        (Restore, 2),
        (Erase, 5),
        (LockEntry, 3),
        (UnlockEntry, 1),
        (Save, 3),
        (Close, 4),
        (Copy, 2),
        (Join, 1),
        (Export, 2),
        (RestoreBackup, 1),
        (Sync, 40),
        (Upload, 10),
        (LateUpload, 8),
        (Move, 6),
        (Follow, 6),
        (LookAtOld, 8),
        (FinishMove, 2),
    ],
    expects: &[
        "move to another storage",
        "notice in the old storage",
        "device follows to another storage",
        "device follows after its storage was closed",
        "old storage read",
        "move finished",
        "upload refused by its condition",
        "file left out of a round",
        "copy becomes a new device",
        "late upload",
    ],
    ..BASE
};

/// The same with devices that are removed or lost, and no copies.
pub static MOVES_AND_REMOVALS: Profile = Profile {
    name: "moves_and_removals",
    actions: &[
        (Edit, 35),
        (Trash, 5),
        (Restore, 2),
        (Erase, 5),
        (Save, 3),
        (Close, 4),
        (Remove, 4),
        (JoinAgain, 6),
        (Join, 3),
        (Lose, 1),
        (Sync, 40),
        (Upload, 10),
        (LateUpload, 8),
        (Move, 6),
        (Follow, 6),
        (LookAtOld, 8),
        (FinishMove, 2),
    ],
    expects: &[
        "move to another storage",
        "notice in the old storage",
        "device follows after its storage was closed",
        "move finished",
        "device removed",
        "removed device joined",
        "late file of a removed device merged",
        "device lost",
    ],
    ..MOVES
};

/// Copies of a device on a storage that obeys conditions, and rounds that leave files out. No
/// upload takes the place of one that its client has not seen.
pub static CONDITIONS: Profile = Profile {
    name: "conditions",
    steps: 50,
    devices: 2,
    copies: 1,
    most_devices: 5,
    time: 20,
    pause: 25,
    failed_uploads: 25,
    partial_rounds: 30,
    conditions: 100,
    actions: &[
        (Edit, 20),
        (EditOnBothCopies, 15),
        (Trash, 6),
        (Restore, 3),
        (Erase, 5),
        (ClearHistory, 3),
        (Copy, 3),
        (Sync, 35),
        (Upload, 12),
        (LateUpload, 10),
        (Lose, 1),
    ],
    expects: &[
        "copy becomes a new device",
        "upload refused by its condition",
        "file left out of a round",
        "late upload",
    ],
    ..BASE
};

/// The vault before fresh keys. It stops in the middle of everything, with devices that were
/// removed, copied or restored.
pub static OLD_VAULT: Profile = Profile {
    name: "old_vault",
    steps: 40,
    most_devices: 5,
    actions: &[
        (Edit, 40),
        (EditOnBothCopies, 5),
        (AddEntry, 5),
        (Trash, 8),
        (Restore, 3),
        (Erase, 6),
        (ClearHistory, 3),
        (LockEntry, 8),
        (UnlockEntry, 3),
        (Copy, 2),
        (Remove, 2),
        (Export, 2),
        (RestoreBackup, 1),
        (Sync, 25),
    ],
    ..BASE
};

/// The new vault, with everything of one old one, and devices that bring back what is only in
/// theirs. See `fresh`.
pub static FRESH_KEYS: Profile = Profile {
    name: "fresh_keys",
    steps: 40,
    pause: 10,
    failed_uploads: 10,
    actions: &[
        (Edit, 20),
        (AddEntry, 2),
        (Trash, 6),
        (Restore, 3),
        (Erase, 5),
        (ClearHistory, 3),
        (ChooseVersion, 3),
        (LockEntry, 4),
        (UnlockEntry, 2),
        (BringFromOld, 15),
        (Close, 5),
        (Sync, 35),
    ],
    expects: &[
        "locked entry copied to a new vault",
        "everything brought back from an old vault",
        "entry copied into the trash",
        "whole entry brought back",
        "value brought back",
        "erased or missing entry brought back",
        "losing value of a conflict brought back",
    ],
    ..BASE
};

/// Everything together, for longer and with more entries.
pub static EVERYTHING: Profile = Profile {
    name: "everything",
    steps: 90,
    devices: 3,
    most_devices: 6,
    tabs: 2,
    entries: 4,
    pause: 10,
    crash: 1,
    failed_saves: 4,
    failed_uploads: 8,
    wrong_reads: 5,
    long_waits: true,
    actions: &[
        (Edit, 100),
        (EditOnBothCopies, 8),
        (AddEntry, 6),
        (Trash, 24),
        (TrashMany, 2),
        (Restore, 12),
        (Erase, 16),
        (ClearHistory, 8),
        (ChooseVersion, 8),
        (BringBack, 8),
        (Rename, 8),
        (NewKit, 2),
        (NewPassword, 2),
        (LockEntry, 12),
        (UnlockEntry, 5),
        (KeepCopy, 3),
        (Sync, 150),
        (Upload, 20),
        (ManyUploads, 1),
        (Save, 6),
        (Close, 20),
        (Join, 4),
        (Remove, 5),
        (JoinAgain, 8),
        (Copy, 4),
        (Export, 6),
        (CopyFile, 1),
        (RestoreBackup, 3),
        (Image, 2),
        (Lose, 1),
        (ChangeClock, 5),
        (LateUpload, 6),
    ],
    expects: &[
        "passkey added",
        "passkey kept to the end",
        "copy becomes a new device",
        "device removed",
        "backup restored",
    ],
    ..BASE
};
