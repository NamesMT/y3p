//! QR codes in small pictures, as a page or a camera shows them, and the two later steps of
//! rxing alone, which few changed pictures reach.

use qrcodegen_no_heap::{QrCode, QrCodeEcc, Version};
use rxing::common::BitMatrix;
use rxing::qrcode::common::{ErrorCorrectionLevel, Version as Symbol};
use rxing::qrcode::cpp_port::decoder::{Decode, DecodeBitStream};
use y3p_import::{Kind, read_picture};

use crate::{Add, Input};

/// Versions of codes, and how many bytes the lowest level of error correction leaves in them.
/// From version 7 on, a code also has its version in it.
const VERSIONS: [(u8, usize); 4] = [(1, 19), (2, 34), (5, 108), (7, 156)];
/// The space around a code.
const MARGIN: i32 = 4;
/// Larger pictures are too slow.
const MAX_SIDE: usize = 100;

/// What the bytes of an input are.
const GREYS: u8 = 0;
/// One bit is one square, black or white.
const SQUARES: u8 = 1;
/// The bytes in an undamaged code. Changed squares nearly never get past its correction of
/// errors, so this is the only way to the code behind it.
const CONTENTS: u8 = 2;

/// Reads the input as a picture. Gives whether there is a code in it.
pub fn picture(data: &[u8]) -> bool {
    let mut input = Input(data);
    let kind = match input.byte() % 2 {
        0 => Kind::Page,
        _ => Kind::Camera,
    };
    let (grey, width) = draw(input);
    let height = grey.len() / width;
    let sizes = [width, height].map(|size| u32::try_from(size).unwrap());
    let codes = read_picture(&grey, sizes[0], sizes[1], kind).expect("the size is right");
    for (at, code) in codes.iter().enumerate() {
        assert!(!codes[..at].contains(code), "a code comes twice");
    }
    !codes.is_empty()
}

/// The pixels of an input, and its width.
fn draw(mut input: Input<'_>) -> (Vec<u8>, usize) {
    let (kind, scale, size) = (input.byte() % 3, input.byte() % 3, input.byte());
    let (scale, size) = (usize::from(scale) + 1, usize::from(size));
    let (squares, width) = match kind {
        GREYS => (input.0.to_vec(), size % MAX_SIDE + 1),
        SQUARES => {
            let bits = |byte: u8| (0..8).map(move |bit| byte >> bit & 1);
            let bits = input.0.iter().copied().flat_map(bits);
            (bits.map(grey).collect(), size % MAX_SIDE + 1)
        }
        _ => {
            let (version, length) = VERSIONS[size % VERSIONS.len()];
            let [mut work, _] = memory();
            let mut contents = input.bytes(length).to_vec();
            contents.resize(work.len(), 0);
            let (level, version) = (QrCodeEcc::Low, Version::new(version));
            let code =
                QrCode::encode_codewords(&mut contents, length, &mut work, level, version, None);
            let (squares, width) = squares(&code);
            (squares.into_iter().map(grey).collect(), width)
        }
    };
    let rows = squares.chunks_exact(width).take(MAX_SIDE);
    let rows = rows.flat_map(|row| std::iter::repeat_n(row, scale));
    let pixels = rows.flat_map(|row| row.iter().flat_map(|grey| vec![*grey; scale]));
    (pixels.collect(), width * scale)
}

/// What the crate needs to draw a code.
fn memory() -> [Vec<u8>; 2] {
    [(); 2].map(|()| vec![0; Version::MAX.buffer_len()])
}

fn grey(square: u8) -> u8 {
    if square == 1 { 0 } else { 255 }
}

/// The squares of a code with the space around it, 1 for black, and how many are in a row.
fn squares(code: &QrCode) -> (Vec<u8>, usize) {
    let places = -MARGIN..code.size() + MARGIN;
    let rows = places.clone();
    let all = rows.flat_map(|y| places.clone().map(move |x| (x, y)));
    let all = all.map(|(x, y)| u8::from(code.get_module(x, y)));
    (all.collect(), places.len())
}

/// Decodes a grid of squares: a code of any size, in which each 1 of the input changes a
/// square. Sizes that no code has are white before that. Gives whether it can be read.
pub fn grid(data: &[u8]) -> bool {
    let mut input = Input(data);
    let (size, contents) = (i32::from(input.byte() % 178) + 1, input.byte());
    let code = u8::try_from((size - 17) / 4)
        .ok()
        .filter(|_| size >= 21 && size % 4 == 1);
    let [mut work, mut squares] = memory();
    work[0] = contents;
    let code = code.map(|version| {
        let (level, version) = (QrCodeEcc::Low, Version::new(version));
        QrCode::encode_binary(
            &mut work,
            1,
            &mut squares,
            level,
            version,
            version,
            None,
            false,
        )
        .unwrap()
    });
    let mut changes = input
        .0
        .iter()
        .flat_map(|byte| (0..8).map(move |bit| byte >> bit & 1));
    let side = u32::try_from(size).unwrap();
    let mut grid = BitMatrix::new(side, side).unwrap();
    for (y, row) in (0..size).zip(0..) {
        for (x, column) in (0..size).zip(0..) {
            let is_black = code.as_ref().is_some_and(|code| code.get_module(x, y));
            if is_black != (changes.next() == Some(1)) {
                grid.set(column, row);
            }
        }
    }
    Decode(&grid).is_ok_and(|result| result.isValid())
}

/// Reads the bits in a code, after its errors are corrected. The first two bytes choose one
/// of all versions that rxing knows. Gives whether they are right.
pub fn bits(data: &[u8]) -> bool {
    let mut input = Input(data);
    let (kind, number) = (input.byte() % 4, u32::from(input.byte()));
    let version = match kind {
        0 => Symbol::Model2(number % 40 + 1),
        1 => Symbol::Model1(number % 14 + 1),
        2 => Symbol::Micro(number % 4 + 1),
        _ => Symbol::rMQR(number % 32 + 1),
    };
    let result = DecodeBitStream(input.0, version.unwrap(), ErrorCorrectionLevel::L);
    result.is_ok_and(|result| result.isValid())
}

pub(crate) fn add_seeds(add: &mut Add<'_>) {
    let link = "otpauth://totp/Example:anna?secret=JBSWY3DPEHPK3PXP";
    let kit = "2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW";
    for (kind, place) in [(0, "page"), (1, "camera")] {
        let mut add = |name: &str, parts: &[&[u8]]| {
            let name = match name.strip_prefix("bad_") {
                Some(name) => format!("bad_{place}_{name}"),
                None => format!("{place}_{name}"),
            };
            add("picture", &name, &[&[kind], &parts.concat()]);
        };
        for (name, text) in [("link", link), ("kit", kit), ("number", "1234567")] {
            let [mut work, mut memory_of_code] = memory();
            let (min, max) = (Version::MIN, Version::MAX);
            let code = QrCode::encode_text(
                text,
                &mut work,
                &mut memory_of_code,
                QrCodeEcc::Low,
                min,
                max,
                None,
                true,
            )
            .unwrap();
            let (squares, width) = squares(&code);
            let width = u8::try_from(width - 1).unwrap();
            let byte = |bits: &[u8]| bits.iter().rev().fold(0, |byte, bit| byte << 1 | bit);
            let bits: Vec<_> = squares.chunks(8).map(byte).collect();
            add(name, &[&[SQUARES, 2, width], &bits]);
            let pale: Vec<_> = squares.iter().map(|square| 200 - 80 * square).collect();
            add(&format!("{name}_grey"), &[&[GREYS, 2, width], &pale]);
        }
        let hello = [0x40, 0x56, 0x86, 0x56, 0xc6, 0xc6, 0xf0];
        for at in 0..4 {
            add(&format!("version_{at}"), &[&[CONTENTS, 1, at], &hello]);
        }
        for (name, contents) in STREAMS {
            add(name, &[&[CONTENTS, 1, 0], contents]);
        }
        add("bad_empty", &[&[SQUARES, 0, 0]]);
        let noise = link.repeat(20);
        add("bad_noise", &[&[GREYS, 0, 30], noise.as_bytes()]);
    }

    // A code of the smallest and largest size and one with its version in it, a few wrong
    // squares, too many, and a size that no code has.
    for (name, size, changes) in [
        ("smallest", 21, &[][..]),
        ("with_version", 45, &[]),
        ("largest", 177, &[]),
        (
            "repaired",
            33,
            &[
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            ],
        ),
        ("bad_squares", 33, &[0x55; 137]),
        ("bad_size", 30, &[0x55; 113]),
    ] {
        add("grid", name, &[&[size - 1, b'a'], changes]);
    }
    for (name, contents) in STREAMS {
        // Alone, a part of a split text is right.
        let name = name.replace("bad_part", "part");
        add("bits", &name, &[&[0, 0], contents, &[0; 8]]);
    }
    for kind in 1..4 {
        add(
            "bits",
            &format!("bad_kind_{kind}"),
            &[&[kind, 3], &[0xff; 9]],
        );
    }
}

/// What is rare in a code: numbers, letters, Kanji, another alphabet, a mark for goods, and
/// one of several codes.
const STREAMS: [(&str, &[u8]); 7] = [
    ("letters", &[0x20, 0x29, 0xce, 0x78]),
    ("kanji", &[0x80, 0x10]),
    ("alphabet", &[0x71, 0xa4, 0x01, 0x41]),
    ("goods", &[0x52, 0x00, 0xa8]),
    ("company", &[0x90, 0x14, 0x01, 0x41]),
    ("bad_part", &[0x30, 0x10, 0x04, 0x01, 0x41]),
    ("bad_length", &[0x4f, 0xf4, 0x10]),
];
