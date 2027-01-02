//! When a vault is synced. It knows nothing of the system: whoever drives it says what time it is, and
//! gives the random numbers.

use std::collections::BTreeSet;

use y3p_client::{Problem, Stopped};
use y3p_core::DeviceId;

use crate::time::{HOUR, MINUTE};
use crate::{Error, Synced, Wish};

/// For storage that cannot say when something changed.
const LOOK: u64 = MINUTE;
/// For files that could not be downloaded.
const RETRY: u64 = 5 * MINUTE;
const FIRST_WAIT: u64 = 5000;
const LONGEST_WAIT: u64 = 15 * MINUTE;

/// For the line under the name of the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Synced,
    /// All but the files of these devices.
    Partly(BTreeSet<DeviceId>),
    /// An edit is not in the storage yet.
    Waiting,
    /// The storage can't be used now, and this tries again by itself.
    Offline {
        why: Offline,
        next_ms: u64,
    },
    /// Only the user can go on with it, although this tries again after a long time.
    Paused(Pause),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offline {
    /// This device has no network.
    Device,
    /// Nobody answers.
    Unreachable,
    /// The answer does not come.
    Slow,
    Busy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pause {
    Asks,
    Stopped(Stopped),
    Problem(Problem),
}

/// Plans the syncs of one open vault while the app is in front.
///
/// The app waits for [`Timing::due_ms`], calls [`Timing::begin`], then [`Syncing::sync`], and gives its
/// result to [`Timing::end`]. On another thread it calls [`Syncing::changed`] as long as
/// [`Timing::listens`] says so. All times are in milliseconds since 1970.
///
/// [`Syncing::sync`]: crate::Syncing::sync
/// [`Syncing::changed`]: crate::Syncing::changed
#[derive(Clone, Debug)]
pub struct Timing {
    edit_delay_ms: u64,
    /// `None`: nothing is planned.
    due: Option<u64>,
    status: Option<Status>,
    /// The sync that is going on.
    running: Option<Wish>,
    /// An edit or the user wants an upload.
    upload: bool,
    /// Others have already uploaded what this vault still lacks in its own file.
    only_others: bool,
    /// When that is uploaded all the same.
    upload_at: Option<u64>,
    fails: u32,
    /// The storage asked to be left alone until then.
    not_before: u64,
    /// The storage says when something changed, so that nobody has to look.
    hears: bool,
    cursor: Option<String>,
}

impl Timing {
    /// The first sync is due at once. `edit_delay_ms`: how long an edit waits for the next one.
    pub fn new(now: u64, edit_delay_ms: u64) -> Self {
        Self {
            edit_delay_ms,
            due: Some(now),
            status: None,
            running: None,
            upload: false,
            only_others: false,
            upload_at: None,
            fails: 0,
            not_before: 0,
            hears: false,
            cursor: None,
        }
    }

    /// When the next sync is due. `None` while one is going on, or if nothing is planned.
    pub fn due_ms(&self) -> Option<u64> {
        self.due.filter(|_| self.running.is_none())
    }

    /// `None` before the first sync has ended.
    pub fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }

    /// Something was saved here that did not come from the storage.
    pub fn edited(&mut self, now: u64) {
        self.only_others = false;
        self.upload = true;
        // That sync does not work is worth more to know.
        if !matches!(
            self.status,
            Some(Status::Offline { .. } | Status::Paused(_))
        ) {
            self.status = Some(Status::Waiting);
        }
        // Retries keep their distance while the storage does not answer.
        if self.fails == 0 {
            self.plan(now.saturating_add(self.edit_delay_ms));
        }
    }

    /// The device has a network again.
    pub fn reconnected(&mut self, now: u64) {
        if self.fails > 0 {
            self.plan(now.max(self.not_before));
        }
    }

    /// The user wants a sync now.
    pub fn asked(&mut self, now: u64) {
        self.upload = true;
        self.plan(now);
    }

    /// Nobody asks the user about entries any more.
    pub fn answered(&mut self, now: u64) {
        self.plan(now);
    }

    /// Earlier than what is planned, never later.
    fn plan(&mut self, due: u64) {
        self.due = Some(self.due.map_or(due, |before| before.min(due)));
    }

    /// A sync starts now, with this wish.
    pub fn begin(&mut self, now: u64) -> Wish {
        let wish = Wish {
            upload: self.upload || self.upload_at.is_some_and(|at| at <= now),
            only_others: self.only_others,
        };
        self.upload = false;
        // Whoever plans something from now on means the next one.
        self.due = None;
        self.running = Some(wish);
        wish
    }

    /// What came of it, also if the user asked for it in another way, such as with an answer. `random`:
    /// any number, so that not all devices upload at once. `has_network`: what the system says.
    pub fn end(
        &mut self,
        now: u64,
        result: &Result<Synced, Error>,
        has_network: bool,
        random: u64,
    ) {
        let wish = self.running.take().unwrap_or(Wish {
            upload: true,
            only_others: false,
        });
        let wait = match result {
            Ok(Synced::Off) | Err(Error::NotSynced) => return,
            Ok(Synced::Synced {
                is_uploaded,
                is_lost,
                unread,
                ..
            }) => {
                self.fails = 0;
                self.only_others = !is_uploaded;
                if *is_uploaded {
                    self.upload_at = None;
                } else if self.upload_at.is_none() || wish.upload {
                    let later = random.checked_rem(HOUR).unwrap_or_default();
                    self.upload_at = Some(now.saturating_add(later));
                }
                // An edit that was made meanwhile is not in it.
                self.status = Some(if self.upload || *is_lost {
                    Status::Waiting
                } else if unread.is_empty() {
                    Status::Synced
                } else {
                    Status::Partly(unread.clone())
                });
                let retry = if unread.is_empty() { u64::MAX } else { RETRY };
                let left = self.upload_at.map(|at| at.saturating_sub(now));
                self.look().min(retry).min(left.unwrap_or(u64::MAX))
            }
            Ok(Synced::Ask { .. }) => self.pause(Pause::Asks, wish),
            Ok(Synced::Stopped { why, .. }) => self.pause(Pause::Stopped(*why), wish),
            Err(Error::Stopped) => {
                self.upload |= wish.upload;
                FIRST_WAIT
            }
            Err(error) => {
                self.upload |= wish.upload;
                self.failed(now, *error, has_network)
            }
        };
        self.plan(now.saturating_add(wait));
    }

    fn pause(&mut self, why: Pause, wish: Wish) -> u64 {
        self.fails = 0;
        self.upload |= wish.upload;
        self.status = Some(Status::Paused(why));
        LONGEST_WAIT
    }

    fn failed(&mut self, now: u64, error: Error, has_network: bool) -> u64 {
        let wait_ms = match error {
            Error::Storage { wait_ms, .. } => wait_ms,
            _ => 0,
        };
        let longer = FIRST_WAIT.saturating_mul(2_u64.saturating_pow(self.fails));
        let wait = wait_ms.max(longer.min(LONGEST_WAIT));
        self.fails = self.fails.saturating_add(1);
        self.not_before = now.saturating_add(wait_ms);
        let offline = |why| Status::Offline {
            why,
            next_ms: now.saturating_add(wait),
        };
        let status = match error.problem() {
            Some(Problem::Offline | Problem::Slow) if !has_network => offline(Offline::Device),
            Some(Problem::Offline) => offline(Offline::Unreachable),
            Some(Problem::Slow) => offline(Offline::Slow),
            // Once is nothing, if it passes soon.
            Some(Problem::Busy) if self.fails > 1 || wait_ms > MINUTE => offline(Offline::Busy),
            // The vault was locked or changed at the same moment: that says nothing about the storage.
            Some(Problem::Busy | Problem::Conflict) | None => return wait,
            Some(problem) => Status::Paused(Pause::Problem(problem)),
        };
        self.status = Some(status);
        wait
    }

    /// When to look for changes of others. Also if the server says when something changed: once a day,
    /// every file is read again.
    fn look(&self) -> u64 {
        if self.hears { HOUR } else { LOOK }
    }

    /// Whether to ask the storage when something changes, and after which cursor.
    pub fn listens(&self) -> Option<Option<&str>> {
        (self.fails == 0).then_some(self.cursor.as_deref())
    }

    /// What [`Syncing::changed`](crate::Syncing::changed) gave. Gives how many milliseconds to wait
    /// before it is called again: whatever a server answers, it is not asked without a pause. `None`: only
    /// after the next sync.
    pub fn heard(&mut self, now: u64, heard: Result<Option<String>, Error>) -> Option<u64> {
        // Storage that cannot tell, or an error: then only the time counts.
        self.hears = matches!(heard, Ok(Some(_)));
        let pause = match heard {
            Ok(Some(cursor)) => {
                // Also the first one: something can have changed between the last sync and this.
                if self.cursor.as_ref() != Some(&cursor) {
                    self.plan(now);
                }
                self.cursor = Some(cursor);
                Some(1000)
            }
            // Another device has just ended the access of this one: the next sync says so.
            Err(error) if error.is(Problem::Refused) => {
                self.plan(now.saturating_add(FIRST_WAIT));
                None
            }
            _ => None,
        };
        if pause.is_none() && self.running.is_none() {
            self.plan(now.saturating_add(LOOK));
        }
        pause
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use y3p_client::{Problem, Stopped};
    use y3p_core::{DeviceId, RemovedEntries};

    use super::{FIRST_WAIT, LONGEST_WAIT, LOOK, Offline, Pause, RETRY, Status, Timing};
    use crate::time::{HOUR, MINUTE};
    use crate::{Error, Synced};

    const NOW: u64 = 1_000_000_000;
    const DELAY: u64 = 2000;

    fn synced(is_uploaded: bool, unread: &[DeviceId]) -> Result<Synced, Error> {
        Ok(Synced::Synced {
            is_uploaded,
            is_lost: false,
            unread: unread.iter().copied().collect(),
            reports: vec![],
        })
    }

    fn failed(problem: Problem, wait_ms: u64) -> Result<Synced, Error> {
        Err(Error::Storage { problem, wait_ms })
    }

    /// One sync with this result. Gives how long until the next one.
    fn run(timing: &mut Timing, result: &Result<Synced, Error>) -> Option<u64> {
        timing.begin(NOW);
        assert_eq!(timing.due_ms(), None);
        timing.end(NOW, result, true, 7);
        timing.due_ms().map(|due| due.checked_sub(NOW).unwrap())
    }

    #[test]
    fn looks_each_minute_and_after_an_edit() {
        let mut timing = Timing::new(NOW, DELAY);
        assert_eq!(timing.due_ms(), Some(NOW));
        assert!(!timing.begin(NOW).upload);
        timing.end(NOW, &synced(true, &[]), true, 0);
        assert_eq!(timing.due_ms(), Some(NOW + LOOK));
        assert_eq!(timing.status(), Some(&Status::Synced));
        timing.edited(NOW);
        assert_eq!(timing.status(), Some(&Status::Waiting));
        assert_eq!(timing.due_ms(), Some(NOW + DELAY));
        assert!(timing.begin(NOW).upload);
        // Somebody types meanwhile.
        timing.edited(NOW + 10);
        timing.end(NOW + 20, &synced(true, &[]), true, 0);
        assert_eq!(timing.status(), Some(&Status::Waiting));
        assert_eq!(timing.due_ms(), Some(NOW + 10 + DELAY));
        assert!(timing.begin(NOW).upload);
    }

    /// Otherwise all devices would upload whenever one of them does.
    #[test]
    fn what_came_from_others_is_uploaded_within_an_hour() {
        let mut timing = Timing::new(NOW, DELAY);
        timing.begin(NOW);
        timing.end(NOW, &synced(false, &[]), true, HOUR + 30_000);
        assert_eq!(timing.due_ms(), Some(NOW + 30_000));
        let wish = timing.begin(NOW + 20_000);
        assert!(wish.only_others && !wish.upload);
        // It stays at the same time.
        timing.end(NOW + 20_000, &synced(false, &[]), true, 40);
        assert_eq!(timing.due_ms(), Some(NOW + 30_000));
        assert!(timing.begin(NOW + 30_000).upload);
        timing.edited(NOW + 30_000);
        timing.end(NOW + 30_000, &synced(false, &[]), true, 0);
        let wish = timing.begin(NOW + 31_000);
        assert!(wish.only_others && wish.upload);
    }

    #[test]
    fn waits_longer_each_time_that_nobody_answers() {
        let mut timing = Timing::new(NOW, DELAY);
        let offline = failed(Problem::Offline, 0);
        timing.edited(NOW);
        for wait in [1, 2, 4, 8, 16, 32, 64, 128].map(|times| times * FIRST_WAIT) {
            assert_eq!(run(&mut timing, &offline), Some(wait.min(LONGEST_WAIT)));
        }
        let unreachable = Status::Offline {
            why: Offline::Unreachable,
            next_ms: NOW + 128 * FIRST_WAIT,
        };
        assert_eq!(timing.status(), Some(&unreachable));
        for _ in 0..100 {
            run(&mut timing, &offline);
        }
        // An edit hides none of it, and does not make it earlier.
        timing.edited(NOW);
        assert_eq!(timing.due_ms(), Some(NOW + LONGEST_WAIT));
        assert!(matches!(timing.status(), Some(Status::Offline { .. })));
        timing.reconnected(NOW + 5);
        assert_eq!(timing.due_ms(), Some(NOW + 5));
        // The edit was not uploaded yet.
        assert!(timing.begin(NOW).upload);
        timing.end(NOW, &failed(Problem::Slow, 0), false, 0);
        let why = |timing: &Timing| match timing.status() {
            Some(Status::Offline { why, .. }) => Some(*why),
            _ => None,
        };
        assert_eq!(why(&timing), Some(Offline::Device));
        assert_eq!(run(&mut timing, &synced(true, &[])), Some(LOOK));
        // The storage asked for it.
        assert_eq!(
            run(&mut timing, &failed(Problem::Busy, 2 * MINUTE)),
            Some(2 * MINUTE)
        );
        assert_eq!(why(&timing), Some(Offline::Busy));
        timing.reconnected(NOW);
        assert_eq!(timing.due_ms(), Some(NOW + 2 * MINUTE));
    }

    #[test]
    fn says_what_only_the_user_can_change() {
        let asks = Ok(Synced::Ask {
            entries: RemovedEntries::new(),
            too_large: false,
        });
        let stopped = Ok(Synced::Stopped {
            why: Stopped::Moved,
            reports: vec![],
        });
        for (result, why, wait) in [
            (asks, Pause::Asks, LONGEST_WAIT),
            (stopped, Pause::Stopped(Stopped::Moved), LONGEST_WAIT),
            (
                failed(Problem::SignIn, 0),
                Pause::Problem(Problem::SignIn),
                FIRST_WAIT,
            ),
        ] {
            let mut timing = Timing::new(NOW, DELAY);
            timing.asked(NOW);
            assert_eq!(run(&mut timing, &result), Some(wait));
            assert_eq!(timing.status(), Some(&Status::Paused(why)));
            timing.edited(NOW);
            assert_eq!(timing.status(), Some(&Status::Paused(why)));
            timing.answered(NOW);
            assert_eq!(timing.due_ms(), Some(NOW));
            assert!(timing.begin(NOW).upload);
        }
        // A single conflict or busy storage is nothing, and neither is a vault that was locked.
        for error in [
            Error::from(Problem::Busy),
            Error::from(Problem::Conflict),
            Error::Changed,
            Error::Stopped,
        ] {
            let mut timing = Timing::new(NOW, DELAY);
            assert_eq!(run(&mut timing, &Err(error)), Some(FIRST_WAIT));
            assert_eq!(timing.status(), None);
        }
        for off in [Ok(Synced::Off), Err(Error::NotSynced)] {
            assert_eq!(run(&mut Timing::new(NOW, DELAY), &off), None);
        }
    }

    #[test]
    fn tries_files_again_that_could_not_be_read() {
        let mut timing = Timing::new(NOW, DELAY);
        let device = DeviceId([1; 8]);
        timing.begin(NOW);
        timing.heard(NOW, Ok(Some("a".to_owned())));
        timing.end(NOW, &synced(true, &[device]), true, 0);
        assert_eq!(
            timing.status(),
            Some(&Status::Partly(BTreeSet::from([device])))
        );
        timing.begin(NOW);
        timing.end(NOW, &synced(true, &[device]), true, 0);
        assert_eq!(timing.due_ms(), Some(NOW + RETRY));
    }

    #[test]
    fn a_storage_that_says_when_something_changed_is_not_asked_each_minute() {
        let mut timing = Timing::new(NOW, DELAY);
        run(&mut timing, &synced(true, &[]));
        assert_eq!(timing.listens(), Some(None));
        let heard = |cursor: &str| Ok(Some(cursor.to_owned()));
        // Something can have changed before the first answer.
        assert_eq!(timing.heard(NOW, heard("1")), Some(1000));
        assert_eq!(timing.due_ms(), Some(NOW));
        assert_eq!(run(&mut timing, &synced(true, &[])), Some(HOUR));
        assert_eq!(timing.listens(), Some(Some("1")));
        timing.heard(NOW, heard("1"));
        assert_eq!(timing.due_ms(), Some(NOW + HOUR));
        timing.heard(NOW, heard("2"));
        assert_eq!(timing.due_ms(), Some(NOW));
        run(&mut timing, &synced(true, &[]));
        // It can't tell any more.
        assert_eq!(timing.heard(NOW, Err(Problem::Offline.into())), None);
        assert_eq!(timing.due_ms(), Some(NOW + LOOK));
        assert_eq!(timing.heard(NOW, Err(Problem::Refused.into())), None);
        assert_eq!(timing.due_ms(), Some(NOW + FIRST_WAIT));
        run(&mut timing, &failed(Problem::Offline, 0));
        assert_eq!(timing.listens(), None);
    }
}
