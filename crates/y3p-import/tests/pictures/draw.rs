//! Draws the pictures: what a browser makes of a code on a page, and what a camera makes of
//! one on a screen or on paper. Everything in them is invented.

use qrcodegen_no_heap::QrCode;

/// Random numbers that are the same in every run.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        // SplitMix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, end: u64) -> u64 {
        self.next() % end
    }

    /// From 0 to 1.
    pub fn part(&mut self) -> f64 {
        self.below(1 << 32) as f64 / (1_u64 << 32) as f64
    }
}

pub struct Picture {
    pub grey: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// How a page shows a code.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// Pixels of the screen for each small square of the code.
    pub scale: f64,
    /// The grey of the squares, and of the space between and around them.
    pub colours: (u8, u8),
    /// How many squares wide the space around the code is.
    pub margin: f64,
    /// Round dots instead of squares, but not in the corners.
    pub dots: bool,
    /// How wide the picture over the middle is, as a part of the code.
    pub logo: f64,
}

pub const PLAIN: Look = Look {
    scale: 3.0,
    colours: (0, 255),
    margin: 4.0,
    dots: false,
    logo: 0.0,
};

impl Picture {
    pub fn new(width: u32, height: u32, grey: u8) -> Self {
        Self {
            grey: vec![grey; (width * height) as usize],
            width,
            height,
        }
    }

    /// Draws a code, with the corner of the space around it at `x` and `y`.
    pub fn draw(&mut self, code: &QrCode, (x, y): (f64, f64), look: Look) {
        let size = f64::from(code.size());
        let is_dark = |x: f64, y: f64| {
            let middle = size / 2.0;
            let from_middle = (x - middle).abs().max((y - middle).abs());
            let logo = size * look.logo / 2.0;
            if from_middle < logo {
                return from_middle < logo * 0.8;
            }
            let is_corner = (x.min(size - x) < 7.0) && (y.min(size - y) < 7.0);
            let from_centre = (x.fract() - 0.5).hypot(y.fract() - 0.5);
            is_dark(code, x, y) && (!look.dots || is_corner || from_centre < 0.5)
        };
        let (dark, light) = look.colours;
        let end = size + 2.0 * look.margin;
        let pixels = |start: f64| start as u32..(start + end * look.scale).ceil() as u32;
        for (row, column) in pixels(y).flat_map(|row| pixels(x).map(move |column| (row, column))) {
            let grey = &mut self.grey[(row * self.width + column) as usize];
            *grey = mean(|across, down| {
                let x = (f64::from(column) + across - x) / look.scale;
                let y = (f64::from(row) + down - y) / look.scale;
                if !(0.0..end).contains(&x) || !(0.0..end).contains(&y) {
                    f64::from(*grey)
                } else if is_dark(x - look.margin, y - look.margin) {
                    f64::from(dark)
                } else {
                    f64::from(light)
                }
            })
            .round() as u8;
        }
    }
}

/// A picture with nothing but this code.
pub fn page(code: &QrCode, look: Look) -> Picture {
    // Codes on a page rarely begin at a whole pixel.
    let around = 10.3;
    let size = (f64::from(code.size()) + 2.0 * look.margin) * look.scale;
    let size = (size + 2.0 * around).ceil() as u32;
    let mut picture = Picture::new(size, size, look.colours.1);
    picture.draw(code, (around, around), look);
    picture
}

/// How a camera sees a code.
#[derive(Clone, Copy)]
pub struct Shot {
    pub scale: f64,
    /// Radians.
    pub roll: f64,
    /// How much nearer the right and the lower edge of the picture are than the middle.
    pub tilt: (f64, f64),
    /// How often neighbouring pixels are mixed.
    pub blur: usize,
    /// How far a grey is from the right one.
    pub noise: f64,
    /// The light on the left, and on the right.
    pub light: (f64, f64),
    /// How dark the gaps between the pixels of a screen are.
    pub gaps: f64,
}

pub const STEADY: Shot = Shot {
    scale: 3.5,
    roll: 0.1,
    tilt: (0.05, -0.05),
    blur: 2,
    noise: 6.0,
    light: (0.9, 0.7),
    gaps: 0.0,
};

/// What a camera of 400 x 300 pixels makes of a code on white in a dim room.
pub fn photo(code: &QrCode, shot: Shot, random: &mut Random) -> Picture {
    let (width, height) = (400_u32, 300_u32);
    let (sin, cos) = shot.roll.sin_cos();
    let half = f64::from(code.size()) / 2.0;
    let light = |column: f64| {
        let (left, right) = shot.light;
        left + (right - left) * column / f64::from(width)
    };
    let grey = (0..width * height).map(|at| {
        let (column, row) = (f64::from(at % width), f64::from(at / width));
        let seen = mean(|across, down| {
            let x = column + across - f64::from(width) / 2.0;
            let y = row + down - f64::from(height) / 2.0;
            let nearer = 1.0
                + shot.tilt.0 * x / f64::from(width / 2)
                + shot.tilt.1 * y / f64::from(height / 2);
            let scale = shot.scale * nearer;
            let (x, y) = ((x * cos + y * sin) / scale, (y * cos - x * sin) / scale);
            if x.abs().max(y.abs()) > half + 6.0 {
                0.3
            } else if is_dark(code, x + half, y + half) {
                0.08
            } else {
                1.0
            }
        });
        let is_gap = at % width % 3 == 0 || at / width % 3 == 0;
        let gap = if is_gap { 1.0 - shot.gaps } else { 1.0 };
        seen * gap * light(column) * 255.0
    });
    let mut grey: Vec<f64> = grey.collect();
    for _ in 0..shot.blur {
        for step in [1, width as usize] {
            let old = grey.clone();
            let old = |at: Option<usize>| at.and_then(|at| old.get(at)).copied();
            for (at, grey) in grey.iter_mut().enumerate() {
                let before = old(at.checked_sub(step)).unwrap_or(*grey);
                let after = old(at.checked_add(step)).unwrap_or(*grey);
                *grey = (before + 2.0 * *grey + after) / 4.0;
            }
        }
    }
    let mut noise = || (random.part() + random.part() - 1.0) * 2.0 * shot.noise;
    Picture {
        grey: grey.iter().map(|grey| (grey + noise()) as u8).collect(),
        width,
        height,
    }
}

fn is_dark(code: &QrCode, x: f64, y: f64) -> bool {
    code.get_module(x.floor() as i32, y.floor() as i32)
}

/// The mean over a pixel, from 16 points in it.
fn mean(grey: impl Fn(f64, f64) -> f64) -> f64 {
    let points = [0.125, 0.375, 0.625, 0.875];
    let points = points.iter().flat_map(|y| points.map(|x| (x, *y)));
    points.map(|(x, y)| grey(x, y)).sum::<f64>() / 16.0
}
