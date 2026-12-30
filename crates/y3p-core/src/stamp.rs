//! Ticks, stamps and lists of seen edits (section 1 of the format, sections 1
//! and 2 of merging).

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::cbor::{Value, bytes, items};
use crate::limits::MAX_TICK;
use crate::{DeviceId, Error};

const TICKS_PER_MS: u64 = 65_536;

/// A place in the order of all changes: a tick, and the device that made it.
/// Compared in that order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stamp {
    pub tick: u64,
    pub device: DeviceId,
}

impl Stamp {
    /// Anything but `[tick, device id]` gives `InvalidContents`.
    pub(crate) fn from_value(value: Value) -> Result<Self, Error> {
        let [tick, device] = items(value)?;
        Self::read(&tick, device)
    }

    pub(crate) fn to_value(self) -> Value {
        Value::Array(vec![Value::Uint(self.tick), self.device_value()])
    }

    /// Whether the tick is one that a reader accepts.
    pub(crate) fn is_valid(&self) -> bool {
        (1..=MAX_TICK).contains(&self.tick)
    }

    /// About when it was made, in milliseconds since 1970. Not exact: a tick can be ahead of
    /// the clock.
    pub(crate) fn date_ms(self) -> u64 {
        self.tick >> 16
    }

    fn device_value(self) -> Value {
        Value::Bytes(self.device.0.to_vec())
    }

    fn read(tick: &Value, device: Value) -> Result<Self, Error> {
        match tick {
            Value::Uint(tick) if (1..=MAX_TICK).contains(tick) => Ok(Self {
                tick: *tick,
                device: DeviceId(bytes(device)?),
            }),
            _ => Err(Error::InvalidContents),
        }
    }
}

/// The tick of the next change: greater than `last`, the greatest tick so far.
/// The clock is in milliseconds, or `None` while it looks wrong.
///
/// `ClockExhausted` if that would be 2^63 or more, and for a clock of 2^47 ms or
/// more, which would give such a tick.
pub fn next_tick(clock_ms: Option<u64>, last: u64) -> Result<u64, Error> {
    let from_clock = clock_ms.map_or(Some(0), |ms| ms.checked_mul(TICKS_PER_MS));
    let after_last = last.checked_add(1);
    from_clock
        .zip(after_last)
        .map(|(from_clock, after_last)| from_clock.max(after_last))
        .filter(|tick| *tick <= MAX_TICK)
        .ok_or(Error::ClockExhausted)
}

/// A list of seen edits: for each device, the tick up to which its edits were
/// seen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen(pub(crate) BTreeMap<DeviceId, u64>);

impl Seen {
    /// Whether the list has an equal or later tick for the stamp's device.
    pub fn covers(&self, stamp: &Stamp) -> bool {
        self.0
            .get(&stamp.device)
            .is_some_and(|tick| *tick >= stamp.tick)
    }

    /// Whether this list covers every stamp in the other one.
    pub fn includes(&self, other: &Self) -> bool {
        other.stamps().all(|stamp| self.covers(&stamp))
    }

    /// The greatest tick for each device in either list.
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        let mut joined = self.clone();
        joined.add_all(other);
        joined
    }

    /// Keeps the greater tick if the device is already in the list.
    pub fn add(&mut self, stamp: &Stamp) {
        let tick = self.0.entry(stamp.device).or_insert(stamp.tick);
        *tick = stamp.tick.max(*tick);
    }

    pub(crate) fn add_all(&mut self, other: &Self) {
        other.stamps().for_each(|stamp| self.add(&stamp));
    }

    /// Whether a reader accepts every tick in it.
    pub(crate) fn is_valid(&self) -> bool {
        self.stamps().all(|stamp| stamp.is_valid())
    }

    /// One for each device, by ascending device id.
    pub(crate) fn stamps(&self) -> impl Iterator<Item = Stamp> {
        self.0.iter().map(|(device, tick)| Stamp {
            tick: *tick,
            device: *device,
        })
    }

    /// The greatest tick in it, or 0.
    pub(crate) fn greatest_tick(&self) -> u64 {
        self.0.values().copied().max().unwrap_or(0)
    }

    /// Compares two lists by their encoded bytes: the shorter one is less.
    pub(crate) fn compare(&self, other: &Self) -> Ordering {
        let lengths = self.0.len().cmp(&other.0.len());
        lengths.then_with(|| self.0.cmp(&other.0))
    }

    /// Anything but `[[device id, tick], ...]` in ascending order gives
    /// `InvalidContents`.
    pub(crate) fn from_value(value: Value) -> Result<Self, Error> {
        let mut list = Self::default();
        for pair in value.into_array().ok_or(Error::InvalidContents)? {
            let [device, tick] = items(pair)?;
            let stamp = Stamp::read(&tick, device)?;
            if list.0.keys().next_back() >= Some(&stamp.device) {
                return Err(Error::InvalidContents);
            }
            list.add(&stamp);
        }
        Ok(list)
    }

    pub(crate) fn to_value(&self) -> Value {
        let pair = |stamp: Stamp| Value::Array(vec![stamp.device_value(), Value::Uint(stamp.tick)]);
        Value::Array(self.stamps().map(pair).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{Seen, Stamp, next_tick};
    use crate::cbor::{Value, decode, encode};
    use crate::testing::{A, B, C, at, hex, seen};
    use crate::{DeviceId, Error};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const HIGHEST: u64 = (1 << 63) - 1;

    fn read<T>(from_value: fn(Value) -> Result<T, Error>, bytes: &str) -> Result<T, Error> {
        from_value(decode(&hex(bytes)).unwrap())
    }

    #[test]
    fn stamps_compare_by_tick_then_device() {
        const FIRST: DeviceId = DeviceId([0; 8]);
        let mut stamps = [at(B, 1), at(A, 3), at(C, 2), at(A, 2), at(FIRST, 2)];
        stamps.sort();
        assert_eq!(
            stamps,
            [at(B, 1), at(FIRST, 2), at(A, 2), at(C, 2), at(A, 3)]
        );
    }

    #[test]
    fn next_tick_follows_the_clock() {
        assert_eq!(next_tick(Some(1000), 0), Ok(65_536_000));
        // The examples of the spec.
        assert_eq!(next_tick(Some(1000), 65_536_007), Ok(65_536_008));
        assert_eq!(next_tick(Some(2000), 65_536_007), Ok(131_072_000));
        // Equal to the last tick, and one more.
        assert_eq!(next_tick(Some(1000), 65_536_000), Ok(65_536_001));
        assert_eq!(next_tick(Some(1000), 65_535_999), Ok(65_536_000));
        // Never 0.
        assert_eq!(next_tick(Some(0), 0), Ok(1));
        assert_eq!(next_tick(None, 0), Ok(1));
        assert_eq!(next_tick(None, 65_536_007), Ok(65_536_008));
    }

    #[test]
    fn ticks_rise_when_a_wrong_clock_is_corrected() {
        let (year_2100, year_2027) = (4_102_444_800_000, 1_798_761_600_000);
        let mut last = 0;
        for clock in [
            Some(year_2100),
            Some(year_2100 + 1),
            None,
            Some(year_2027),
            Some(year_2027 + 5000),
            None,
            Some(0),
        ] {
            let tick = next_tick(clock, last).unwrap();
            assert!(tick > last, "{clock:?}");
            last = tick;
        }
        // The year 2100 still decides.
        assert_eq!(last, (year_2100 + 1) * 65_536 + 5);
    }

    #[test]
    fn ticks_end_at_the_limit() {
        for clock in [None, Some(0), Some(1000)] {
            assert_eq!(next_tick(clock, HIGHEST - 1), Ok(HIGHEST), "{clock:?}");
            for last in [HIGHEST, HIGHEST + 1, u64::MAX] {
                let tick = next_tick(clock, last);
                assert_eq!(tick, Err(Error::ClockExhausted), "{clock:?}, {last}");
            }
        }
        // 2^47 ms, and clocks whose product fits in 64 bits only when cut.
        assert_eq!(next_tick(Some((1 << 47) - 1), 0), Ok(HIGHEST - 65_535));
        for clock in [1 << 47, (1 << 48) - 1, 1 << 48, (1 << 48) + 1, u64::MAX] {
            let tick = next_tick(Some(clock), 0);
            assert_eq!(tick, Err(Error::ClockExhausted), "{clock}");
        }
    }

    /// The example of section 1 of merging.
    #[test]
    fn lists_cover_and_join() {
        let list = seen(&[at(A, 5), at(B, 7)]);
        for (stamp, covered) in [
            (at(A, 4), true),
            (at(A, 5), true),
            (at(A, 6), false),
            (at(B, 7), true),
            (at(B, 8), false),
            (at(C, 1), false),
        ] {
            assert_eq!(list.covers(&stamp), covered, "{stamp:?}");
            assert_eq!(list.includes(&seen(&[stamp])), covered, "{stamp:?}");
        }
        assert!(list.includes(&list));
        assert!(!list.includes(&seen(&[at(A, 1), at(C, 1)])));
        assert!(list.includes(&Seen::default()));
        assert!(Seen::default().includes(&Seen::default()));
        assert!(!Seen::default().covers(&at(A, 1)));

        let other = seen(&[at(A, 6), at(C, 1)]);
        let joined = seen(&[at(A, 6), at(B, 7), at(C, 1)]);
        assert_eq!(list.join(&other), joined);
        assert_eq!(other.join(&list), joined);
    }

    #[test]
    fn adding_keeps_the_greater_tick() {
        let mut list = Seen::default();
        for stamp in [at(A, 5), at(A, 3), at(B, 1), at(B, 2)] {
            list.add(&stamp);
        }
        assert_eq!(list, seen(&[at(A, 5), at(B, 2)]));
    }

    #[test]
    fn stamps_and_lists_read_and_write() {
        let stamp = "82 05 48 a1a1a1a1a1a1a1a1";
        assert_eq!(read(Stamp::from_value, stamp), Ok(at(A, 5)));
        assert_eq!(**encode(&at(A, 5).to_value()).unwrap(), hex(stamp));

        for (bytes, list) in [
            ("80", Seen::default()),
            (
                "82 82 48 a1a1a1a1a1a1a1a1 05 82 48 b1b1b1b1b1b1b1b1 1b 7fffffffffffffff",
                seen(&[at(A, 5), at(B, HIGHEST)]),
            ),
        ] {
            assert_eq!(read(Seen::from_value, bytes), Ok(list.clone()));
            assert_eq!(**encode(&list.to_value()).unwrap(), hex(bytes));
        }
    }

    #[test]
    fn wrong_stamps_and_lists_are_refused() {
        for (why, bytes) in [
            ("tick 0", "82 00 48 a1a1a1a1a1a1a1a1"),
            ("tick 2^63", "82 1b 8000000000000000 48 a1a1a1a1a1a1a1a1"),
            ("other order", "82 48 a1a1a1a1a1a1a1a1 05"),
            ("tick as bytes", "82 41 05 48 a1a1a1a1a1a1a1a1"),
            ("short id", "82 05 47 a1a1a1a1a1a1a1"),
            ("long id", "82 05 49 a1a1a1a1a1a1a1a1a1"),
            ("id as text", "82 05 68 6161616161616161"),
            ("no id", "81 05"),
            ("one item more", "83 05 48 a1a1a1a1a1a1a1a1 05"),
            ("not an array", "05"),
        ] {
            let stamp = read(Stamp::from_value, bytes);
            assert_eq!(stamp, Err(Error::InvalidContents), "{why}");
        }
        for (why, bytes) in [
            ("tick 0", "81 82 48 a1a1a1a1a1a1a1a1 00"),
            ("tick 2^63", "81 82 48 a1a1a1a1a1a1a1a1 1b 8000000000000000"),
            ("a stamp", "81 82 05 48 a1a1a1a1a1a1a1a1"),
            ("short id", "81 82 47 a1a1a1a1a1a1a1 05"),
            ("no tick", "81 81 48 a1a1a1a1a1a1a1a1"),
            ("one item more", "81 83 48 a1a1a1a1a1a1a1a1 05 05"),
            (
                "repeat",
                "82 82 48 a1a1a1a1a1a1a1a1 05 82 48 a1a1a1a1a1a1a1a1 06",
            ),
            (
                "order",
                "82 82 48 b1b1b1b1b1b1b1b1 05 82 48 a1a1a1a1a1a1a1a1 06",
            ),
            ("a map", "a0"),
            ("null", "f6"),
        ] {
            let list = read(Seen::from_value, bytes);
            assert_eq!(list, Err(Error::InvalidContents), "{why}");
        }
    }

    #[test]
    fn lists_compare_by_their_encoded_bytes() {
        let lists = [
            Seen::default(),
            seen(&[at(A, 5)]),
            seen(&[at(A, 24)]),
            seen(&[at(A, 300)]),
            seen(&[at(B, 1)]),
            seen(&[at(A, 1), at(B, 1)]),
            seen(&[at(A, 1), at(C, 1)]),
            seen(&[at(B, 1), at(C, 1)]),
            seen(&[at(A, 1), at(B, 1), at(C, 1)]),
        ];
        for a in &lists {
            for b in &lists {
                let bytes = |list: &Seen| encode(&list.to_value()).unwrap();
                assert_eq!(a.compare(b), bytes(a).cmp(&bytes(b)), "{a:?} and {b:?}");
            }
        }
        assert!(lists.is_sorted_by(|a, b| a.compare(b).is_lt()));
    }
}
