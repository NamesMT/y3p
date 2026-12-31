//! The CBOR subset of section 7 of the format: unsigned integers, bytes, text,
//! arrays, maps with unsigned keys, `true`, `false` and `null`, in the core
//! deterministic encoding of RFC 8949.

use std::cmp::Ordering;
use std::{fmt, mem};

use zeroize::{Zeroize, Zeroizing};

use crate::Error;
use crate::limits::{MAX_BODY_ITEMS, MAX_CBOR_DEPTH};

// First bytes, without the number in the low 5 bits.
const UINT: u8 = 0x00;
const BYTES: u8 = 0x40;
const TEXT: u8 = 0x60;
const ARRAY: u8 = 0x80;
const MAP: u8 = 0xa0;
const FALSE: u8 = 0xf4;
const TRUE: u8 = 0xf5;
const NULL: u8 = 0xf6;

/// One CBOR item. Clears its contents when dropped, and `Debug` prints only
/// its shape.
///
/// Because it clears itself, a pattern cannot move contents out of it: use the
/// `into_` methods for that, or `std::mem::take` behind a `&mut`.
///
/// Things to know:
///
/// - `==` compares maps in the order of their pairs. Where the format asks
///   whether two values are equal or which is greater, use [`compare`]. That is
///   also why there is no `Ord`.
/// - Dropping, cloning and comparing call themselves for every level. [`decode`]
///   stops at 16, but code that builds values must not nest them without a
///   limit.
/// - A list that grows leaves copies of its numbers and booleans in the memory
///   it used before. Bytes and text are never copied that way.
#[derive(Clone, Default, PartialEq, Eq)]
pub enum Value {
    Uint(u64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Value>),
    /// [`decode`] gives the keys in ascending order. [`encode`] takes any order.
    Map(Vec<(u64, Value)>),
    Bool(bool),
    #[default]
    Null,
}

impl Value {
    /// The contents, still cleared on drop, or `None` if this is not bytes.
    pub fn into_bytes(mut self) -> Option<Zeroizing<Vec<u8>>> {
        match &mut self {
            Self::Bytes(bytes) => Some(mem::take(bytes).into()),
            _ => None,
        }
    }

    /// The contents, still cleared on drop, or `None` if this is not text.
    pub fn into_text(mut self) -> Option<Zeroizing<String>> {
        match &mut self {
            Self::Text(text) => Some(mem::take(text).into()),
            _ => None,
        }
    }

    /// The items, or `None` if this is not an array.
    pub fn into_array(mut self) -> Option<Vec<Self>> {
        match &mut self {
            Self::Array(items) => Some(mem::take(items)),
            _ => None,
        }
    }

    /// The pairs, or `None` if this is not a map.
    pub fn into_map(mut self) -> Option<Vec<(u64, Self)>> {
        match &mut self {
            Self::Map(pairs) => Some(mem::take(pairs)),
            _ => None,
        }
    }
}

impl Drop for Value {
    fn drop(&mut self) {
        match self {
            Self::Uint(number) => number.zeroize(),
            Self::Bytes(bytes) => bytes.zeroize(),
            Self::Text(text) => text.zeroize(),
            // Dropping the items clears them.
            Self::Array(_) | Self::Null => {}
            Self::Map(pairs) => pairs.iter_mut().for_each(|(key, _)| key.zeroize()),
            Self::Bool(bool) => bool.zeroize(),
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Uint(_) => f.write_str("Uint"),
            Self::Bytes(_) => f.write_str("Bytes"),
            Self::Text(_) => f.write_str("Text"),
            Self::Array(items) => write!(f, "Array({})", items.len()),
            Self::Map(pairs) => write!(f, "Map({})", pairs.len()),
            Self::Bool(_) => f.write_str("Bool"),
            Self::Null => f.write_str("Null"),
        }
    }
}

/// Encodes a value, with map keys in ascending order.
///
/// Refuses what [`decode`] would refuse: `InvalidContents` for a repeated map
/// key or nesting over the limit, `TooLarge` for too many items.
pub fn encode(value: &Value) -> Result<Zeroizing<Vec<u8>>, Error> {
    // The length first: a buffer that grows would leave copies of secrets behind.
    let mut length = 0_usize;
    let mut items = 0;
    write(value, 0, &mut items, &mut |bytes| {
        length = length.checked_add(bytes.len()).ok_or(Error::TooLarge)?;
        Ok(())
    })?;

    let mut out = Zeroizing::new(Vec::new());
    out.try_reserve_exact(length)
        .map_err(|_| Error::OutOfMemory)?;
    encode_parts(value, |bytes| out.extend_from_slice(bytes))?;
    Ok(out)
}

/// Passes the encoding of a value to `put`, piece by piece, without keeping it.
/// Refuses the same as [`encode`], but `put` can have got a part by then.
pub(crate) fn encode_parts(value: &Value, mut put: impl FnMut(&[u8])) -> Result<(), Error> {
    write(value, 0, &mut 0, &mut |bytes| {
        put(bytes);
        Ok(())
    })
}

/// Compares two values as the format does: by their encoded bytes, in byte
/// order.
///
/// Encodes nothing, so it cannot fail and copies no secrets. Because numbers and
/// lengths are in the shortest form, a greater one also has the greater bytes.
/// And no encoding is the start of another one, so the first item that differs
/// decides.
///
/// Values that [`encode`] refuses are compared by the same rules.
pub fn compare(a: &Value, b: &Value) -> Ordering {
    head(a).cmp(&head(b)).then_with(|| match (a, b) {
        (Value::Bytes(a), Value::Bytes(b)) => a.cmp(b),
        (Value::Text(a), Value::Text(b)) => a.cmp(b),
        (Value::Array(a), Value::Array(b)) => {
            first_difference(a.iter().zip(b).map(|(a, b)| compare(a, b)))
        }
        (Value::Map(a), Value::Map(b)) => {
            let ascending = |pairs| {
                let mut pairs: Vec<&(u64, Value)> = Vec::from_iter(pairs);
                pairs.sort_by_key(|(key, _)| *key);
                pairs
            };
            let pairs = ascending(a).into_iter().zip(ascending(b));
            first_difference(pairs.map(|(a, b)| a.0.cmp(&b.0).then_with(|| compare(&a.1, &b.1))))
        }
        // The rest is all in the head.
        _ => Ordering::Equal,
    })
}

/// What an encoding starts with: the first byte without its number, and the
/// number.
fn head(value: &Value) -> (u8, u64) {
    let length = |length| u64::try_from(length).unwrap_or(u64::MAX);
    match value {
        Value::Uint(number) => (UINT, *number),
        Value::Bytes(bytes) => (BYTES, length(bytes.len())),
        Value::Text(text) => (TEXT, length(text.len())),
        Value::Array(items) => (ARRAY, length(items.len())),
        Value::Map(pairs) => (MAP, length(pairs.len())),
        Value::Bool(false) => (FALSE, 0),
        Value::Bool(true) => (TRUE, 0),
        Value::Null => (NULL, 0),
    }
}

fn first_difference(mut parts: impl Iterator<Item = Ordering>) -> Ordering {
    parts.find(|part| part.is_ne()).unwrap_or(Ordering::Equal)
}

type Put<'a> = dyn FnMut(&[u8]) -> Result<(), Error> + 'a;

/// Passes the encoding of `value` to `put`, piece by piece. `depth` is the
/// number of arrays and maps around it.
fn write(value: &Value, depth: usize, items: &mut usize, put: &mut Put<'_>) -> Result<(), Error> {
    count_item(items)?;
    match value {
        Value::Uint(number) => write_head(UINT, *number, put),
        Value::Bytes(bytes) => {
            write_length(BYTES, bytes.len(), put)?;
            put(bytes)
        }
        Value::Text(text) => {
            write_length(TEXT, text.len(), put)?;
            put(text.as_bytes())
        }
        Value::Array(list) => {
            let depth = deeper(depth).ok_or(Error::InvalidContents)?;
            write_length(ARRAY, list.len(), put)?;
            list.iter()
                .try_for_each(|item| write(item, depth, items, put))
        }
        Value::Map(pairs) => {
            let depth = deeper(depth).ok_or(Error::InvalidContents)?;
            // Before sorting, which takes memory for every pair.
            let left = MAX_BODY_ITEMS.saturating_sub(*items);
            if pairs.len().saturating_mul(2) > left {
                return Err(Error::TooLarge);
            }
            write_length(MAP, pairs.len(), put)?;
            for (key, value) in sorted(pairs)? {
                count_item(items)?;
                write_head(UINT, *key, put)?;
                write(value, depth, items, put)?;
            }
            Ok(())
        }
        Value::Bool(false) => put(&[FALSE]),
        Value::Bool(true) => put(&[TRUE]),
        Value::Null => put(&[NULL]),
    }
}

fn write_length(kind: u8, length: usize, put: &mut Put<'_>) -> Result<(), Error> {
    write_head(
        kind,
        u64::try_from(length).map_err(|_| Error::TooLarge)?,
        put,
    )
}

/// The first byte and its number, in the shortest form.
fn write_head(kind: u8, number: u64, put: &mut Put<'_>) -> Result<(), Error> {
    let [a, b, c, d, e, f, g, h] = number.to_be_bytes();
    match number {
        0..=23 => put(&[kind | h]),
        24..=0xff => put(&[kind | 24, h]),
        0x100..=0xffff => put(&[kind | 25, g, h]),
        0x1_0000..=0xffff_ffff => put(&[kind | 26, e, f, g, h]),
        0x1_0000_0000.. => put(&[kind | 27, a, b, c, d, e, f, g, h]),
    }
}

/// The pairs of a map by ascending key. Refuses a repeated key.
fn sorted(pairs: &[(u64, Value)]) -> Result<Vec<&(u64, Value)>, Error> {
    let mut sorted = Vec::new();
    sorted
        .try_reserve_exact(pairs.len())
        .map_err(|_| Error::OutOfMemory)?;
    sorted.extend(pairs);
    sorted.sort_unstable_by_key(|(key, _)| *key);
    if sorted.windows(2).any(|w| matches!(w, [a, b] if a.0 == b.0)) {
        return Err(Error::InvalidContents);
    }
    Ok(sorted)
}

/// Decodes a whole input. The order of the checks is part of the format.
pub fn decode(bytes: &[u8]) -> Result<Value, Error> {
    decode_inside(bytes, 0)
}

/// The same for something that belongs inside of so many arrays and maps.
pub(crate) fn decode_inside(bytes: &[u8], depth: usize) -> Result<Value, Error> {
    // Checks everything before it keeps anything, so a refused input takes no
    // memory: in WebAssembly that memory would never be given back.
    let mut check = Reader::new(bytes, false);
    check.value(depth)?;
    if !check.rest.is_empty() {
        return Err(Error::Damaged);
    }
    Reader::new(bytes, true).value(depth)
}

struct Reader<'a> {
    rest: &'a [u8],
    items: usize,
    /// If not, every list, bytes and text in the values stays empty.
    keep: bool,
}

impl<'a> Reader<'a> {
    fn new(rest: &'a [u8], keep: bool) -> Self {
        Self {
            rest,
            items: 0,
            keep,
        }
    }

    /// The next item. `depth` is the number of arrays and maps around it.
    fn value(&mut self, depth: usize) -> Result<Value, Error> {
        let first = self.first()?;
        Ok(match first {
            FALSE => Value::Bool(false),
            TRUE => Value::Bool(true),
            NULL => Value::Null,
            _ => match first & 0xe0 {
                UINT => Value::Uint(self.number(first)?),
                BYTES => {
                    let bytes = self.contents(first)?;
                    Value::Bytes(self.copy(bytes)?)
                }
                TEXT => {
                    let bytes = self.contents(first)?;
                    str::from_utf8(bytes).map_err(|_| Error::Damaged)?;
                    Value::Text(String::from_utf8(self.copy(bytes)?).map_err(|_| Error::Damaged)?)
                }
                ARRAY => {
                    let count = self.number(first)?;
                    let depth = deeper(depth).ok_or(Error::Damaged)?;
                    let mut items = Vec::new();
                    for left in (1..=self.count(count, 1)?).rev() {
                        let item = self.value(depth)?;
                        self.push(&mut items, item, left)?;
                    }
                    Value::Array(items)
                }
                MAP => {
                    let count = self.number(first)?;
                    let depth = deeper(depth).ok_or(Error::Damaged)?;
                    let mut pairs = Vec::new();
                    let mut last = None;
                    for left in (1..=self.count(count, 2)?).rev() {
                        let key = self.key()?;
                        if last.is_some_and(|last| key <= last) {
                            return Err(Error::Damaged);
                        }
                        last = Some(key);
                        let value = self.value(depth)?;
                        self.push(&mut pairs, (key, value), left)?;
                    }
                    Value::Map(pairs)
                }
                _ => return Err(Error::Damaged),
            },
        })
    }

    fn key(&mut self) -> Result<u64, Error> {
        let first = self.first()?;
        if first & 0xe0 != UINT {
            return Err(Error::Damaged);
        }
        self.number(first)
    }

    /// The first byte of the next item, which it counts.
    fn first(&mut self) -> Result<u8, Error> {
        let (first, rest) = self.rest.split_first().ok_or(Error::Damaged)?;
        self.rest = rest;
        count_item(&mut self.items)?;
        Ok(*first)
    }

    /// The number in and after a first byte. Refuses all but the shortest form.
    fn number(&mut self, first: u8) -> Result<u64, Error> {
        let (length, least) = match first & 0x1f {
            number @ 0..=23 => return Ok(number.into()),
            24 => (1, 24),
            25 => (2, 0x100),
            26 => (4, 0x1_0000),
            27 => (8, 0x1_0000_0000),
            _ => return Err(Error::Damaged),
        };
        let bytes = self.take(length)?;
        let number = bytes
            .iter()
            .fold(0, |number, byte| number << 8 | u64::from(*byte));
        if number < least {
            return Err(Error::Damaged);
        }
        Ok(number)
    }

    /// The contents of bytes or text.
    fn contents(&mut self, first: u8) -> Result<&'a [u8], Error> {
        let length = self.number(first)?;
        self.take(usize::try_from(length).map_err(|_| Error::Damaged)?)
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Error> {
        let (bytes, rest) = self.rest.split_at_checked(length).ok_or(Error::Damaged)?;
        self.rest = rest;
        Ok(bytes)
    }

    /// Checks that a declared count can fit in the rest of the input, where
    /// each one takes at least `size` bytes.
    fn count(&self, declared: u64, size: usize) -> Result<usize, Error> {
        usize::try_from(declared)
            .ok()
            .filter(|count| {
                count
                    .checked_mul(size)
                    .is_some_and(|least| least <= self.rest.len())
            })
            .ok_or(Error::Damaged)
    }

    /// Copies bytes that are really in the input, so their length can be
    /// reserved.
    fn copy(&self, bytes: &[u8]) -> Result<Vec<u8>, Error> {
        let mut copy = Vec::new();
        if self.keep {
            copy.try_reserve_exact(bytes.len())
                .map_err(|_| Error::OutOfMemory)?;
            copy.extend_from_slice(bytes);
        }
        Ok(copy)
    }

    /// Adds an item to a list, which at most doubles when it is full. `left` is
    /// how many items are still declared, this one included: it can only make
    /// the list grow by less.
    fn push<T>(&self, list: &mut Vec<T>, item: T, left: usize) -> Result<(), Error> {
        if self.keep {
            if list.len() == list.capacity() {
                list.try_reserve_exact(list.len().min(left).max(1))
                    .map_err(|_| Error::OutOfMemory)?;
            }
            list.push(item);
        }
        Ok(())
    }
}

fn count_item(items: &mut usize) -> Result<(), Error> {
    if *items >= MAX_BODY_ITEMS {
        return Err(Error::TooLarge);
    }
    *items = items.saturating_add(1);
    Ok(())
}

/// The depth inside an array or map, or `None` if it is over the limit.
fn deeper(depth: usize) -> Option<usize> {
    depth
        .checked_add(1)
        .filter(|depth| *depth <= MAX_CBOR_DEPTH)
}

/// The items of an array of exactly `N`.
pub(crate) fn items<const N: usize>(value: Value) -> Result<[Value; N], Error> {
    value
        .into_array()
        .and_then(|items| items.try_into().ok())
        .ok_or(Error::InvalidContents)
}

/// Exactly `N` bytes. For ids and fingerprints only: this leaves copies on the
/// stack.
pub(crate) fn bytes<const N: usize>(value: Value) -> Result<[u8; N], Error> {
    value
        .into_bytes()
        .and_then(|bytes| bytes[..].try_into().ok())
        .ok_or(Error::InvalidContents)
}

#[cfg(test)]
#[allow(clippy::as_conversions)]
mod tests {
    use super::{Value, compare, decode, encode};
    use crate::Error;
    use crate::limits::{MAX_BODY_ITEMS, MAX_CBOR_DEPTH};
    use crate::testing::hex;
    use std::cmp::Ordering;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    /// `depth` arrays inside each other, the innermost empty.
    fn nested(depth: usize) -> Value {
        (1..depth).fold(Value::Array(vec![]), |inner, _| Value::Array(vec![inner]))
    }

    /// An array header with a 4-byte count.
    fn array_header(count: usize) -> Vec<u8> {
        let mut bytes = vec![0x9a];
        bytes.extend(u32::try_from(count).unwrap().to_be_bytes());
        bytes
    }

    /// An array of zeros: `items` items, itself included.
    fn zeros(items: usize) -> Vec<u8> {
        let mut bytes = array_header(items - 1);
        bytes.resize(bytes.len() + items - 1, 0);
        bytes
    }

    fn assert_refused(cases: &[(&str, &str)]) {
        for (bytes, why) in cases {
            assert_eq!(decode(&hex(bytes)), Err(Error::Damaged), "{why}: {bytes}");
        }
    }

    #[test]
    fn decodes_and_encodes_every_kind() {
        let map = |pairs: &[u64]| Value::Map(pairs.iter().map(|k| (*k, Value::Uint(0))).collect());
        for (bytes, value) in [
            ("00", Value::Uint(0)),
            ("17", Value::Uint(23)),
            ("18 18", Value::Uint(24)),
            ("18 ff", Value::Uint(0xff)),
            ("19 0100", Value::Uint(0x100)),
            ("19 03e8", Value::Uint(1000)),
            ("19 ffff", Value::Uint(0xffff)),
            ("1a 00010000", Value::Uint(0x1_0000)),
            ("1a ffffffff", Value::Uint(0xffff_ffff)),
            ("1b 0000000100000000", Value::Uint(0x1_0000_0000)),
            ("1b ffffffffffffffff", Value::Uint(u64::MAX)),
            ("40", Value::Bytes(vec![])),
            ("42 00ff", Value::Bytes(vec![0, 0xff])),
            ("60", Value::Text(String::new())),
            ("62 c3a9", Value::Text("é".into())),
            ("64 f48fbfbf", Value::Text("\u{10ffff}".into())),
            ("80", Value::Array(vec![])),
            (
                "82 01 80",
                Value::Array(vec![Value::Uint(1), Value::Array(vec![])]),
            ),
            ("a0", Value::Map(vec![])),
            ("a2 01 00 02 00", map(&[1, 2])),
            ("a3 17 00 18 18 00 19 0100 00", map(&[23, 24, 256])),
            ("f4", Value::Bool(false)),
            ("f5", Value::Bool(true)),
            ("f6", Value::Null),
        ] {
            assert_eq!(decode(&hex(bytes)).as_ref(), Ok(&value), "{bytes}");
            assert_eq!(**encode(&value).unwrap(), hex(bytes), "{bytes}");
        }
    }

    #[test]
    fn refuses_long_forms() {
        assert_refused(&[
            ("18 17", "23 in 2 bytes"),
            ("19 00ff", "255 in 3 bytes"),
            ("1a 0000ffff", "65,535 in 5 bytes"),
            ("1b 00000000ffffffff", "2^32-1 in 9 bytes"),
            ("58 01 00", "length of bytes"),
            ("78 01 61", "length of text"),
            ("98 01 00", "count of an array"),
            ("b8 01 00 00", "count of a map"),
            ("a1 18 01 00", "map key"),
        ]);
    }

    #[test]
    fn refuses_everything_outside_the_subset() {
        assert_refused(&[
            ("5f ff", "indefinite bytes"),
            ("7f ff", "indefinite text"),
            ("9f ff", "indefinite array"),
            ("bf ff", "indefinite map"),
            ("ff", "break"),
            ("1c", "reserved length"),
            ("20", "negative number"),
            ("c0 00", "tag"),
            ("e0", "simple value 0"),
            ("f3", "simple value 19"),
            ("f7", "undefined"),
            ("f8 14", "false in 2 bytes"),
            ("f8 ff", "simple value 255"),
            ("f9 0000", "16-bit float"),
            ("fa 00000000", "32-bit float"),
            ("fb 0000000000000000", "64-bit float"),
            ("a1 60 00", "text key"),
            ("a1 40 00", "bytes key"),
            ("a1 f6 00", "null key"),
        ]);
    }

    #[test]
    fn refuses_wrong_map_keys() {
        assert_refused(&[
            ("a2 02 00 01 00", "order"),
            ("a2 01 00 01 00", "repeat"),
            ("a2 18 18 00 17 00", "order across lengths"),
            ("a3 01 00 02 00 01 00", "order after a good pair"),
        ]);
    }

    #[test]
    fn refuses_bad_text() {
        assert_refused(&[
            ("61 ff", "not UTF-8"),
            ("61 c3", "cut short"),
            ("62 c080", "overlong"),
            ("63 eda080", "surrogate"),
            ("64 f4908080", "above U+10FFFF"),
        ]);
    }

    #[test]
    fn refuses_missing_and_extra_bytes() {
        assert_refused(&[
            ("", "empty input"),
            ("00 00", "trailing item"),
            ("80 ff", "trailing byte after an array"),
            ("18", "number cut short"),
            ("1b 01000000000000", "long number cut short"),
            ("42 00", "bytes cut short"),
            ("62 61", "text cut short"),
            ("82 00", "array cut short"),
            ("81 81", "inner array cut short"),
            ("a1 00", "map cut short"),
            ("a2 01 00 02", "map without its last value"),
        ]);
    }

    /// On wasm32 a count that is cut to 32 bits would look small.
    #[test]
    fn refuses_counts_beyond_the_input() {
        assert_refused(&[
            ("5b 0000000100000001 00", "2^32+1 bytes"),
            ("7b 0000000100000001 61", "2^32+1 bytes of text"),
            ("9b 0000000100000001 00", "2^32+1 items"),
            ("bb 0000000100000001 00 00", "2^32+1 pairs"),
            ("bb 8000000000000001 00 00", "2^63+1 pairs, twice that is 2"),
            ("9a ffffffff", "2^32-1 items"),
            ("ba 80000001 00 00", "2^31+1 pairs, twice that is 2"),
            ("5b ffffffffffffffff", "2^64-1 bytes"),
        ]);
    }

    #[test]
    fn refuses_deep_nesting() {
        let deepest = encode(&nested(MAX_CBOR_DEPTH)).unwrap();
        assert_eq!(**deepest, hex(&("81".repeat(15) + "80")));
        assert_eq!(decode(&deepest), Ok(nested(MAX_CBOR_DEPTH)));

        // Items that are not arrays or maps have no depth.
        assert!(decode(&hex(&("81".repeat(16) + "00"))).is_ok());
        assert!(decode(&hex(&("a100".repeat(16) + "f6"))).is_ok());

        for (outer, inner) in [("81", "80"), ("81", "a0"), ("a100", "80"), ("a100", "a0")] {
            let bytes = hex(&(outer.repeat(16) + inner));
            assert_eq!(decode(&bytes), Err(Error::Damaged), "{outer} {inner}");
        }
    }

    #[test]
    fn counts_every_item() {
        assert!(decode(&zeros(MAX_BODY_ITEMS)).is_ok());
        assert_eq!(decode(&zeros(MAX_BODY_ITEMS + 1)), Err(Error::TooLarge));
    }

    #[test]
    fn counts_map_keys_as_items() {
        let map = |pairs: u32, declared: u32| {
            let mut bytes = vec![0xba];
            bytes.extend(declared.to_be_bytes());
            for key in 0..pairs {
                bytes.extend(&**encode(&Value::Uint(key.into())).unwrap());
                bytes.push(0);
            }
            bytes
        };
        // The map itself, then a key and a value for each pair.
        assert!(decode(&map(1_999_999, 1_999_999)).is_ok());
        let too_many = map(2_000_000, 2_000_000);
        assert_eq!(decode(&too_many), Err(Error::TooLarge));

        // Twice the declared pairs is more than the bytes left, although the
        // pairs alone are not. That is found before the items are counted.
        let left = u32::try_from(too_many.len() - 5).unwrap();
        assert_eq!(decode(&map(2_000_000, left)), Err(Error::Damaged));
    }

    /// The order of the checks in section 7 of the format decides the error.
    #[test]
    fn first_failure_wins() {
        /// All allowed items but the last ones, then `end`.
        fn full(missing: usize, declared: usize, end: &str) -> Result<Value, Error> {
            let mut bytes = array_header(declared);
            bytes.resize(bytes.len() + MAX_BODY_ITEMS - 1 - missing, 0);
            bytes.extend(hex(end));
            decode(&bytes)
        }
        let rest = MAX_BODY_ITEMS - 1;

        // Item 4,000,001: no byte left (1) comes before the item count (2). An
        // item of 2 bytes takes the last ones, so the declared count did fit.
        assert_eq!(full(1, rest + 1, "18 18"), Err(Error::Damaged));
        // The item count (2) comes before a refused first byte, a long form,
        // bad text, and an impossible count (3 to 6).
        for item in ["ff", "20", "18 00", "61 ff", "41", "9a ffffffff"] {
            assert_eq!(full(0, rest + 1, item), Err(Error::TooLarge), "{item}");
        }
        // As the 4,000,001st item, a repeated key (7) is never compared.
        assert_eq!(full(3, rest - 2, "a2 01 00 01 00"), Err(Error::TooLarge));

        // The root array, 3,999,984 zeros and 15 arrays inside each other are
        // all allowed items. One more array is item 4,000,001 at depth 17: the
        // item count (2) comes before the depth (5).
        let nested = "81".repeat(15) + "80";
        assert_eq!(full(15, rest - 14, &nested), Err(Error::TooLarge));
        assert_eq!(full(16, rest - 15, &nested), Err(Error::Damaged));

        // Item 4,000,000 is still checked in full.
        assert_eq!(full(1, rest, "ff"), Err(Error::Damaged));
        assert_eq!(full(1, rest, "9a 00000002 00"), Err(Error::Damaged));
        // The map is item 3,999,997, so its second key is the last allowed one.
        assert_eq!(full(4, rest - 3, "a2 01 00 01 00"), Err(Error::Damaged));
        // One item more than there are bytes left is found before the items
        // are counted.
        assert_eq!(full(0, rest + 2, "00"), Err(Error::Damaged));
        assert_eq!(full(0, rest + 1, "00"), Err(Error::TooLarge));
        // Trailing bytes are not items.
        assert_eq!(full(0, rest, "00"), Err(Error::Damaged));

        // A map key is compared before its value is read.
        assert_eq!(decode(&hex("a2 01 00 01 ff")), Err(Error::Damaged));
    }

    #[test]
    fn encode_sorts_map_keys() {
        let pairs = [256, 0, 24, 23].map(|key| (key, Value::Uint(key)));
        let bytes = encode(&Value::Map(pairs.into())).unwrap();
        assert_eq!(**bytes, hex("a4 00 00 17 17 18 18 18 18 19 0100 19 0100"));
    }

    #[test]
    fn encode_refuses_what_decode_would() {
        let repeat = Value::Map([2, 1, 2].map(|key| (key, Value::Null)).into());
        assert_eq!(encode(&repeat), Err(Error::InvalidContents));
        assert_eq!(
            encode(&Value::Array(vec![repeat])),
            Err(Error::InvalidContents)
        );
        assert_eq!(
            encode(&nested(MAX_CBOR_DEPTH + 1)),
            Err(Error::InvalidContents)
        );

        let array = |items: usize| Value::Array(vec![Value::Null; items - 1]);
        assert!(encode(&array(MAX_BODY_ITEMS)).is_ok());
        assert_eq!(encode(&array(MAX_BODY_ITEMS + 1)), Err(Error::TooLarge));
        // The map itself, 2,000,000 keys and 2,000,000 values.
        let map = (0..2_000_000).map(|key| (key, Value::Null)).collect();
        assert_eq!(encode(&Value::Map(map)), Err(Error::TooLarge));
        // The limit is checked before the keys are sorted, which takes memory,
        // so repeated keys are not found.
        let repeats = vec![(1, Value::Null); 2_000_000];
        assert_eq!(encode(&Value::Map(repeats)), Err(Error::TooLarge));
    }

    #[test]
    fn encode_reserves_the_exact_length_once() {
        let text = Value::Text("x".repeat(1000));
        let value = Value::Map(vec![(300, nested(5)), (2, Value::Uint(70_000)), (1, text)]);
        let bytes = encode(&value).unwrap();
        assert_eq!(bytes.capacity(), bytes.len());
    }

    /// Each of these is greater than all before it. `tests/cbor_properties.rs`
    /// compares random values.
    #[test]
    fn compares_encoded_bytes() {
        let text = |text: &str| Value::Text(text.into());
        let map = |keys: &[u64]| Value::Map(keys.iter().map(|k| (*k, Value::Uint(*k))).collect());
        let ascending = [
            Value::Uint(0),
            Value::Uint(23),
            Value::Uint(24),
            Value::Uint(256),
            Value::Uint(u64::MAX),
            Value::Bytes(vec![]),
            Value::Bytes(vec![0xff]),
            Value::Bytes(vec![0, 0]),
            text(""),
            text("b"),
            // Longer, and only then compared by letter.
            text("aa"),
            text("ab"),
            text(&"a".repeat(24)),
            Value::Array(vec![]),
            Value::Array(vec![Value::Null]),
            Value::Array(vec![Value::Uint(1), Value::Null]),
            Value::Array(vec![Value::Uint(2), Value::Uint(0)]),
            map(&[]),
            map(&[9]),
            map(&[1, 300]),
            map(&[2, 3]),
            Value::Bool(false),
            Value::Bool(true),
            Value::Null,
        ];
        for (at, a) in ascending.iter().enumerate() {
            for (other_at, b) in ascending.iter().enumerate() {
                let expected = at.cmp(&other_at);
                assert_eq!(compare(a, b), expected, "{at} and {other_at}");
                let encoded = encode(a).unwrap().cmp(&encode(b).unwrap());
                assert_eq!(encoded, expected, "{at} and {other_at}");
            }
        }
        assert_eq!(compare(&map(&[300, 1]), &map(&[1, 300])), Ordering::Equal);
        assert_eq!(compare(&map(&[300, 1]), &map(&[2, 3])), Ordering::Less);
    }

    #[test]
    fn debug_prints_only_the_shape() {
        let text = |text: &str| Value::Text(text.into());
        for (value, shape) in [
            (Value::Uint(7), "Uint"),
            (Value::Bytes(vec![7; 7]), "Bytes"),
            (text("secret"), "Text"),
            (Value::Array(vec![text("secret"), Value::Null]), "Array(2)"),
            (Value::Map(vec![(7, text("secret"))]), "Map(1)"),
            (Value::Bool(true), "Bool"),
            (Value::Null, "Null"),
        ] {
            assert_eq!(format!("{value:?}"), shape);
        }
    }

    #[test]
    fn contents_can_be_moved_out() {
        let items = vec![Value::Bytes(vec![1, 2]), Value::Text("a".into())];
        let buffer = |value: &Value| match value {
            Value::Bytes(bytes) => bytes.as_ptr(),
            _ => std::ptr::null(),
        };
        let before = buffer(&items[0]);

        let map = Value::Map(vec![(5, Value::Array(items))]);
        let mut pairs = map.into_map().unwrap();
        let (key, array) = pairs.pop().unwrap();
        assert_eq!(key, 5);
        let mut items = array.into_array().unwrap();
        assert_eq!(**items.pop().unwrap().into_text().unwrap(), *"a");
        let bytes = items.pop().unwrap().into_bytes().unwrap();
        assert_eq!(**bytes, [1, 2]);
        assert_eq!(bytes.as_ptr(), before, "moved, not copied");

        assert_eq!(Value::Null.into_map(), None);
        assert_eq!(Value::Null.into_array(), None);
        assert_eq!(Value::Null.into_text(), None);
        assert_eq!(Value::Uint(1).into_bytes(), None);
    }
}
