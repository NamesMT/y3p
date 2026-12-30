//! For the tests that measure memory. Each of them is alone in its binary: WebAssembly
//! memory never shrinks, so memory that an earlier test used and gave back would hide what
//! this one uses.

#![allow(dead_code, reason = "no test uses everything")]

use y3p_core::{Env, Error};

/// How far the memory of this WebAssembly instance reaches. Only there: a native test
/// still checks the results.
pub fn memory_bytes() -> usize {
    #[cfg(target_arch = "wasm32")]
    return core::arch::wasm32::memory_size::<0>() * 64 * 1024;
    #[cfg(not(target_arch = "wasm32"))]
    0
}

/// Random bytes that are all zero.
pub struct Zeros;

impl Env for Zeros {
    fn now_ms(&self) -> u64 {
        0
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        out.fill(0);
        Ok(())
    }
}

/// Random bytes that never repeat, but anyone can guess.
pub struct Counter(pub u64);

impl Env for Counter {
    fn now_ms(&self) -> u64 {
        1_798_761_600_000
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        self.0 += 1;
        out.iter_mut()
            .zip(self.0.to_le_bytes().into_iter().cycle())
            .for_each(|(to, from)| *to = from);
        Ok(())
    }
}
