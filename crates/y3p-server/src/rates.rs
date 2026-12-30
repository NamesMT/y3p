use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::sync::{Mutex, PoisonError};

const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

/// More keys than this are not remembered, so that nobody can fill the memory.
const KEYS: usize = 10_000;

/// Counts what each key did in the last minute, in memory only.
pub(crate) struct Rates<K> {
    limit: usize,
    table: Mutex<Table<K>>,
}

struct Table<K> {
    times: HashMap<K, VecDeque<i64>>,
    order: VecDeque<K>,
}

impl<K: Copy + Eq + Hash> Rates<K> {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            table: Mutex::new(Table {
                times: HashMap::new(),
                order: VecDeque::new(),
            }),
        }
    }

    /// Gives the seconds until the next one is allowed, if there were too many. Counts nothing.
    pub fn check(&self, key: &K, now: i64) -> Result<(), u64> {
        let table = self.table.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(times) = table.times.get(key) else {
            return Ok(());
        };
        let mut recent = times.iter().filter(|time| is_recent(**time, now));
        let first = recent.next().copied();
        if recent.count().saturating_add(1) < self.limit {
            return Ok(());
        }
        first.map_or(Ok(()), |first| Err(seconds_left(first, now)))
    }

    /// Counts one more, or gives the seconds until the next one is allowed.
    pub fn count(&self, key: K, now: i64) -> Result<(), u64> {
        let recent = |time: &i64| is_recent(*time, now);
        let mut table = self.table.lock().unwrap_or_else(PoisonError::into_inner);
        // Admit new clients even under load, but forget only the oldest key, never every limit.
        if !table.times.contains_key(&key) {
            if table.order.len() >= KEYS
                && let Some(old) = table.order.pop_front()
            {
                table.times.remove(&old);
            }
            table.order.push_back(key);
        }
        let times = table.times.entry(key).or_default();
        times.retain(recent);
        if times.len() < self.limit {
            times.push_back(now);
            return Ok(());
        }
        let first = times.front().copied().unwrap_or(now);
        Err(seconds_left(first, now))
    }
}

/// Remembers who was here in the last day, in memory only.
pub(crate) struct Known<K>(Mutex<HashMap<K, i64>>);

impl<K: Eq + Hash> Known<K> {
    pub fn new() -> Self {
        Self(Mutex::default())
    }

    pub fn has(&self, key: &K, now: i64) -> bool {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(key)
            .is_some_and(|time| (0..DAY).contains(&now.saturating_sub(*time)))
    }

    pub fn add(&self, key: K, now: i64) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if all.len() >= KEYS && !all.contains_key(&key) {
            all.clear();
        }
        all.insert(key, now);
    }

    pub fn remove(&self, key: &K) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.remove(key);
    }
}

/// A time after `now` is from before the clock was set back.
fn is_recent(time: i64, now: i64) -> bool {
    (0..MINUTE).contains(&now.saturating_sub(time))
}

fn seconds_left(first: i64, now: i64) -> u64 {
    let left = first.saturating_add(MINUTE).saturating_sub(now);
    u64::try_from(left).unwrap_or(0).div_ceil(1000)
}

#[cfg(test)]
mod tests {
    use super::{KEYS, Rates};

    #[test]
    fn a_minute_has_as_many_as_the_limit() {
        let rates = Rates::new(2);
        assert_eq!(rates.count('a', 1_000), Ok(()));
        assert_eq!(rates.check(&'a', 31_000), Ok(()));
        assert_eq!(rates.count('a', 31_000), Ok(()));
        assert_eq!(rates.check(&'a', 31_001), Err(30));
        assert_eq!(rates.check(&'b', 31_001), Ok(()));
        assert_eq!(rates.count('a', 31_001), Err(30));
        assert_eq!(rates.count('b', 31_001), Ok(()));
        assert_eq!(rates.count('a', 60_999), Err(1));
        assert_eq!(rates.count('a', 61_000), Ok(()));
        assert_eq!(rates.count('a', 61_000), Err(30));
    }

    #[test]
    fn a_clock_that_went_back_blocks_nobody() {
        let rates = Rates::new(1);
        assert_eq!(rates.count('a', 1_000_000), Ok(()));
        assert_eq!(rates.count('a', 5), Ok(()));
    }

    #[test]
    fn the_memory_has_an_end() {
        let rates = Rates::new(1);
        for key in 0..=KEYS {
            assert_eq!(rates.count(key, 0), Ok(()));
        }
        assert_eq!(
            (0..KEYS).filter(|key| rates.check(key, 1).is_err()).count(),
            KEYS - 1
        );
        assert_eq!(rates.count(KEYS, 1), Err(60));
        assert_eq!(rates.count(KEYS + 1, 1), Ok(()));
    }
}
