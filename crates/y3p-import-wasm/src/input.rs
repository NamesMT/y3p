//! What JavaScript gives to the readers. Its size is checked before it is copied, because
//! the memory of an instance never shrinks.

use js_sys::{Uint8Array, Uint8ClampedArray};
use y3p_import::{Error, pixels};
use zeroize::Zeroizing;

use crate::Result;

type Bytes = Zeroizing<Vec<u8>>;

fn empty(capacity: usize) -> Result<Bytes> {
    let mut bytes = Zeroizing::new(Vec::new());
    let reserved = bytes.try_reserve_exact(capacity);
    reserved.map_err(|_| Error::OutOfMemory)?;
    Ok(bytes)
}

fn zeros(length: u32) -> Result<Bytes> {
    let length = usize::try_from(length).map_err(|_| Error::TooLarge)?;
    let mut bytes = empty(length)?;
    bytes.resize(length, 0);
    Ok(bytes)
}

/// Copies at most `limit` bytes.
pub fn bytes(array: &Uint8Array, limit: usize) -> Result<Bytes> {
    let length = array.length();
    if usize::try_from(length).map_or(true, |length| length > limit) {
        return Err(Error::TooLarge.into());
    }
    let mut bytes = zeros(length)?;
    array.copy_to(&mut bytes);
    Ok(bytes)
}

/// Makes RGBA grey.
pub fn picture(rgba: &Uint8ClampedArray, width: u32, height: u32) -> Result<Bytes> {
    let pixels = pixels(width, height)?;
    let stride = width.saturating_mul(4);
    if rgba.length() != stride.saturating_mul(height) {
        return Err(Error::TooLarge.into());
    }
    let mut grey = empty(pixels)?;
    let mut row = zeros(stride)?;
    for start in starts(height, stride) {
        rgba.subarray(start, start.saturating_add(stride))
            .copy_to(&mut row);
        let (pixels, _) = row.as_chunks();
        grey.extend(pixels.iter().map(brightness));
    }
    Ok(grey)
}

/// Takes the rows out of a frame, without what is between them.
pub fn frame(array: &Uint8Array, width: u32, height: u32, stride: u32) -> Result<Bytes> {
    let pixels = pixels(width, height)?;
    // Nothing has to follow the last row.
    let end = starts(height, stride).last().unwrap_or(0);
    let is_whole = end
        .checked_add(width)
        .is_some_and(|end| end <= array.length());
    if stride < width || !is_whole {
        return Err(Error::TooLarge.into());
    }
    let mut grey = empty(pixels)?;
    let mut row = zeros(width)?;
    for start in starts(height, stride) {
        array
            .subarray(start, start.saturating_add(width))
            .copy_to(&mut row);
        grey.extend_from_slice(&row);
    }
    Ok(grey)
}

/// Where each row starts.
fn starts(height: u32, stride: u32) -> impl Iterator<Item = u32> {
    (0..height).map(move |y| y.saturating_mul(stride))
}

/// What can be seen through is white, as on most pages. Otherwise the space around a code
/// in a picture without a background would be black.
fn brightness([red, green, blue, alpha]: &[u8; 4]) -> u8 {
    // At most 255 * 1024 together, and 255 * 256.
    let part = |color: &u8, weight: u32| u32::from(*color).wrapping_mul(weight);
    let sum = part(red, 306)
        .wrapping_add(part(green, 601))
        .wrapping_add(part(blue, 117));
    let darker = !u8::try_from(sum >> 10).unwrap_or(u8::MAX);
    let seen = part(&darker, u32::from(*alpha).wrapping_add(1)) >> 8;
    !u8::try_from(seen).unwrap_or(u8::MAX)
}
