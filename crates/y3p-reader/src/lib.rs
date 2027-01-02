//! The only library of the process that reads pictures, links and files of other apps. They can be
//! hostile, so that process never has a vault, its key or its password, and ends after each job.
//!
//! Each function gives an `Answer` of `y3p-import` as bytes. The process with the vaults checks it.

use std::sync::{Mutex, PoisonError};

use y3p_import::{Answer, Error, Kind, read_picture, rows};
use zeroize::Zeroizing;

#[global_allocator]
static MEMORY: zeroizing_alloc::ZeroAlloc<std::alloc::System> =
    zeroizing_alloc::ZeroAlloc(std::alloc::System);

uniffi::setup_scaffolding!("y3p_reader");

/// Setup links, in UTF-8.
#[uniffi::export]
pub fn read_links(text: Vec<u8>) -> Vec<u8> {
    Answer::of_text(&text).write().to_vec()
}

/// A file of another app, or our own export. `password`: that of the file, in UTF-8.
#[uniffi::export]
pub fn read_file(file: Vec<u8>, password: Option<Vec<u8>>) -> Vec<u8> {
    Answer::of_file(&file, password.as_deref()).write().to_vec()
}

/// A picture with one byte of brightness for each pixel.
#[uniffi::export]
pub fn read_photo(grey: Vec<u8>, width: u32, height: u32, wants_kit: bool) -> Vec<u8> {
    Answer::of_picture(&grey, width, height, wants_kit)
        .write()
        .to_vec()
}

/// The codes of the last frame that had some. A process reads the frames of only one scan.
static LAST: Mutex<Vec<Zeroizing<Vec<u8>>>> = Mutex::new(Vec::new());

/// A frame of the camera: its brightness, and how many bytes after the start of a row the next one starts.
/// Nothing if it has no code that the frame before did not have: one stays before the camera for many frames.
#[uniffi::export]
pub fn read_frame(
    frame: Vec<u8>,
    width: u32,
    height: u32,
    stride: u32,
    wants_kit: bool,
) -> Option<Vec<u8>> {
    let grey = rows(&frame, width, height, stride).ok()?;
    let codes = read_picture(&grey, width, height, Kind::Camera).ok()?;
    if codes.is_empty() {
        return None;
    }
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let new: Vec<_> = codes
        .iter()
        .filter(|code| !last.contains(code))
        .cloned()
        .collect();
    *last = codes;
    (!new.is_empty()).then(|| Answer::of_codes(&new, wants_kit).write().to_vec())
}

/// Why Android gave no pixels for a picture.
#[derive(Clone, Copy, uniffi::Enum)]
pub enum NoPicture {
    OtherKind,
    TooLarge,
    Damaged,
}

/// The answer for a picture without pixels.
#[uniffi::export]
pub fn no_picture(why: NoPicture) -> Vec<u8> {
    let error = match why {
        NoPicture::OtherKind => Error::NotRecognised,
        NoPicture::TooLarge => Error::TooLarge,
        NoPicture::Damaged => Error::Damaged,
    };
    Answer::Failed(error).write().to_vec()
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::integer_division)]
mod tests {
    use qrcodegen_no_heap::{QrCode, QrCodeEcc, Version};
    use y3p_import::Answer;

    use super::{read_frame, read_links, read_photo};

    /// A picture with this text, and its side.
    fn drawn(text: &str) -> (Vec<u8>, u32) {
        let [mut work, mut out] = [(); 2].map(|()| vec![0; Version::MAX.buffer_len()]);
        let (from, to, ecc) = (Version::MIN, Version::MAX, QrCodeEcc::Medium);
        let code =
            QrCode::encode_text(text, &mut work, &mut out, ecc, from, to, None, true).unwrap();
        // 4 pixels for each square, and 4 squares of space on each side
        let side = (code.size() + 8) * 4;
        let at = |pixel: i32| pixel / 4 - 4;
        let pixels = (0..side).flat_map(|y| (0..side).map(move |x| (x, y)));
        let grey = pixels.map(|(x, y)| {
            if code.get_module(at(x), at(y)) {
                0
            } else {
                255
            }
        });
        (grey.collect(), side.unsigned_abs())
    }

    #[test]
    fn a_code_counts_once_while_it_stays_before_the_camera() {
        let (grey, side) = drawn("otpauth://totp/A:b?secret=GEZDGNBV");
        let frame = || read_frame(grey.clone(), side, side, side, false);
        let Some(Answer::Codes(codes)) = Answer::read(&frame().unwrap()) else {
            panic!("no codes");
        };
        assert_eq!(codes.len(), 1);
        assert_eq!(frame(), None);
        let blank = vec![255; grey.len()];
        assert_eq!(read_frame(blank, side, side, side, false), None);
        assert_eq!(frame(), None);
        let photo = read_photo(grey.clone(), side, side, false);
        assert!(matches!(Answer::read(&photo), Some(Answer::Codes(codes)) if codes.len() == 1));
        let photo = read_photo(grey, side, side, true);
        let none = Answer::NoKit { has_code: true };
        assert_eq!(Answer::read(&photo), Some(none));
    }

    #[test]
    fn links_are_read() {
        let answer = read_links(b"otpauth://totp/A:b?secret=GEZDGNBV".to_vec());
        assert!(matches!(Answer::read(&answer), Some(Answer::Found(_))));
    }
}
