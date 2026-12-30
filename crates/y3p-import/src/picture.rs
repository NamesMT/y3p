//! Finds QR codes in grey pixels. rxing recognises and decodes the codes. What makes them
//! easier to see is done here, and so are the limits that keep a hostile picture from taking
//! too long.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::iter::{repeat, repeat_n};

use rxing::common::{BitMatrix, DetectorRXingResult, HybridBinarizer};
use rxing::qrcode::cpp_port::decoder::Decode;
use rxing::qrcode::cpp_port::detector::{FindFinderPatterns, GenerateFinderPatternSets, SampleQR};
use rxing::{Binarizer, Luma8Source};
use zeroize::Zeroizing;

use crate::Error;

/// A screen of 8K, also upright.
const MAX_SIDE: u32 = 7680;
const MAX_PIXELS: usize = 7680 * 4320;
/// A screen of 4K. Above it, enlarging takes too long and hundreds of megabytes.
const MAX_PIXELS_TO_ENLARGE: usize = 3840 * 2160;

/// The three large squares in the corners of a code, called finder patterns. Of all patterns
/// in a picture, only the largest are looked at.
const MAX_PATTERNS: usize = 300;
/// How many sets of three patterns of about the same size are tried.
const MAX_SETS_PER_SIZE: usize = 500;

/// What a picture shows. It decides what is tried to find a code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The screen, as it is. There can be several codes.
    Page,
    /// A frame of a camera, or a photo.
    Camera,
}

/// Bytes that are wiped: pixels, or what is in a code.
type Bytes = Zeroizing<Vec<u8>>;

/// How many pixels a picture has. [`Error::TooLarge`] if [`read_picture`] takes none of this
/// size.
pub fn pixels(width: u32, height: u32) -> Result<usize, Error> {
    let pixels = u64::from(width).saturating_mul(height.into());
    match usize::try_from(pixels) {
        Ok(pixels) if pixels <= MAX_PIXELS && width.max(height) <= MAX_SIDE => Ok(pixels),
        _ => Err(Error::TooLarge),
    }
}

/// Finds the QR codes in a picture, and gives what is in each. The same contents come only
/// once. No code is no error: the list is empty. A code that holds only a part of a split text
/// is left out, because the part could look like a whole link.
///
/// `grey` has one byte per pixel, row by row, 0 for black. [`Error::TooLarge`] if its length
/// is not `width` times `height`, if a side is over 7680 pixels, or if there are more pixels
/// than 7680 x 4320.
///
/// **The caller must set a time limit, and stop the module when it is over.** A picture made
/// for it can take more than 20 seconds. A usual one of the same size takes less than two.
///
/// What is in a code is secret, and so is its picture. The result and the changed pictures
/// made here are wiped. What rxing makes is not, and cannot be wiped from here: the picture
/// in black and white, the squares of each code, and its contents before and after errors
/// are corrected stay in freed memory. So the module must be thrown away after each use.
pub fn read_picture(
    grey: &[u8],
    width: u32,
    height: u32,
    kind: Kind,
) -> Result<Vec<Zeroizing<Vec<u8>>>, Error> {
    if grey.len() != pixels(width, height)? {
        return Err(Error::TooLarge);
    }
    if grey.is_empty() {
        return Ok(Vec::new());
    }
    let width = usize::try_from(width).map_err(|_| Error::TooLarge)?;
    Ok(match kind {
        Kind::Page => read_page(grey, width),
        Kind::Camera => read_photo(grey, width),
    })
}

/// Codes on a page are sharp, but small, light on dark, or pale. Each of the first steps can
/// find a code that the others miss, so all of them run.
fn read_page(grey: &[u8], width: usize) -> Vec<Bytes> {
    let mut codes = Vec::new();
    let inverted = inverted(grey);
    for black in [black_by_blocks, black_by_one_threshold] {
        read_codes(black(grey, width), &mut codes);
        read_codes(black(&inverted, width), &mut codes);
    }
    if codes.is_empty() && grey.len() <= MAX_PIXELS_TO_ENLARGE {
        let (large, width) = enlarged(grey, width);
        read_codes(
            black_by_blocks(&sharpened(&large, width), width),
            &mut codes,
        );
        read_codes(black_by_blocks(&self::inverted(&large), width), &mut codes);
    }
    codes
}

/// A code before a camera is large, but blurred and in uneven light. There is only one, so
/// the first step that finds something is the last.
fn read_photo(grey: &[u8], width: usize) -> Vec<Bytes> {
    let steps: [&dyn Fn() -> Option<BitMatrix>; 4] = [
        &|| black_by_surroundings(grey, width),
        &|| black_by_blocks(grey, width),
        &|| black_by_blocks(&sharpened(grey, width), width),
        // Mixes the light pixels of a screen with the dark gaps between them.
        &|| {
            let (small, width) = halved(grey, width);
            black_by_one_threshold(&small, width)
        },
    ];
    let mut codes = Vec::new();
    for black in steps {
        read_codes(black(), &mut codes);
        if !codes.is_empty() {
            break;
        }
    }
    codes
}

/// Adds the codes that are not in the list yet.
fn read_codes(black: Option<BitMatrix>, codes: &mut Vec<Bytes>) {
    let Some(black) = black else { return };
    // Thorough, and patterns of any size.
    let mut patterns = FindFinderPatterns(&black, true, 0);
    // rxing gives them from top to bottom. Without the order, a crowd of small ones could
    // hide a large code below.
    patterns.sort_by_key(|pattern| Reverse(pattern.size));
    patterns.truncate(MAX_PATTERNS);

    let mut used = Vec::new();
    // Counts the sets for each doubling of the size. The sets with the shortest sides come
    // first, so with one count for all, small codes would hide a large one here too.
    let mut tried = BTreeMap::new();
    for set in GenerateFinderPatternSets(&mut patterns) {
        let corners = [set.bl, set.tl, set.tr];
        if corners.iter().any(|corner| used.contains(corner)) {
            continue;
        }
        let size = corners.iter().map(|corner| corner.size).max();
        let tried = tried.entry(size.and_then(i32::checked_ilog2)).or_insert(0);
        if *tried >= MAX_SETS_PER_SIZE {
            continue;
        }
        *tried = tried.saturating_add(1);

        let Ok(squares) = SampleQR(&black, &set) else {
            continue;
        };
        let Ok(result) = Decode(squares.getBits()) else {
            continue;
        };
        // A text can be split into several codes, and a part of a link can look like a whole one.
        if !result.isValid() || result.structuredAppend().count > 1 {
            continue;
        }
        used.extend(corners);
        let code = Zeroizing::new(result.content().bytes().to_vec());
        if !codes.contains(&code) {
            codes.push(code);
        }
    }
}

/// Black is what is dark for its place, by the contrast in blocks of 8 x 8 pixels.
fn black_by_blocks(grey: &[u8], width: usize) -> Option<BitMatrix> {
    let (width, height) = size(grey, width)?;
    let source = Luma8Source::new_with_slice(grey, width, height).ok()?;
    let binarizer = HybridBinarizer::new(source);
    binarizer.get_black_matrix().ok().cloned()
}

/// Black is what is below one threshold for the whole picture, the one that divides its
/// greys best into two groups (Otsu's method).
fn black_by_one_threshold(grey: &[u8], width: usize) -> Option<BitMatrix> {
    let mut counts = [0_u32; 256];
    for pixel in grey {
        let count = counts.get_mut(usize::from(*pixel))?;
        *count = count.saturating_add(1);
    }
    let counts = || (0..=u8::MAX).zip(counts.map(f64::from));
    let total: f64 = counts().map(|(_, count)| count).sum();
    let light: f64 = counts().map(|(grey, count)| f64::from(grey) * count).sum();

    let (mut dark_total, mut dark_light) = (0.0, 0.0);
    // Between two greys that are in the picture, all thresholds are as good: the middle.
    let (mut best, mut first, mut last) = (0.0, 0, 0);
    for (grey, count) in counts() {
        dark_total += count;
        dark_light += f64::from(grey) * count;
        let rest = total - dark_total;
        if dark_total == 0.0 || rest == 0.0 {
            continue;
        }
        let distance = (light - dark_light) / rest - dark_light / dark_total;
        let quality = distance * distance * dark_total * rest;
        if quality > best {
            (best, first) = (quality, grey);
        }
        if quality >= best {
            last = grey;
        }
    }
    let threshold = first.midpoint(last);
    let (columns, rows) = size(grey, width)?;
    let mut black = BitMatrix::new(columns, rows).ok()?;
    for (y, row) in (0..).zip(grey.chunks_exact(width)) {
        for (x, pixel) in (0..).zip(row) {
            if *pixel <= threshold {
                black.set(x, y);
            }
        }
    }
    Some(black)
}

/// Black is what is darker than the mean of the large square around it.
fn black_by_surroundings(grey: &[u8], width: usize) -> Option<BitMatrix> {
    let (columns, height) = size(grey, width)?;
    let mut black = BitMatrix::new(columns, height).ok()?;
    let rows: Vec<_> = grey.chunks_exact(width).collect();
    let row_at = |y: Option<usize>| y.and_then(|y| rows.get(y)).copied().unwrap_or_default();
    // How far the square reaches to each side.
    let reach = (width.min(rows.len()) >> 4).max(12);
    let widths: Vec<_> = sums_around(&vec![1; width], reach).collect();
    let heights: Vec<_> = sums_around(&vec![1; rows.len()], reach).collect();

    // The sum of each column from the upper to the lower edge of the square.
    let mut columns = Zeroizing::new(vec![0_u32; width]);
    for row in rows.iter().take(reach) {
        for (sum, pixel) in columns.iter_mut().zip(*row) {
            *sum = sum.saturating_add(u32::from(*pixel));
        }
    }
    for (at, (row, height)) in rows.iter().zip(heights).enumerate() {
        let entering = row_at(at.checked_add(reach));
        for (sum, pixel) in columns.iter_mut().zip(entering) {
            *sum = sum.saturating_add(u32::from(*pixel));
        }
        let leaving = row_at(at.checked_sub(reach.saturating_add(1)));
        for (sum, pixel) in columns.iter_mut().zip(leaving) {
            *sum = sum.saturating_sub(u32::from(*pixel));
        }
        let y = u32::try_from(at).ok()?;
        let around = sums_around(&columns, reach).zip(&widths);
        for ((x, pixel), (sum, width)) in (0..).zip(*row).zip(around) {
            // 4% and 3 steps darker, so that an even area is not black.
            let area = u64::from(width.saturating_mul(height));
            let pixel = u64::from(*pixel).saturating_add(3).saturating_mul(100);
            if pixel.saturating_mul(area) < u64::from(sum).saturating_mul(96) {
                black.set(x, y);
            }
        }
    }
    Some(black)
}

/// For each number, the sum of those that are at most `reach` places away.
fn sums_around(numbers: &[u32], reach: usize) -> impl Iterator<Item = u32> {
    let start = numbers.iter().take(reach).sum();
    let entering = numbers.iter().skip(reach).chain(repeat(&0));
    let leaving = repeat_n(&0, reach.saturating_add(1)).chain(numbers);
    let changes = entering.zip(leaving).take(numbers.len());
    changes.scan(start, |sum: &mut u32, (entering, leaving)| {
        *sum = sum.saturating_add(*entering).saturating_sub(*leaving);
        Some(*sum)
    })
}

/// The width and height as rxing takes them.
fn size(grey: &[u8], width: usize) -> Option<(u32, u32)> {
    let height = grey.len().checked_div(width)?;
    Some((width.try_into().ok()?, height.try_into().ok()?))
}

fn inverted(grey: &[u8]) -> Bytes {
    grey.iter().map(|pixel| !pixel).collect::<Vec<_>>().into()
}

/// Twice as wide and high, and the new width. The steps between the pixels become softer.
fn enlarged(grey: &[u8], width: usize) -> (Bytes, usize) {
    let mut large = Zeroizing::new(Vec::with_capacity(grey.len().saturating_mul(4)));
    // Each new pixel lies in an old one, but nearer to one of its neighbours.
    let mix = |near: u16, far: u16| near.saturating_mul(3).saturating_add(far);
    for rows in padded(grey.chunks_exact(width), 1).windows(3) {
        let [above, row, below] = rows else { continue };
        for other in [above, below] {
            let pixels = row.iter().zip(*other);
            let line = pixels.map(|(near, far)| mix((*near).into(), (*far).into()));
            for pixels in Zeroizing::new(padded(line, 1)).windows(3) {
                let [left, pixel, right] = pixels else {
                    continue;
                };
                large.extend([left, right].map(|other| byte(mix(*pixel, *other) >> 4)));
            }
        }
    }
    (large, width.saturating_mul(2))
}

/// Half as wide and high, and the new width. An odd row or column at the end is left out.
fn halved(grey: &[u8], width: usize) -> (Bytes, usize) {
    let mut small = Zeroizing::new(Vec::with_capacity(grey.len() >> 2));
    let rows: Vec<_> = grey.chunks_exact(width).collect();
    let (pairs, _) = rows.as_chunks::<2>();
    for [upper, lower] in pairs {
        let (upper, _) = upper.as_chunks::<2>();
        let (lower, _) = lower.as_chunks::<2>();
        for ([a, b], [c, d]) in upper.iter().zip(lower) {
            let sum: u16 = [a, b, c, d].map(|pixel| u16::from(*pixel)).iter().sum();
            small.push(byte(sum >> 2));
        }
    }
    (small, width >> 1)
}

/// Makes the difference between each pixel and what is around it 2.5 times as large.
fn sharpened(grey: &[u8], width: usize) -> Bytes {
    // Sums of 5 neighbours, the nearest ones count most. All weights are 16 together.
    let blend = |[a, b, c, d, e]: [u16; 5]| {
        let near = b.saturating_add(d).saturating_mul(4);
        let sum = a.saturating_add(e).saturating_add(near);
        sum.saturating_add(c.saturating_mul(6))
    };
    let mut sharp = Zeroizing::new(Vec::with_capacity(grey.len()));
    let rows = padded(grey.chunks_exact(width), 2);
    for rows in rows.windows(5) {
        let [a, b, row, d, e] = rows else { continue };
        let columns = a.iter().zip(*b).zip(*row).zip(*d).zip(*e);
        let columns =
            columns.map(|((((a, b), c), d), e)| blend([*a, *b, *c, *d, *e].map(u16::from)));
        let line = Zeroizing::new(padded(columns, 2));
        for (pixel, sums) in row.iter().zip(line.windows(5)) {
            let Ok(sums) = <[u16; 5]>::try_from(sums) else {
                continue;
            };
            let pixel = i32::from(*pixel);
            let difference = pixel.saturating_sub(i32::from(blend(sums) >> 8));
            let more = difference.saturating_mul(3) >> 1;
            let sharper = pixel.saturating_add(more).clamp(0, 255);
            sharp.push(u8::try_from(sharper).unwrap_or(0));
        }
    }
    sharp
}

/// The items, with the first and the last one repeated at the ends.
fn padded<T: Copy>(items: impl ExactSizeIterator<Item = T>, by: usize) -> Vec<T> {
    // The right size from the start, so that no copy is left behind.
    let length = items.len().saturating_add(by.saturating_mul(2));
    let mut all = Vec::with_capacity(length);
    for item in items {
        if all.is_empty() {
            all.extend(repeat_n(item, by));
        }
        all.push(item);
    }
    if let Some(last) = all.last().copied() {
        all.extend(repeat_n(last, by));
    }
    all
}

fn byte(number: u16) -> u8 {
    u8::try_from(number).unwrap_or(u8::MAX)
}
