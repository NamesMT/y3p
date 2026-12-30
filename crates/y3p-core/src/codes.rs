//! Codes that people type (sections 2 and 3 of the codes): their symbols, and
//! the kit code, also as a QR code.

use qrcodegen_no_heap::{QrCode, QrCodeEcc, Version};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::crypto::{RecoveryCode, SecretKey, clear_stack_after};
use crate::{Env, Error};

/// The position of a symbol is its value.
const SYMBOLS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

const KIT_SYMBOLS: usize = 30;
const KIT_VERSION: u8 = 1;

// Kit types.
const NORMAL: u8 = 1;
const STRICT: u8 = 2;

/// The smallest one that holds the 35 characters of a kit code with error correction M.
const QR_VERSION: Version = Version::new(2);

/// The bits of a kit code as one big-endian number: version (4 bits), type (2),
/// key (128) and checksum (16). The 2 bits before them are zero.
type KitBits = Zeroizing<[u8; 19]>;

/// What a recovery kit holds.
#[derive(Debug)]
pub enum Kit {
    /// Opens the vault alone.
    Normal(RecoveryCode),
    /// Opens the vault together with the master password.
    Strict(SecretKey),
}

/// The kit code as people see it: 6 groups of 5 symbols, joined by `-`.
pub fn write_kit(kit: &Kit) -> Zeroizing<String> {
    clear_stack_after(|| {
        let (kind, key) = match kit {
            Kit::Normal(code) => (NORMAL, code.as_bytes()),
            Kit::Strict(secret) => (STRICT, secret.as_bytes()),
        };
        let mut bits = KitBits::new([0; 19]);
        let [first, key_bits @ .., check_a, check_b] = &mut *bits;
        *first = KIT_VERSION << 2 | kind;
        *key_bits = *key;
        [*check_a, *check_b] = checksum(KIT_VERSION, kind, key);

        // The last symbol first. It takes the 5 lowest bits, and all others move down.
        let mut values = Zeroizing::new([0; KIT_SYMBOLS]);
        for value in values.iter_mut().rev() {
            for byte in bits.iter_mut() {
                let lowest = *byte & 31;
                *byte = *value << 3 | *byte >> 5;
                *value = lowest;
            }
        }
        grouped(&to_symbols(&values[..]))
    })
}

/// Reads a typed kit code.
///
/// A wrong symbol, length or checksum gives `TypingMistake`. After those, an
/// unknown version gives `NeedsNewerVersion` and an unknown type `InvalidValue`.
pub fn read_kit(text: &str) -> Result<Kit, Error> {
    clear_stack_after(|| {
        let symbols = read_symbols(text, KIT_SYMBOLS)?;
        let mut bits = KitBits::new([0; 19]);
        for symbol in symbols.chars() {
            // Moves all bits up by 5 and puts the value below them.
            let mut lowest = value(SYMBOLS, symbol).ok_or(Error::TypingMistake)?;
            for byte in bits.iter_mut().rev() {
                let highest = *byte >> 3;
                *byte = *byte << 5 | lowest;
                lowest = highest;
            }
        }
        let [first, key @ .., check_a, check_b] = &*bits;
        let (version, kind) = (first >> 2, first & 3);
        if checksum(version, kind, key) != [*check_a, *check_b] {
            return Err(Error::TypingMistake);
        }
        if version != KIT_VERSION {
            return Err(Error::NeedsNewerVersion);
        }
        match kind {
            NORMAL => RecoveryCode::from_bytes(key).map(Kit::Normal),
            STRICT => SecretKey::from_bytes(key).map(Kit::Strict),
            _ => Err(Error::InvalidValue),
        }
    })
}

/// A square code, without the light border that belongs around it.
#[derive(Debug, PartialEq, Eq)]
pub struct Grid {
    /// The squares on each side.
    pub size: usize,
    /// Row by row from the top left, `true` is dark.
    pub dark: Zeroizing<Vec<bool>>,
}

/// The kit code as a QR code: the same text as from [`write_kit`], and nothing else.
pub fn draw_kit(kit: &Kit) -> Result<Grid, Error> {
    const BYTES: usize = QR_VERSION.buffer_len();
    let text = write_kit(kit);
    let mut grid = Grid {
        size: 0,
        dark: Zeroizing::default(),
    };
    clear_stack_after(|| {
        let mut work = Zeroizing::new([0; BYTES]);
        let mut modules = Zeroizing::new([0; BYTES]);
        let code = QrCode::encode_text(
            &text,
            &mut work[..],
            &mut modules[..],
            QrCodeEcc::Medium,
            QR_VERSION,
            QR_VERSION,
            None,
            false,
        );
        let code = code.map_err(|_| Error::TooLarge)?;
        let side = code.size();
        grid.size = usize::try_from(side).map_err(|_| Error::TooLarge)?;
        // Never more than this, so it does not grow and leave a copy.
        grid.dark.reserve_exact(grid.size.saturating_mul(grid.size));
        for y in 0..side {
            grid.dark.extend((0..side).map(|x| code.get_module(x, y)));
        }
        Ok(())
    })?;
    Ok(grid)
}

/// The same in every version, so that any reader can tell a typing mistake from
/// a newer kit.
fn checksum(version: u8, kind: u8, key: &[u8; 16]) -> [u8; 2] {
    let [a, b, ..]: [u8; 32] = Sha256::new()
        .chain_update(b"y3p/kit")
        .chain_update([version, kind])
        .chain_update(key)
        .finalize()
        .into();
    [a, b]
}

/// `N` random symbols, without dashes. Takes one random byte for each.
///
/// A kit id has 4.
pub fn random_symbols<const N: usize>(env: &mut dyn Env) -> Result<Zeroizing<String>, Error> {
    let mut values = Zeroizing::new([0; N]);
    env.fill_random(&mut values[..])?;
    Ok(to_symbols(&values[..]))
}

/// Reads typed symbols: exactly `count`, in upper case and without dashes.
/// Anything else gives `TypingMistake`.
pub(crate) fn read_symbols(text: &str, count: usize) -> Result<Zeroizing<String>, Error> {
    let mut symbols = Zeroizing::new(String::with_capacity(count));
    for char in text.chars().filter(|char| !is_space(*char) && *char != '-') {
        let symbol = match char.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        };
        // Never more than `count`, so the text does not grow and leave a copy.
        if symbols.len() >= count || value(SYMBOLS, symbol).is_none() {
            return Err(Error::TypingMistake);
        }
        symbols.push(symbol);
    }
    if symbols.len() < count {
        return Err(Error::TypingMistake);
    }
    Ok(symbols)
}

/// Whether this is a kit id as it is stored: 4 symbols. Unlike in typed codes,
/// each must be one of the row itself.
pub(crate) fn is_kit_id(text: &str) -> bool {
    text.len() == 4 && text.chars().all(|char| value(SYMBOLS, char).is_some())
}

/// Groups of 5 symbols, joined by `-`.
pub(crate) fn grouped(symbols: &str) -> Zeroizing<String> {
    let mut text = Zeroizing::new(String::with_capacity(symbols.len().saturating_mul(2)));
    for (at, symbol) in symbols.chars().enumerate() {
        if at > 0 && at % 5 == 0 {
            text.push('-');
        }
        text.push(symbol);
    }
    text
}

/// The white space that people may add to a code. Everything else counts.
pub(crate) fn is_space(char: char) -> bool {
    matches!(char, '\t' | '\n' | '\r' | ' ')
}

/// The symbols of these values. Only the 5 lowest bits of each count.
#[expect(clippy::indexing_slicing, reason = "5 bits are below 32")]
fn to_symbols(values: &[u8]) -> Zeroizing<String> {
    let mut symbols = Zeroizing::new(String::with_capacity(values.len()));
    for value in values {
        symbols.push(char::from(SYMBOLS[usize::from(value & 31)]));
    }
    symbols
}

/// The value of a symbol, its position in the row, or `None` for any other character.
pub(crate) fn value(row: &[u8; 32], symbol: char) -> Option<u8> {
    (0..)
        .zip(row)
        .find(|(_, other)| char::from(**other) == symbol)
        .map(|(value, _)| value)
}

#[cfg(test)]
#[allow(clippy::string_slice)]
mod tests {
    use super::{Kit, draw_kit, grouped, random_symbols, read_kit, read_symbols, write_kit};
    use crate::Error;
    use crate::crypto::{RecoveryCode, SecretKey};
    use crate::testing::{Bytes, up};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    // The examples in section 3 of the codes.
    const NORMAL: &str = "2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW";
    const STRICT: &str = "340GA-28D24-AHJ79-14MMJ-TC9N7-4YQEP";

    const ROW: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

    fn normal(key: &[u8]) -> Kit {
        Kit::Normal(RecoveryCode::from_bytes(key).unwrap())
    }

    fn strict(key: &[u8]) -> Kit {
        Kit::Strict(SecretKey::from_bytes(key).unwrap())
    }

    /// Reads a kit code into what a test can compare: the type and the key.
    fn read(text: &str) -> Result<(u8, Vec<u8>), Error> {
        read_kit(text).map(|kit| match kit {
            Kit::Normal(code) => (1, code.as_bytes().to_vec()),
            Kit::Strict(secret) => (2, secret.as_bytes().to_vec()),
        })
    }

    #[test]
    fn kit_examples() {
        assert_eq!(*write_kit(&normal(&up(0, 16))), NORMAL);
        assert_eq!(read(NORMAL), Ok((1, up(0, 16))));
        assert_eq!(*write_kit(&strict(&up(0x40, 16))), STRICT);
        assert_eq!(read(STRICT), Ok((2, up(0x40, 16))));
    }

    #[test]
    fn kits_round_trip() {
        // Among them each key with one bit.
        let one_bit = (0..128).map(|bit| (1_u128 << bit).to_be_bytes());
        for key in one_bit.chain([[0; 16], [0xff; 16], [0xa5; 16]]) {
            assert_eq!(read(&write_kit(&normal(&key))), Ok((1, key.to_vec())));
            assert_eq!(read(&write_kit(&strict(&key))), Ok((2, key.to_vec())));
        }
    }

    #[test]
    fn kit_codes_may_be_typed_loosely() {
        for text in [
            "2goo8 2oc2o alg7l o4gm2 rclm7 ozrrw", // also in the spec
            "2G00820C20A1G7104GM2RC1M70ZRRW",
            "2g00820c20a1g7104gm2rc1m70zrrw",
            "2GOO8-2OC2O-AIG7I-O4GM2-RCiM7-OZRRW",
            "\t--2G008 - 20C20\r\nA1G71-04GM2\n RC1M7-0ZRRW- \n",
        ] {
            assert_eq!(read(text), Ok((1, up(0, 16))), "{text:?}");
        }
    }

    #[test]
    fn every_wrong_symbol_is_a_typing_mistake() {
        let mut changes = 0;
        for (at, old) in NORMAL.char_indices().filter(|(_, old)| *old != '-') {
            for new in ROW.chars().filter(|new| *new != old) {
                let mut text = NORMAL.to_owned();
                text.replace_range(at..=at, new.encode_utf8(&mut [0; 4]));
                assert_eq!(read(&text), Err(Error::TypingMistake), "{text}");
                changes += 1;
            }
        }
        assert_eq!(changes, 30 * 31);
    }

    #[test]
    fn wrong_length_is_a_typing_mistake() {
        for text in [
            "",
            "-",
            &NORMAL[..34],
            &NORMAL[1..],
            &format!("{NORMAL}0"),
            &format!("0{NORMAL}"),
            &NORMAL.repeat(2),
            &NORMAL.repeat(10_000),
        ] {
            assert_eq!(read(text), Err(Error::TypingMistake), "{}", text.len());
        }
    }

    #[test]
    fn other_characters_are_typing_mistakes() {
        // The last symbol of the code is replaced, then one is added.
        for char in [
            'U', 'u', '=', '_', '.', '*', '\0', '\u{b}', '\u{c}', '\u{85}', '\u{a0}', '\u{ad}',
            '\u{200b}', '\u{2003}', '\u{2010}', '\u{2013}', '\u{2212}', '\u{3000}', '\u{feff}',
            '０', 'Ａ', 'ı', 'ſ', 'О',
        ] {
            let replaced = format!("{}{char}", &NORMAL[..34]);
            assert_eq!(read(&replaced), Err(Error::TypingMistake), "{char:?}");
            let added = format!("{NORMAL}{char}");
            assert_eq!(read(&added), Err(Error::TypingMistake), "{char:?}");
        }
    }

    /// The codes come from another program, with the key of the first example.
    #[test]
    fn checksum_then_version_then_type() {
        for (version, kind, text, error) in [
            (
                0,
                1,
                "0G008-20C20-A1G71-04GM2-RC1M7-0Y2VX",
                Error::NeedsNewerVersion,
            ),
            (
                2,
                1,
                "4G008-20C20-A1G71-04GM2-RC1M7-0YDME",
                Error::NeedsNewerVersion,
            ),
            (
                15,
                2,
                "Z0008-20C20-A1G71-04GM2-RC1M7-0YRZ3",
                Error::NeedsNewerVersion,
            ),
            (
                2,
                0,
                "40008-20C20-A1G71-04GM2-RC1M7-0ZHAM",
                Error::NeedsNewerVersion,
            ),
            (
                2,
                3,
                "5G008-20C20-A1G71-04GM2-RC1M7-0Y3EH",
                Error::NeedsNewerVersion,
            ),
            (
                1,
                0,
                "20008-20C20-A1G71-04GM2-RC1M7-0ZYAP",
                Error::InvalidValue,
            ),
            (
                1,
                3,
                "3G008-20C20-A1G71-04GM2-RC1M7-0YWGN",
                Error::InvalidValue,
            ),
        ] {
            assert_eq!(read(text), Err(error), "version {version}, type {kind}");
            let changed = text.replace("A1G71", "A1G72");
            assert_eq!(read(&changed), Err(Error::TypingMistake), "{changed}");
        }
    }

    #[test]
    fn kit_debug_shows_no_key() {
        let text = format!("{:?} {:?}", normal(&[77; 16]), strict(&[77; 16]));
        assert_eq!(
            text,
            "Normal(RecoveryCode(Zeroizing { .. })) Strict(SecretKey(Zeroizing { .. }))"
        );
    }

    /// The first example. Two other programs read this grid as the code.
    const DRAWN: [&str; 25] = [
        "#######..##.##.##.#######",
        "#.....#....#.#....#.....#",
        "#.###.#.#.##..###.#.###.#",
        "#.###.#.#..#....#.#.###.#",
        "#.###.#.##.###.#..#.###.#",
        "#.....#.#.#.#..#..#.....#",
        "#######.#.#.#.#.#.#######",
        "........#...#..##........",
        "#.#####...#..###..#####..",
        "..##...#..#....#..#..#..#",
        "##.#..#.#..#..#.##.###..#",
        "#.#.#..##..#####.###....#",
        ".###.##...#.#...###.###.#",
        "#...#..####...#..........",
        "#.#.###....##......#.#...",
        "#.####..##.#...#.#.#.....",
        "#...###.#..##...######.##",
        "........##..#.###...##..#",
        "#######...#.#..##.#.###..",
        "#.....#.###.#####...#.###",
        "#.###.#.#.#.#.#######...#",
        "#.###.#.##..##.#.....#.##",
        "#.###.#.##..#.##..#..##.#",
        "#.....#.....#######.##...",
        "#######.#..###...####...#",
    ];

    #[test]
    fn kit_example_is_drawn() {
        let grid = draw_kit(&normal(&up(0, 16))).unwrap();
        assert_eq!(grid.size, 25);
        let rows = grid.dark.chunks(25);
        let rows: Vec<String> = rows
            .map(|row| {
                let squares = row.iter();
                squares.map(|dark| if *dark { '#' } else { '.' }).collect()
            })
            .collect();
        assert_eq!(rows, DRAWN, "{}", rows.join("\n"));
    }

    #[test]
    fn every_kit_has_its_own_drawing() {
        let mut drawn = vec![];
        for key in [[0; 16], [0xff; 16], [0xa5; 16]] {
            for kit in [normal(&key), strict(&key)] {
                let grid = draw_kit(&kit).unwrap();
                assert_eq!((grid.size, grid.dark.len()), (25, 625));
                assert!(!drawn.contains(&grid));
                drawn.push(grid);
            }
        }
        let text = format!("{:?}", drawn[0]);
        assert_eq!(text, "Grid { size: 25, dark: Zeroizing { .. } }");
    }

    #[test]
    fn symbols_are_grouped_by_5() {
        assert_eq!(*grouped(""), "");
        assert_eq!(*grouped("ABCDE"), "ABCDE");
        assert_eq!(*grouped("ABCDE12345"), "ABCDE-12345");
        assert_eq!(*grouped("ABCDE1"), "ABCDE-1");
    }

    #[test]
    fn typed_symbols_become_upper_case() {
        assert_eq!(*read_symbols(" o-iLz9 ", 5).unwrap(), "011Z9");
        let lower = read_symbols(&ROW.to_lowercase(), 32).unwrap();
        assert_eq!(*lower, ROW);
        for count in [4, 6] {
            assert_eq!(read_symbols("ABCDE", count), Err(Error::TypingMistake));
        }
    }

    #[test]
    fn a_random_symbol_is_its_byte_mod_32() {
        let env = &mut Bytes((0..=255).collect());
        assert_eq!(*random_symbols::<256>(env).unwrap(), ROW.repeat(8));
        assert_eq!(random_symbols::<1>(env), Err(Error::RandomFailed));
    }

    /// The source counts, so every byte comes equally often and a correct
    /// choice of symbols is exactly even.
    #[test]
    fn random_symbols_are_even() {
        let env = &mut Bytes((0..=255).cycle().take(100_000).collect());
        let mut counts = std::collections::BTreeMap::new();
        for _ in 0..1_000 {
            for symbol in random_symbols::<100>(env).unwrap().chars() {
                *counts.entry(symbol).or_insert(0) += 1;
            }
        }
        assert_eq!(counts, ROW.chars().map(|symbol| (symbol, 3125)).collect());
    }
}
