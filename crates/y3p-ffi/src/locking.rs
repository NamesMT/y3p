//! When the vaults lock by themselves, and how long the next try has to wait after wrong passwords.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use y3p_client::System;
use y3p_core::{Env, VaultId};

/// When somebody used the app last, by two clocks: the first one stands still while the device sleeps, and the user
/// can change the second one.
#[derive(Clone, Copy)]
struct Moment(Instant, u64);

impl Moment {
    fn now() -> Self {
        Self(Instant::now(), System.now_ms())
    }

    /// The longer one counts, and a clock that went back is taken for a long time.
    fn age(self) -> Duration {
        let now = Self::now();
        let by_clock = now.1.checked_sub(self.1).map(Duration::from_millis);
        let by_clock = by_clock.unwrap_or(Duration::MAX);
        now.0.duration_since(self.0).max(by_clock)
    }
}

static USED: Mutex<Option<Moment>> = Mutex::new(None);

/// Somebody touched the screen, or a fingerprint or password was right.
pub fn touch() {
    *USED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Moment::now());
}

/// As if nobody had used the app for a day.
#[cfg(test)]
pub fn forget_use() {
    *USED.lock().unwrap() = None;
}

/// How long the vaults may stay open if nobody uses them. Nothing once that is over.
pub fn left(after: Duration) -> Option<Duration> {
    let used = *USED.lock().unwrap_or_else(PoisonError::into_inner);
    let left = after.checked_sub(used?.age())?;
    (!left.is_zero()).then_some(left)
}

/// Calls `look` at the time that it gives, and after each [`watch_time`]. It locks also while no screen of ours is
/// there. Android can hold it up, so whoever reads a vault looks at the time too.
pub fn watch_time(look: fn() -> Option<Duration>) {
    static WATCH: OnceLock<Option<Thread>> = OnceLock::new();
    let watch = WATCH.get_or_init(|| {
        let watch = thread::Builder::new().name("lock".to_owned());
        let watch = watch.spawn(move || {
            loop {
                match look() {
                    Some(left) => thread::park_timeout(left),
                    None => thread::park(),
                }
            }
        });
        watch.ok().map(|watch| watch.thread().clone())
    });
    if let Some(watch) = watch {
        watch.unpark();
    }
}

/// How long the next try has to wait after so many wrong ones in a row: as in the extension.
pub fn wait_after(tries: u32) -> Duration {
    let exponent = tries.saturating_sub(4);
    let seconds = if tries < 5 {
        0
    } else {
        2_u64.saturating_pow(exponent).min(30)
    };
    Duration::from_secs(seconds)
}

/// The moment from which each vault can be tried again. Only the number of tries is saved, so that a wrong clock
/// keeps nobody out: a new process waits from its first try.
#[derive(Default)]
pub struct Waits(BTreeMap<VaultId, Instant>);

impl Waits {
    /// Nothing if it can be tried now.
    pub fn left(&mut self, id: VaultId, tries: u32) -> Duration {
        let wait = wait_after(tries);
        if wait.is_zero() {
            return wait;
        }
        let now = Instant::now();
        let end = *self
            .0
            .entry(id)
            .or_insert_with(|| now.checked_add(wait).unwrap_or(now));
        end.saturating_duration_since(now)
    }

    pub fn restart(&mut self, id: VaultId) {
        self.0.remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Moment, USED, left, touch, wait_after};

    #[test]
    fn the_wait_grows_to_30_seconds() {
        let seconds = [0, 4, 5, 6, 7, 8, 9, 200].map(|tries| wait_after(tries).as_secs());
        assert_eq!(seconds, [0, 0, 2, 4, 8, 16, 30, 30]);
    }

    /// One test: both use the same moment.
    #[test]
    fn a_device_that_slept_or_has_another_time_counts_as_unused() {
        let limit = Duration::from_secs(60);
        let set = |moment| *USED.lock().unwrap() = Some(moment);
        touch();
        assert!(left(limit).is_some());
        let Moment(instant, clock) = Moment::now();
        set(Moment(instant, clock.saturating_sub(61_000)));
        assert!(left(limit).is_none());
        set(Moment(instant, clock.saturating_add(60_000)));
        assert!(left(limit).is_none());
        *USED.lock().unwrap() = None;
        assert!(left(limit).is_none());
    }
}
