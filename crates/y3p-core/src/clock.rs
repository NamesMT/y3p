//! Whether the clock looks right (section 2 of merging).

/// 24 hours in milliseconds.
const DAY_MS: u64 = 86_400_000;

/// Whether the clock can be used for ticks. While it looks wrong, the client warns
/// the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockCheck {
    Fine,
    Wrong,
}

/// What the client knows about its clock. The default is a client that knows
/// nothing: no storage time, and no other clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClockReport {
    /// The time of the storage now, in milliseconds since 1970, if it is known. Only if
    /// another computer gave it for this check, for example in the reply of a server:
    /// never the time of a file in a local or synced folder.
    pub storage_ms: Option<u64>,
    /// How far the clock is from its value at the last check that found it right,
    /// plus the time that really passed since, in either direction. That time comes
    /// from a monotonic clock that also counts sleep. 0 without one, and before the
    /// first such check.
    ///
    /// Not from the last check of any kind: after a jump, the next report would say
    /// that all is well.
    pub jumped_ms: u64,
}

/// Section 2 of merging, "Does the clock look wrong?". `others` are the latest
/// dates of the known files of other devices. A difference of exactly 24 hours is
/// still right.
pub fn check_clock(now_ms: u64, others: &[u64], report: ClockReport) -> ClockCheck {
    let ClockReport {
        storage_ms,
        jumped_ms,
    } = report;
    // One device far in the future must not make every other clock look wrong.
    let last_counted = storage_ms.map_or(u64::MAX, |storage| storage.saturating_add(DAY_MS));
    let mut others = others.iter().filter(|date| **date <= last_counted);
    let wrong = storage_ms.is_some_and(|storage| storage.abs_diff(now_ms) > DAY_MS)
        || jumped_ms > DAY_MS
        || others.any(|date| date.saturating_sub(now_ms) > DAY_MS);
    if wrong {
        ClockCheck::Wrong
    } else {
        ClockCheck::Fine
    }
}

#[cfg(test)]
mod tests {
    use super::{ClockCheck, ClockReport, check_clock};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    /// 24 hours, and a time on some day.
    const DAY: u64 = 86_400_000;
    const NOW: u64 = 20_819 * DAY + 5;

    fn check(now: u64, others: &[u64], storage_ms: Option<u64>, jumped_ms: u64) -> bool {
        let report = ClockReport {
            storage_ms,
            jumped_ms,
        };
        check_clock(now, others, report) == ClockCheck::Fine
    }

    #[test]
    fn clock_is_compared_with_storage_time() {
        for (storage, fine) in [
            (NOW, true),
            (NOW - DAY, true),
            (NOW - DAY - 1, false),
            (NOW + DAY, true),
            (NOW + DAY + 1, false),
            (0, false),
            (u64::MAX, false),
        ] {
            assert_eq!(check(NOW, &[], Some(storage), 0), fine, "{storage}");
        }
        assert!(check(NOW, &[], None, 0));
    }

    #[test]
    fn clock_must_not_jump() {
        assert!(check(NOW, &[], None, DAY));
        assert!(!check(NOW, &[], None, DAY + 1));
        assert!(!check(NOW, &[NOW], Some(NOW), u64::MAX));
    }

    #[test]
    fn clock_is_not_far_behind_other_devices() {
        assert!(check(NOW, &[NOW + DAY], None, 0));
        assert!(!check(NOW, &[NOW + DAY + 1], None, 0));
        assert!(!check(NOW, &[0, NOW + DAY + 1, NOW], None, 0));
        assert!(!check(0, &[u64::MAX], None, 0));
        // Ahead of them is normal: they were offline.
        assert!(check(NOW, &[0], None, 0));
    }

    /// Otherwise one device far in the future would make every clock look wrong.
    #[test]
    fn dates_far_ahead_of_storage_time_do_not_count() {
        let storage = NOW + 1000;
        assert!(check(NOW, &[storage + DAY + 1], Some(storage), 0));
        assert!(check(NOW, &[u64::MAX], Some(storage), 0));
        // Another date within 24 hours of it still counts.
        assert!(!check(NOW, &[u64::MAX, storage + DAY], Some(storage), 0));
        assert!(!check(NOW, &[NOW + DAY + 1], Some(storage), 0));
        // Storage time at the end of the range.
        let end = u64::MAX;
        assert!(check(end - DAY, &[end], Some(end), 0));
        assert!(!check(end - DAY - 1, &[end], Some(end - DAY), 0));
    }
}
