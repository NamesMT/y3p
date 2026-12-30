use crate::Error;

/// What the core needs from the outside world, supplied by the caller.
pub trait Env {
    /// Milliseconds since 1970, UTC.
    fn now_ms(&self) -> u64;

    /// Fills `out` with bytes from a cryptographically secure source.
    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error>;
}
