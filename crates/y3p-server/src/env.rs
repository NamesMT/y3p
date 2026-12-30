use std::time::{SystemTime, UNIX_EPOCH};

use crate::Error;

/// The clock and the random source, so that tests can replace them.
pub trait Env: Send + Sync {
    /// Milliseconds since 1970, UTC.
    fn now(&self) -> i64;

    /// Fills `out` with bytes from a cryptographically secure source.
    fn random(&self, out: &mut [u8]) -> Result<(), Error>;
}

/// Those of the computer.
pub struct System;

impl Env for System {
    #[allow(clippy::disallowed_methods)]
    fn now(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|time| i64::try_from(time.as_millis()).ok())
            .unwrap_or(0)
    }

    fn random(&self, out: &mut [u8]) -> Result<(), Error> {
        getrandom::fill(out).map_err(|_| Error::Unavailable)
    }
}
