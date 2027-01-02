//! The few forms of dates that the services use, in milliseconds since 1970.

pub(crate) const MINUTE: u64 = 60_000;
pub(crate) const HOUR: u64 = 60 * MINUTE;
pub(crate) const DAY: u64 = 24 * HOUR;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// Dates after this are none of ours.
const LAST_YEAR: u64 = 9999;

fn days_in_year(year: u64) -> u64 {
    if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) {
        366
    } else {
        365
    }
}

/// `month` counts from 1.
fn days_in_month(year: u64, month: u64) -> u64 {
    match month {
        2 => days_in_year(year).saturating_sub(337),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn from_parts(date: [u64; 3], time: [u64; 3]) -> Option<u64> {
    let [year, month, day] = date;
    let [hour, minute, second] = time;
    let is_date = (1970..=LAST_YEAR).contains(&year)
        && (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day);
    // 60: a leap second
    if !is_date || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let years: u64 = (1970..year).map(days_in_year).sum();
    let months: u64 = (1..month).map(|month| days_in_month(year, month)).sum();
    let days = years
        .saturating_add(months)
        .saturating_add(day.checked_sub(1)?);
    let parts = [
        days.saturating_mul(DAY),
        hour.saturating_mul(HOUR),
        minute.saturating_mul(MINUTE),
        second.saturating_mul(1000),
    ];
    Some(parts.iter().sum())
}

fn numbers<const N: usize>(text: &str, between: char) -> Option<[u64; N]> {
    let parts = text
        .split(between)
        .map(number)
        .collect::<Option<Vec<_>>>()?;
    parts.try_into().ok()
}

fn number(text: &str) -> Option<u64> {
    let is_plain = (1..=4).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());
    is_plain.then(|| text.parse().ok()).flatten()
}

/// Such as `Sun, 06 Nov 1994 08:49:37 GMT`, the only form that a server may send today.
pub(crate) fn read_http(text: &str) -> Option<u64> {
    let (_, rest) = text.split_once(", ")?;
    let parts: [&str; 5] = rest.split(' ').collect::<Vec<_>>().try_into().ok()?;
    let [day, month, year, time, "GMT"] = parts else {
        return None;
    };
    let month = (1..).zip(MONTHS).find(|(_, name)| *name == month)?.0;
    from_parts([number(year)?, month, number(day)?], numbers(time, ':')?)
}

/// Such as `2026-12-28T10:20:30.123Z`. Parts of a second do not count.
pub(crate) fn read_iso(text: &str) -> Option<u64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let time = time.split_once('.').map_or(time, |(time, _)| time);
    from_parts(numbers(date, '-')?, numbers(time, ':')?)
}

/// As AWS wants it: `20261228T102030Z`.
pub(crate) fn write_basic(ms: u64) -> String {
    let mut days = ms.div_euclid(DAY);
    let (mut year, mut month) = (1970, 1);
    while let Some(rest) = days.checked_sub(days_in_year(year))
        && year < LAST_YEAR
    {
        days = rest;
        year = year.saturating_add(1);
    }
    while let Some(rest) = days.checked_sub(days_in_month(year, month))
        && month < 12
    {
        days = rest;
        month = month.saturating_add(1);
    }
    let day = days.saturating_add(1);
    let of = |unit: u64, most: u64| ms.div_euclid(unit).rem_euclid(most);
    let (hour, minute, second) = (of(HOUR, 24), of(MINUTE, 60), of(1000, 60));
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z")
}

#[cfg(test)]
mod tests {
    use super::{read_http, read_iso, write_basic};

    #[test]
    fn reads_and_writes_the_same_moments() {
        for (ms, http, iso, basic) in [
            (
                0,
                "Thu, 01 Jan 1970 00:00:00 GMT",
                "1970-01-01T00:00:00Z",
                "19700101T000000Z",
            ),
            (
                784_111_777_000,
                "Sun, 06 Nov 1994 08:49:37 GMT",
                "1994-11-06T08:49:37.000Z",
                "19941106T084937Z",
            ),
            (
                1_709_251_199_000,
                "Thu, 29 Feb 2024 23:59:59 GMT",
                "2024-02-29T23:59:59.5Z",
                "20240229T235959Z",
            ),
            (
                4_107_542_400_000,
                "Mon, 01 Mar 2100 00:00:00 GMT",
                "2100-03-01T00:00:00Z",
                "21000301T000000Z",
            ),
        ] {
            assert_eq!(read_http(http), Some(ms));
            assert_eq!(read_iso(iso), Some(ms));
            assert_eq!(write_basic(ms), basic);
        }
    }

    #[test]
    fn takes_no_other_form() {
        for text in [
            "",
            "Sun, 06 Nov 1994 08:49:37 CET",
            "Sun, 6 Foo 1994 08:49:37 GMT",
            "Sun, 31 Nov 1994 08:49:37 GMT",
            "Sun, 06 Nov 1994 24:49:37 GMT",
            "Sun, 06 Nov 99999 08:49:37 GMT",
            "Sun, 06 Nov +994 08:49:37 GMT",
        ] {
            assert_eq!(read_http(text), None, "{text}");
        }
        for text in [
            "2026-13-01T00:00:00Z",
            "2026-02-29T00:00:00Z",
            "2026-02-01T00:00:00+01:00",
            "2026-02-01",
        ] {
            assert_eq!(read_iso(text), None, "{text}");
        }
    }
}
