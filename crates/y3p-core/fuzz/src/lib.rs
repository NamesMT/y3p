//! What the fuzz targets do with an input. Each function panics if the core does something
//! wrong. What it gives says how far the input got, so that a test can show that the seeds
//! reach the code behind every check.

#![forbid(unsafe_code)]

mod codes;
mod contents;
mod files;
mod rounds;
mod seeds;
mod site_passkey;
mod vectors;
mod world;

pub use codes::{kit, pairing, password};
pub use contents::{body, cbor, merge};
pub use files::{header, open_file};
pub use rounds::round;
pub use seeds::{Seed, seeds};
pub use site_passkey::site_passkey;

use y3p_core::crypto::derive;
use y3p_core::{Env, Error};

/// The time of the worked example in section 12 of the format.
const NOW: u64 = 1_798_761_600_000;

/// A clock that stands still, and random bytes that are the same in every run.
struct Machine {
    /// These come first.
    given: Vec<u8>,
    seed: Vec<u8>,
    fills: u64,
}

impl Machine {
    fn new(seed: &[u8]) -> Self {
        Self {
            given: vec![],
            seed: seed.to_vec(),
            fills: 0,
        }
    }

    /// Gives these bytes first.
    fn giving(given: &[u8]) -> Self {
        Self {
            given: given.to_vec(),
            ..Self::new(&[])
        }
    }
}

impl Env for Machine {
    fn now_ms(&self) -> u64 {
        NOW
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        let given = self.given.len().min(out.len());
        for (to, from) in out.iter_mut().zip(self.given.drain(..given)) {
            *to = from;
        }
        for chunk in out[given..].chunks_mut(32) {
            self.fills += 1;
            let bytes = derive(&[&self.seed], &self.fills.to_be_bytes(), &[]);
            chunk
                .iter_mut()
                .zip(**bytes)
                .for_each(|(to, from)| *to = from);
        }
        Ok(())
    }
}

/// Reads the parts of an input. It never fails: what is not there is zero or empty.
struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn bytes(&mut self, length: usize) -> &'a [u8] {
        let (bytes, rest) = self.0.split_at_checked(length).unwrap_or((self.0, &[]));
        self.0 = rest;
        bytes
    }

    fn number<const N: usize>(&mut self) -> u64 {
        let bytes = self.bytes(N).iter();
        bytes.fold(0, |number, byte| number << 8 | u64::from(*byte))
    }

    fn byte(&mut self) -> u8 {
        self.bytes(1).first().copied().unwrap_or(0)
    }

    /// Bytes after their length in 2 bytes. [`part`] is the reverse.
    fn part(&mut self) -> &'a [u8] {
        let length = self.number::<2>();
        self.bytes(usize::try_from(length).unwrap())
    }
}

fn part(bytes: &[u8]) -> Vec<u8> {
    let length = u16::try_from(bytes.len()).expect("a seed is small");
    [&length.to_be_bytes(), bytes].concat()
}

#[cfg(test)]
mod tests {
    use super::{Input, part};

    #[test]
    fn an_input_can_end_anywhere() {
        let bytes = [&[7][..], &part(b"abc"), &[1, 0], &[0, 9, 1]].concat();
        let mut input = Input(&bytes);
        assert_eq!(input.byte(), 7);
        assert_eq!(input.part(), b"abc");
        assert_eq!(input.number::<2>(), 256);
        assert_eq!(input.part(), [1]);
        assert_eq!((input.byte(), input.number::<8>()), (0, 0));
        assert!(input.part().is_empty());
    }
}
