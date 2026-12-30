use std::fmt;

use crate::{Env, Error};

/// Ids are public values, so `Debug` prints them.
macro_rules! id {
    ($(#[$doc:meta])* $name:ident, $len:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub [u8; $len]);

        impl $name {
            /// A new random id.
            pub fn random(env: &mut dyn Env) -> Result<Self, Error> {
                let mut bytes = [0; $len];
                env.fill_random(&mut bytes)?;
                Ok(Self(bytes))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!(stringify!($name), "("))?;
                for byte in self.0 {
                    write!(f, "{byte:02x}")?;
                }
                f.write_str(")")
            }
        }
    };
}

id!(
    /// One vault across all its devices and copies.
    VaultId,
    16
);
id!(
    /// One device in a vault. A device can take a new id.
    DeviceId,
    8
);
id!(
    /// One entry in a vault, even after it is erased.
    EntryId,
    16
);
id!(
    /// Identifies a slot within its type. Zero for password and recovery slots.
    SlotId,
    16
);

#[cfg(test)]
#[allow(clippy::as_conversions)]
mod tests {
    use super::{DeviceId, EntryId, SlotId, VaultId};
    use crate::{Env, Error};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    struct Fixed(Result<u8, Error>);

    impl Env for Fixed {
        fn now_ms(&self) -> u64 {
            0
        }

        fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
            out.fill(self.0?);
            Ok(())
        }
    }

    #[test]
    fn random_ids_take_their_bytes_from_env() {
        let env = &mut Fixed(Ok(7));
        assert_eq!(VaultId::random(env), Ok(VaultId([7; 16])));
        assert_eq!(DeviceId::random(env), Ok(DeviceId([7; 8])));
        assert_eq!(EntryId::random(env), Ok(EntryId([7; 16])));
        assert_eq!(SlotId::random(env), Ok(SlotId([7; 16])));
    }

    #[test]
    fn random_ids_pass_on_the_env_error() {
        let env = &mut Fixed(Err(Error::RandomFailed));
        assert_eq!(VaultId::random(env), Err(Error::RandomFailed));
        assert_eq!(DeviceId::random(env), Err(Error::RandomFailed));
        assert_eq!(EntryId::random(env), Err(Error::RandomFailed));
        assert_eq!(SlotId::random(env), Err(Error::RandomFailed));
    }

    #[test]
    fn id_debug_is_hex() {
        let id = DeviceId([0, 1, 0x0a, 0xff, 0x10, 0x20, 0x80, 0x7f]);
        assert_eq!(format!("{id:?}"), "DeviceId(00010aff1020807f)");
    }
}
