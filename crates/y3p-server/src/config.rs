use std::time::Duration;

use tokio::sync::Semaphore;

/// The limits of `spec/sync.md`, section 3, which the owner can change.
#[derive(Clone)]
pub struct Limits {
    /// Devices with access, for each vault.
    pub devices: i64,
    /// Unused codes, for each vault.
    pub codes: i64,
    /// Used-up ids, for each vault.
    pub used_up: i64,
    /// Vaults, for each person.
    pub vaults: i64,
    /// Bytes of all files of a person together.
    pub space: i64,
    /// Requests a minute, for each token.
    pub requests: usize,
    /// Tries of `join` a minute, for each network address.
    pub joins: usize,
    /// Waiting requests, for each token.
    pub waiting: usize,
    /// Waiting requests, for each person.
    pub waiting_each: usize,
    /// Waiting requests in all.
    pub waiting_in_all: usize,
    /// How long a request waits for a change.
    pub wait: Duration,
    /// How long a request can go without progress.
    pub idle: Duration,
    /// How long a request can take in all.
    pub request: Duration,
    /// How long the headers of a request can take.
    pub headers: Duration,
    /// Connections at the same time. Others wait until one of these ends.
    pub connections: usize,
    /// Connections at the same time, for each network address that is no proxy.
    pub connections_each: usize,
    /// Files on their way in or out, for each token. Each can be in memory as a whole.
    pub files: usize,
    /// Files on their way, for each person.
    pub files_each: usize,
    /// Files on their way in all.
    pub files_in_all: usize,
    /// Requests a minute with a wrong token, for each network address.
    pub strangers: usize,
    /// Joins and unknown tokens looked for at the same time, for each network address: the
    /// database has one connection for everybody.
    pub asking: usize,
    /// The same in all.
    pub asking_in_all: usize,
}

/// One limit as the owner sees it.
pub(crate) struct Named {
    pub name: &'static str,
    pub about: &'static str,
    /// Less would stop the server or its clients.
    pub least: i64,
    field: fn(&mut Limits) -> Field<'_>,
}

enum Field<'a> {
    Number(&'a mut i64),
    Mebibytes(&'a mut i64),
    Count(&'a mut usize),
    Seconds(&'a mut Duration),
}

/// The largest value of every limit.
pub(crate) const MOST: i64 = 1_000_000;
const MEBIBYTE: i64 = 1024 * 1024;

impl Named {
    pub fn get(&self, limits: &Limits) -> i64 {
        match (self.field)(&mut limits.clone()) {
            Field::Number(field) => *field,
            Field::Mebibytes(field) => field.div_euclid(MEBIBYTE),
            Field::Count(field) => i64::try_from(*field).unwrap_or(MOST),
            Field::Seconds(field) => i64::try_from(field.as_secs()).unwrap_or(MOST),
        }
    }

    pub fn allows(&self, value: i64) -> bool {
        (self.least..=MOST).contains(&value)
    }

    /// Leaves the limit as it is if the value is not allowed.
    pub fn set(&self, limits: &mut Limits, value: i64) {
        if !self.allows(value) {
            return;
        }
        match (self.field)(limits) {
            Field::Number(field) => *field = value,
            Field::Mebibytes(field) => *field = value.saturating_mul(MEBIBYTE),
            Field::Count(field) => *field = usize::try_from(value).unwrap_or(*field),
            Field::Seconds(field) => {
                *field = u64::try_from(value).map_or(*field, Duration::from_secs);
            }
        }
    }
}

macro_rules! named {
    ($($name:literal $kind:ident $field:ident $least:literal $about:literal)*) => {
        &[$(Named {
            name: $name,
            about: $about,
            least: $least,
            field: |limits| Field::$kind(&mut limits.$field),
        }),*]
    };
}

/// All limits of `spec/sync.md`. A waiting request needs 25 seconds, without any progress.
pub(crate) const NAMED: &[Named] = named! {
    "devices" Number devices 1 "devices with access, for each vault"
    "codes" Number codes 1 "unused codes, for each vault"
    "used-ids" Number used_up 1 "used-up device ids, for each vault"
    "vaults" Number vaults 1 "vaults, for each person"
    "space" Mebibytes space 1 "MiB of files, for each person"
    "requests" Count requests 1 "requests a minute, for each token"
    "wrong-tokens" Count strangers 1 "requests a minute with a wrong token, for each address"
    "new-tokens" Count asking 1 "joins and unknown tokens looked for at the same time, for each address"
    "new-tokens-all" Count asking_in_all 1 "the same in all"
    "transfers" Count files 1 "files on their way, for each token"
    "transfers-person" Count files_each 1 "files on their way, for each person"
    "transfers-all" Count files_in_all 1 "files on their way in all, each up to 4 MiB of memory"
    "connections" Count connections_each 1 "connections, for each address that is no proxy"
    "connections-all" Count connections 1 "connections in all"
    "joins" Count joins 1 "tries of a code a minute, for each address"
    "waiting" Count waiting 1 "waiting requests, for each token"
    "waiting-person" Count waiting_each 1 "waiting requests, for each person"
    "waiting-all" Count waiting_in_all 1 "waiting requests in all"
    "time-headers" Seconds headers 1 "seconds for the headers of a request"
    "time-idle" Seconds idle 30 "seconds without progress"
    "time-request" Seconds request 30 "seconds for one request in all"
};

/// More than any limit of time needs, and little enough to be added to every time.
const LONGEST: Duration = Duration::from_secs(24 * 60 * 60);

impl Limits {
    /// The most connections with which the server can work.
    pub(crate) fn connections(&self) -> u32 {
        u32::try_from(self.connections.clamp(1, Semaphore::MAX_PERMITS)).unwrap_or(u32::MAX)
    }

    pub(crate) fn headers(&self) -> Duration {
        self.headers.min(LONGEST)
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            devices: 16,
            codes: 4,
            used_up: 1_000,
            vaults: 8,
            space: 256 * 1024 * 1024,
            requests: 120,
            joins: 10,
            waiting: 2,
            waiting_each: 64,
            waiting_in_all: 256,
            wait: Duration::from_secs(25),
            idle: Duration::from_secs(30),
            request: Duration::from_secs(120),
            headers: Duration::from_secs(10),
            connections: 512,
            connections_each: 64,
            files: 4,
            files_each: 8,
            files_in_all: 32,
            strangers: 60,
            asking: 8,
            asking_in_all: 64,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Limits, MOST, NAMED};

    #[test]
    fn every_name_has_a_limit_of_its_own() {
        let default = Limits::default();
        let mut all = default.clone();
        for (at, named) in NAMED.iter().enumerate() {
            let before = NAMED[at..].iter().map(|one| one.get(&all));
            assert!(before.eq(NAMED[at..].iter().map(|one| one.get(&default))));
            named.set(&mut all, named.least - 1);
            named.set(&mut all, MOST + 1);
            assert_eq!(named.get(&all), named.get(&default), "{}", named.name);
            let new = 31 + i64::try_from(at).unwrap();
            named.set(&mut all, new);
            assert_eq!(named.get(&all), new, "{}", named.name);
        }
        for (at, named) in NAMED.iter().enumerate() {
            assert_eq!(named.get(&all), 31 + i64::try_from(at).unwrap());
        }
    }

    #[test]
    fn no_limit_stops_the_server() {
        let limits = |connections, headers| Limits {
            connections,
            headers,
            ..Limits::default()
        };
        let none = limits(0, Duration::ZERO);
        assert_eq!((none.connections(), none.headers()), (1, Duration::ZERO));
        let all = limits(usize::MAX, Duration::MAX);
        assert!(all.connections() > 1_000_000);
        assert!(
            std::time::Instant::now()
                .checked_add(all.headers())
                .is_some()
        );
    }
}
