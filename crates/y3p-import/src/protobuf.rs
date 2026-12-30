//! The part of protobuf that an export needs: the fields of a message, one after the other.

use crate::Error;

const MAX_DEPTH: u32 = 16;

/// A message that is being read.
pub(crate) struct Message<'a>(pub(crate) &'a [u8]);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    /// A fixed number or a group, which no export uses.
    Skipped,
}

impl<'a> Message<'a> {
    /// The number and value of the next field, or `None` at the end.
    pub(crate) fn next_field(&mut self) -> Result<Option<(u32, Value<'a>)>, Error> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let (number, wire_type) = self.tag()?;
        let value = self.value(number, wire_type, MAX_DEPTH)?;
        Ok(Some((number, value)))
    }

    /// The number and the wire type of a field.
    fn tag(&mut self) -> Result<(u32, u32), Error> {
        let tag = u32::try_from(self.number()?).map_err(|_| Error::Damaged)?;
        match (tag >> 3, tag & 7) {
            (0, _) => Err(Error::Damaged),
            both => Ok(both),
        }
    }

    /// `depth` is how many groups may still begin inside each other.
    fn value(&mut self, field: u32, wire_type: u32, depth: u32) -> Result<Value<'a>, Error> {
        match wire_type {
            0 => return self.number().map(Value::Number),
            1 => self.take(8)?,
            2 => {
                let length = usize::try_from(self.number()?).map_err(|_| Error::Damaged)?;
                return self.take(length).map(Value::Bytes);
            }
            3 => {
                let depth = depth.checked_sub(1).ok_or(Error::Damaged)?;
                loop {
                    match self.tag()? {
                        (inner, 4) if inner == field => break,
                        (inner, wire_type) => self.value(inner, wire_type, depth)?,
                    };
                }
                return Ok(Value::Skipped);
            }
            5 => self.take(4)?,
            _ => return Err(Error::Damaged),
        };
        Ok(Value::Skipped)
    }

    /// A number of 1 to 10 bytes with 7 bits each, the lowest first.
    fn number(&mut self) -> Result<u64, Error> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let [byte] = self.take(1)? else {
                return Err(Error::Damaged);
            };
            let bits = u64::from(byte & 127);
            let moved = bits.checked_shl(shift).unwrap_or(0);
            // The tenth byte has room for one bit.
            if moved.checked_shr(shift) != Some(bits) {
                return Err(Error::Damaged);
            }
            number |= moved;
            if *byte < 128 {
                return Ok(number);
            }
        }
        Err(Error::Damaged)
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Error> {
        let (taken, rest) = self.0.split_at_checked(length).ok_or(Error::Damaged)?;
        self.0 = rest;
        Ok(taken)
    }
}

#[cfg(test)]
mod tests {
    use super::{Message, Value};
    use crate::Error;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn read(bytes: &[u8]) -> Result<Vec<(u32, Value<'_>)>, Error> {
        let mut message = Message(bytes);
        let mut fields = Vec::new();
        while let Some(field) = message.next_field()? {
            fields.push(field);
        }
        Ok(fields)
    }

    #[test]
    fn fields_of_every_wire_type() {
        let bytes = [
            &[0x08, 0x96, 0x01][..],                        // 1: 150
            &[0x11, 1, 2, 3, 4, 5, 6, 7, 8],                // 2: 64 bits
            &[0x1a, 3, b'a', b'b', b'c'],                   // 3: bytes
            &[0x23, 0x08, 1, 0x2b, 0x2c, 0x12, 1, 9, 0x24], // 4: a group with a group in it
            &[0x35, 1, 2, 3, 4],                            // 6: 32 bits
            &[0x1a, 0],                                     // 3: no bytes
            &[0xf8, 0xff, 0xff, 0xff, 0x0f, 0],             // the highest field number
        ]
        .concat();
        assert_eq!(
            read(&bytes).unwrap(),
            [
                (1, Value::Number(150)),
                (2, Value::Skipped),
                (3, Value::Bytes(b"abc")),
                (4, Value::Skipped),
                (6, Value::Skipped),
                (3, Value::Bytes(b"")),
                (0x1fff_ffff, Value::Number(0)),
            ]
        );
        assert_eq!(read(&[]), Ok(Vec::new()));
    }

    #[test]
    fn numbers_have_at_most_64_bits() {
        let number = |bytes: &[u8]| {
            read(&[&[8], bytes].concat()).map(|fields| {
                assert_eq!(fields.len(), 1);
                match fields[0].1 {
                    Value::Number(number) => number,
                    _ => panic!("not a number"),
                }
            })
        };
        let nine = [0xff; 9];
        assert_eq!(number(&[&nine[..], &[1]].concat()), Ok(u64::MAX));
        // Longer than it has to be, but the same number.
        assert_eq!(number(&[0x81, 0x80, 0]), Ok(1));
        assert_eq!(number(&[&nine[..], &[2]].concat()), Err(Error::Damaged));
        assert_eq!(
            number(&[&nine[..], &[0x81, 0]].concat()),
            Err(Error::Damaged)
        );
        // 11 bytes, though the number is 0.
        assert_eq!(
            number(&[&[0x80; 10][..], &[0]].concat()),
            Err(Error::Damaged)
        );
    }

    #[test]
    fn malformed_messages_are_damaged() {
        for (name, bytes) in [
            ("a tag that stops", &[0x88][..]),
            ("no number", &[0x08]),
            ("a number that stops", &[0x08, 0x80]),
            ("64 bits that stop", &[0x11, 1, 2, 3, 4, 5, 6, 7]),
            ("32 bits that stop", &[0x35, 1, 2, 3]),
            ("no length", &[0x1a]),
            ("a length over the end", &[0x1a, 4, b'a', b'b', b'c']),
            (
                "the longest length",
                &[0x1a, 255, 255, 255, 255, 255, 255, 255, 255, 255, 1, b'a'],
            ),
            ("field number 0", &[0x00, 1]),
            (
                "a field number that is too high",
                &[0x80, 0x80, 0x80, 0x80, 0x10, 0],
            ),
            ("wire type 6", &[0x0e]),
            ("wire type 7", &[0x0f]),
            ("the end of no group", &[0x0c]),
            ("a group without an end", &[0x0b, 0x08, 1]),
            ("a group with the end of another", &[0x0b, 0x14]),
        ] {
            assert_eq!(read(bytes), Err(Error::Damaged), "{name}");
        }
    }

    #[test]
    fn deep_groups_are_damaged() {
        let groups = |depth| [vec![0x0b; depth], vec![0x0c; depth]].concat();
        assert_eq!(read(&groups(16)), Ok(vec![(1, Value::Skipped)]));
        assert_eq!(read(&groups(17)), Err(Error::Damaged));
        assert_eq!(read(&groups(500_000)), Err(Error::Damaged));
    }
}
