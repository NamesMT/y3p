//! QR codes in pictures that are drawn here, so that no picture has to be kept. Their
//! contents go on to `read_text`, as in the app.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::unwrap_used
)]

mod draw;

use base64ct::{Base64, Encoding};
use draw::{Look, PLAIN, Picture, Random, STEADY, Shot, page, photo};
use qrcodegen_no_heap::{QrCode, QrCodeEcc, Version};
use y3p_import::{Error, Kind, read_picture, read_text};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const LINK: &str = "otpauth://totp/Example:anna%40example.com?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP\
                    &issuer=Example&algorithm=SHA1&digits=6&period=30";
/// An example in section 3 of `spec/codes.md`.
const KIT: &str = "2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW";

fn code(text: &str) -> QrCode<'static> {
    code_of(text, QrCodeEcc::Medium)
}

fn code_of(text: &str, level: QrCodeEcc) -> QrCode<'static> {
    let (work, squares) = (&mut memory(), memory().leak());
    let (min, max) = (Version::MIN, Version::MAX);
    QrCode::encode_text(text, work, squares, level, min, max, None, true).unwrap()
}

/// The crate draws in memory that it is given.
fn memory() -> Vec<u8> {
    vec![0; Version::MAX.buffer_len()]
}

/// One code of Google Authenticator with this many accounts.
fn export(accounts: u8) -> String {
    let field = |number: u8, contents: &[u8]| {
        let length = u8::try_from(contents.len()).unwrap();
        [&[number << 3 | 2, length], contents].concat()
    };
    let names = ["anna", "bob.test", "carol.example", "dave.invented"];
    let mut message = vec![];
    for (at, name) in (0..accounts).zip(names) {
        let mut random = Random(at.into());
        let secret: Vec<u8> = (0..20).map(|_| random.next() as u8).collect();
        let account = [
            field(1, &secret),
            field(2, format!("{name}@example.com").as_bytes()),
            field(3, b"Example Shop"),
            // SHA-1, 6 digits, by time.
            vec![4 << 3, 1, 5 << 3, 1, 6 << 3, 2],
        ];
        message.extend(field(1, &account.concat()));
    }
    // Version, number of codes, id.
    message.extend([2 << 3, 1, 3 << 3, 1, 5 << 3, 7]);
    let data = Base64::encode_string(&message);
    let data = data.replace('+', "%2B").replace('/', "%2F");
    format!(
        "otpauth-migration://offline?data={}",
        data.replace('=', "%3D")
    )
}

fn read(picture: &Picture, kind: Kind) -> Vec<String> {
    let Picture {
        grey,
        width,
        height,
    } = picture;
    let codes = read_picture(grey, *width, *height, kind).unwrap();
    let codes = codes.iter().map(|code| str::from_utf8(code).unwrap());
    codes.map(str::to_owned).collect()
}

#[test]
fn codes_on_a_page() {
    let mut looks = vec![
        Look {
            margin: 1.0,
            ..PLAIN
        },
        Look {
            dots: true,
            scale: 5.0,
            ..PLAIN
        },
        Look { logo: 0.2, ..PLAIN },
    ];
    for scale in [1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 6.0] {
        looks.push(Look { scale, ..PLAIN });
    }
    // Inverted, on a dark page, coloured, and pale.
    for colours in [(255, 0), (225, 32), (76, 226), (150, 255)] {
        looks.push(Look { colours, ..PLAIN });
    }
    for look in looks {
        for text in [LINK, KIT] {
            let picture = page(&code(text), look);
            assert_eq!(read(&picture, Kind::Page), [text], "{look:?}");
        }
    }
}

#[test]
fn codes_before_a_camera() {
    let shots = [
        ("steady", STEADY),
        (
            "tilted",
            Shot {
                scale: 3.0,
                tilt: (0.15, -0.1),
                roll: 0.3,
                ..STEADY
            },
        ),
        (
            "dark",
            Shot {
                light: (0.2, 0.1),
                noise: 3.0,
                ..STEADY
            },
        ),
        (
            "light from one side",
            Shot {
                light: (1.0, 0.2),
                ..STEADY
            },
        ),
        ("not sharp", Shot { blur: 3, ..STEADY }),
    ];
    let mut random = Random(1);
    for (name, shot) in shots {
        let picture = photo(&code(KIT), shot, &mut random);
        let codes = read(&picture, Kind::Camera);
        assert_eq!(codes, [KIT], "{name}");
        assert_eq!(read_text(&codes[0]), Err(Error::RecoveryKit));

        for accounts in 1..=4 {
            let text = export(accounts);
            let code = code_of(&text, QrCodeEcc::Low);
            let picture = photo(&code, shot, &mut random);
            let codes = read(&picture, Kind::Camera);
            assert_eq!(codes, [text], "{accounts} accounts, {name}");
            let found = read_text(&codes[0]).unwrap();
            assert_eq!(found.entries.len(), usize::from(accounts));
        }
    }
}

/// Without its step, none of these is found.
#[test]
fn each_step_for_a_page_is_needed() {
    let hard = |scale, colours| Look {
        scale,
        colours,
        ..PLAIN
    };
    for (step, look) in [
        (
            "as it is",
            Look {
                margin: 1.0,
                ..hard(1.3, (120, 200))
            },
        ),
        (
            "inverted",
            Look {
                margin: 1.0,
                ..hard(1.2, (200, 120))
            },
        ),
        ("one threshold", hard(1.35, (235, 250))),
        ("one threshold, inverted", hard(1.35, (100, 90))),
        ("enlarged and sharpened", hard(1.24, (0, 255))),
        ("enlarged and inverted", hard(1.25, (255, 0))),
    ] {
        let picture = page(&code(KIT), look);
        assert_eq!(read(&picture, Kind::Page), [KIT], "{step}");
    }
}

/// Without its step, none of these is found.
#[test]
fn each_step_for_a_camera_is_needed() {
    let export = export(4);
    for (step, text, shot) in [
        (
            "surroundings",
            &*export,
            Shot {
                scale: 4.0,
                light: (0.1, 0.05),
                noise: 0.0,
                blur: 3,
                ..STEADY
            },
        ),
        (
            "as it is",
            &export,
            Shot {
                light: (1.0, 0.1),
                blur: 4,
                ..STEADY
            },
        ),
        (
            "sharpened",
            LINK,
            Shot {
                scale: 2.3,
                ..STEADY
            },
        ),
        (
            "half size",
            KIT,
            Shot {
                gaps: 0.5,
                blur: 0,
                ..STEADY
            },
        ),
    ] {
        let level = if text == export {
            QrCodeEcc::Low
        } else {
            QrCodeEcc::Medium
        };
        let code = code_of(text, level);
        let picture = photo(&code, shot, &mut Random(1));
        assert_eq!(read(&picture, Kind::Camera), [text], "{step}");
    }
}

#[test]
fn a_camera_stops_at_the_first_step_that_finds_a_code() {
    // Only found when the picture is sharpened.
    let hard = Look {
        scale: 1.46,
        colours: (120, 200),
        ..PLAIN
    };
    let mut picture = Picture::new(300, 150, 200);
    picture.draw(&code("two"), (200.3, 10.3), hard);
    assert_eq!(read(&picture, Kind::Camera), ["two"]);
    picture.draw(&code(KIT), (0.0, 0.0), PLAIN);
    assert_eq!(read(&picture, Kind::Camera), [KIT]);
}

#[test]
fn only_pictures_up_to_4k_are_enlarged() {
    for (height, codes) in [(2160, &[KIT][..]), (2161, &[])] {
        let mut page = Picture::new(3840, height, 255);
        page.draw(
            &code(KIT),
            (10.3, 10.3),
            Look {
                scale: 1.25,
                ..PLAIN
            },
        );
        assert_eq!(read(&page, Kind::Page), codes, "{height}");
    }
}

/// 120 codes have more corners than are looked at. Those that cannot be read, because a large
/// logo hides too much, also leave thousands of sets of corners to try.
#[test]
fn many_small_codes_do_not_hide_a_large_one() {
    for (count, size, logo) in [(80, 90, 0.0), (80, 66, 0.4), (120, 66, 0.0)] {
        let mut page = Picture::new(1366, 768, 255);
        let in_a_row = 1366 / size;
        for at in 0..count {
            let small = code(&format!("https://example.com/p/{at}"));
            let corner = (at % in_a_row * size, at / in_a_row * size);
            let scale = f64::from(size) / f64::from(small.size() + 8);
            let look = Look {
                scale,
                logo,
                ..PLAIN
            };
            page.draw(&small, (corner.0.into(), corner.1.into()), look);
        }
        let large = code(LINK);
        let scale = 200.0 / f64::from(large.size() + 8);
        page.draw(&large, (600.0, 560.0), Look { scale, ..PLAIN });
        let codes = read(&page, Kind::Page);
        assert!(codes.iter().any(|text| text == LINK), "{count}, {logo}");
    }
}

/// The limits that keep a hostile picture from taking too long. The code is smaller than the
/// patterns around it, so it comes last.
#[test]
fn only_so_many_patterns_and_sets_are_tried() {
    for (count, scale, codes) in [
        // With the 3 of the code, these are 300 and 301 patterns.
        (297, 5, &[KIT][..]),
        (298, 5, &[]),
        // Like those of the code, 16 to 31 pixels wide, so their sets count together. The one of
        // the code comes after about 480 and 510 others with shorter sides.
        (190, 4, &[KIT]),
        (200, 4, &[]),
    ] {
        let mut page = Picture::new(1125, 800, 255);
        for at in 0..count {
            // Only a corner of a code, 7 squares wide, in a place of 9.
            let (left, top) = (at % 25 * 9 * scale, at / 25 * 9 * scale);
            let pixels = (0..7 * scale).flat_map(|y| (0..7 * scale).map(move |x| (x, y)));
            for (x, y) in pixels {
                let from_edge = x.min(y).min(7 * scale - 1 - x.max(y));
                if from_edge / scale != 1 {
                    page.grey[(top + y) * 1125 + left + x] = 0;
                }
            }
        }
        page.draw(&code(KIT), (500.0, 650.0), PLAIN);
        assert_eq!(read(&page, Kind::Page), codes, "{count} of scale {scale}");
    }
}

#[test]
fn a_page_is_only_enlarged_if_nothing_is_found() {
    // Only found when the picture is enlarged.
    let hard = Look {
        scale: 1.25,
        ..PLAIN
    };
    let mut picture = Picture::new(500, 250, 255);
    picture.draw(&code(KIT), (10.3, 10.3), hard);
    assert_eq!(read(&picture, Kind::Page), [KIT]);
    picture.draw(&code("two"), (200.0, 10.0), PLAIN);
    assert_eq!(read(&picture, Kind::Page), ["two"]);
}

#[test]
fn every_code_once() {
    let mut page = Picture::new(700, 300, 255);
    let inverted = Look {
        colours: (255, 0),
        ..PLAIN
    };
    for (text, x, y, look) in [
        ("one", 0.0, 0.0, PLAIN),
        ("two", 120.0, 0.0, inverted),
        ("three", 240.0, 0.0, PLAIN),
        ("one", 360.0, 0.0, inverted),
        ("three", 480.0, 10.0, PLAIN),
        (LINK, 0.0, 120.0, PLAIN),
    ] {
        page.draw(&code(text), (x, y), look);
    }
    let mut codes = read(&page, Kind::Page);
    codes.sort();
    assert_eq!(codes, ["one", LINK, "three", "two"]);
}

#[test]
fn any_bytes() {
    let bytes: Vec<u8> = (0..=255).collect();
    let (mut contents, mut squares) = (bytes.clone(), memory());
    contents.resize(squares.len(), 0);
    let (level, min, max) = (QrCodeEcc::Low, Version::MIN, Version::MAX);
    let code = QrCode::encode_binary(
        &mut contents,
        256,
        &mut squares,
        level,
        min,
        max,
        None,
        true,
    )
    .unwrap();
    let Picture {
        grey,
        width,
        height,
    } = page(&code, PLAIN);
    let codes = read_picture(&grey, width, height, Kind::Page).unwrap();
    let codes: Vec<_> = codes.iter().map(|code| code.as_slice()).collect();
    assert_eq!(codes, [bytes]);
}

/// Reads a code with these bytes and then the start of a link, but not packed as text.
fn read_contents(start: &[u8]) -> Vec<String> {
    let (mut contents, mut work) = ([start, b"otpauth://t"].concat(), memory());
    contents.resize(work.len(), 0);
    let version = Version::new(1);
    let code =
        QrCode::encode_codewords(&mut contents, 19, &mut work, QrCodeEcc::Low, version, None);
    read(&page(&code, PLAIN), Kind::Page)
}

#[test]
fn a_part_of_a_text_is_no_code() {
    // Bytes, 11 of them, after a mark that says nothing (ECI 3).
    assert_eq!(read_contents(&[0x70, 0x34, 0x0b]).len(), 1);
    // The same after the mark of the first of two parts.
    assert_eq!(read_contents(&[0x30, 0x10, 0x04, 11]), [""; 0]);
    // 255 bytes, although the code has only 19.
    assert_eq!(read_contents(&[0x4f, 0xf0]), [""; 0]);
}

#[test]
fn pictures_without_a_code() {
    for kind in [Kind::Page, Kind::Camera] {
        for (width, height) in [
            (0, 0),
            (0, 5),
            (5, 0),
            (1, 1),
            (1, 300),
            (300, 1),
            (2, 3),
            (300, 200),
        ] {
            for grey in [0, 128, 255] {
                let picture = Picture::new(width, height, grey);
                assert_eq!(read(&picture, kind), [""; 0], "{width} x {height}");
            }
        }
    }
}

#[test]
fn wrong_sizes() {
    for (length, width, height) in [
        (0, 1, 1),
        (1, 0, 0),
        (5, 2, 3),
        (7, 2, 3),
        (0, u32::MAX, u32::MAX),
        // 2^32 pixels: 0 in 32 bits.
        (0, 1 << 16, 1 << 16),
        (7681, 7681, 1),
        (7681, 1, 7681),
        (7680 * 4321, 7680, 4321),
    ] {
        for kind in [Kind::Page, Kind::Camera] {
            let result = read_picture(&vec![255; length], width, height, kind);
            assert_eq!(result, Err(Error::TooLarge), "{length}: {width} x {height}");
        }
    }
    let largest = vec![255; 7680 * 4320];
    let result = read_picture(&largest, 4320, 7680, Kind::Page);
    assert_eq!(result, Ok(vec![]));
}

/// Half of them have parts of codes in them, so that they get further than noise does.
#[test]
fn random_pictures_do_no_harm() {
    let mut random = Random(2);
    let codes = [code("a"), code(KIT), code(LINK), code(&export(2))];
    for round in 0..10_000 {
        let (width, height) = (random.below(90) as u32 + 1, random.below(90) as u32 + 1);
        let mut picture = Picture::new(width, height, random.next() as u8);
        if round % 2 == 0 {
            let code = &codes[random.below(4) as usize];
            let (left, top) = (random.below(9) as i32, random.below(9) as i32);
            let scale = random.below(3) as u32 + 1;
            for (at, grey) in (0..).zip(&mut picture.grey) {
                let (x, y) = (at % width / scale, at / width / scale);
                let is_dark = code.get_module(x as i32 - left, y as i32 - top);
                *grey = if is_dark { 20 } else { 230 };
            }
        }
        let one_in = [1, 10, 200, 5000][random.below(4) as usize];
        for grey in &mut picture.grey {
            if random.below(one_in) == 0 {
                *grey = random.next() as u8;
            }
        }
        for kind in [Kind::Page, Kind::Camera] {
            let result = read_picture(&picture.grey, width, height, kind);
            assert!(result.is_ok());
        }
    }
}
