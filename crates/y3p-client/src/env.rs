use std::time::{SystemTime, UNIX_EPOCH};

use y3p_core::{Env, Error};

/// The clock and the random source of this device.
#[derive(Clone, Copy, Debug)]
pub struct System;

impl Env for System {
    #[allow(clippy::disallowed_methods)]
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|time| u64::try_from(time.as_millis()).ok())
            .unwrap_or(0)
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        getrandom::fill(out).map_err(|_| Error::RandomFailed)
    }
}
