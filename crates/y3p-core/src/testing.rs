//! Helpers for the unit tests.
#![allow(clippy::disallowed_methods)]

use crate::crypto::VaultKey;
use crate::test_tools::example_lock;
use crate::{DeviceId, Env, Error, KeysToWrap, Seen, Slots, Stamp};

// The slots of the worked example in section 12 of the format.
pub const PASSWORD_SLOT: &str = "
    010000000000000000000000000000000001a2ce8bd4000001a1a2a3a4a5a6a7
    a8000000b901606162636465666768696a6b6c6d6e6f70717273747576777879
    7a7b7c7d7e7f808182838485868788898a8b8c8d8e8f90919293949596979899
    9a9b9c9d9e9fa0a1a2a3a4a5a6a70eebe73fc0716de257bd3edf97f425dec9e5
    114aafd27f08531b9d990055f0aad83c66e488997dd11b0d3000737db2b79e6a
    8d53bd66f178739f4becaf34d95fb44382e23f30e602fdf51d6352d733d4944e
    9849b92967dbcc0a732618871e3bf86c39b3ee4dcb28ba48269b145766f4";
pub const RECOVERY_SLOT: &str = "
    020000000000000000000000000000000001a2ce8bd4000002a1a2a3a4a5a6a7
    a8000000a8b0b1b2b3b4b5b6b7b8b9babbbcbdbebfc0c1c2c3c4c5c6c7c8c9ca
    cbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedfe0e1e2e3e4e5e6e76d4fe3
    165f67cb9f88356f451b6666fcab9187bd1d5a4466ced17731bcf32ae3394cc1
    39ed981406233c5ccbed2aa06010d6b2fec925b41e5ff43e9f407d99c185d113
    6b365c88f8ff3fb5e4913fd620e72028655a74dcbbe2d7fec511d2952fd7ca72
    322fbf8bbd298db0bf34b3d2d3";

/// The CBOR of the body in the same example.
pub const BODY: &str = "
    a501a2018300821b01a2ce8bd400000048a1a2a3a4a5a6a7a864486f6d650382
    03818358202e768b94f6ada7e26aaa21c17facae794dba168086b9e565414f67
    229befdf50821b01a2ce8bd400000348a1a2a3a4a5a6a7a88364374b3351011b
    000001a2ce8bd40002818248a1a2a3a4a5a6a7a8a3018300821b01a2ce8bd400
    000448a1a2a3a4a5a6a7a8664c6170746f70028300821b01a2ce8bd400000548
    a1a2a3a4a5a6a7a81b000001a2ce8bd400038300821b01a2ce8bd400000648a1
    a2a3a4a5a6a7a80203818250f0f1f2f3f4f5f6f7f8f9fafbfcfdfeffa3010102
    818248a1a2a3a4a5a6a7a81b01a2ce8bd400000803a2018300821b01a2ce8bd4
    00000748a1a2a3a4a5a6a7a8674578616d706c65068301808183821b01a2ce8b
    d400000848a1a2a3a4a5a6a7a884543132333435363738393031323334353637
    3839300106181e80048005a401800280031b01a2ce8bd4000008041b000001a2
    ce8bd400";

/// Its secret key, which is calculated from its vault key.
pub const SECRET: &str = "c8d83d248ca2ef3f927e81fdb9890780";

/// This vault key with the lock key of the example, for a slot.
pub fn with_lock(vault: &VaultKey) -> KeysToWrap<'_> {
    let lock = Box::leak(Box::new(example_lock()));
    KeysToWrap { vault, lock }
}

pub fn example_slots() -> Slots {
    Slots::from_bytes(&[hex(PASSWORD_SLOT), hex(RECOVERY_SLOT)].concat()).unwrap()
}

// The devices in the examples of merging.
pub const A: DeviceId = DeviceId([0xa1; 8]);
pub const B: DeviceId = DeviceId([0xb1; 8]);
pub const C: DeviceId = DeviceId([0xc1; 8]);
pub const N: DeviceId = DeviceId([0xf1; 8]);

/// The stamp that the spec writes as `A:5`.
pub fn at(device: DeviceId, tick: u64) -> Stamp {
    Stamp { tick, device }
}

/// The list that the spec writes as `{A:5, B:7}`.
pub fn seen(stamps: &[Stamp]) -> Seen {
    let mut list = Seen::default();
    stamps.iter().for_each(|stamp| list.add(stamp));
    list
}

/// Bytes from hex digits. Everything else in the text is skipped.
pub fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u32> = text.chars().filter_map(|c| c.to_digit(16)).collect();
    digits
        .chunks(2)
        .map(|pair| u8::try_from(pair[0] * 16 + pair[1]).unwrap())
        .collect()
}

/// `count` bytes that count upwards.
pub fn up(first: u8, count: u8) -> Vec<u8> {
    (first..=u8::MAX).take(count.into()).collect()
}

/// Gives these bytes in order, then no more.
pub struct Bytes(pub Vec<u8>);

impl Env for Bytes {
    fn now_ms(&self) -> u64 {
        0
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        if self.0.len() < out.len() {
            return Err(Error::RandomFailed);
        }
        let rest = self.0.split_off(out.len());
        out.copy_from_slice(&self.0);
        self.0 = rest;
        Ok(())
    }
}
