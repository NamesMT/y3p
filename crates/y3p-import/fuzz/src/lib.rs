//! What the fuzz targets do with an input. Each function panics if `y3p-import` does
//! something wrong. What it gives says whether the input was accepted, so that a test can
//! show that the seeds reach the code behind every check.

#![forbid(unsafe_code)]

mod pictures;
mod texts;

pub use pictures::{bits, grid, picture};
pub use texts::{file, text};

/// One input. A target accepts it, unless its name starts with `bad_`.
pub struct Seed {
    pub target: &'static str,
    pub name: String,
    pub data: Vec<u8>,
}

/// All seeds of all targets.
pub fn seeds() -> Vec<Seed> {
    let mut seeds = vec![];
    let mut add = |target, name: &str, parts: &[&[u8]]| {
        seeds.push(Seed {
            target,
            name: name.to_owned(),
            data: parts.concat(),
        });
    };
    texts::add_seeds(&mut add);
    pictures::add_seeds(&mut add);
    seeds
}

type Add<'a> = dyn FnMut(&'static str, &str, &[&[u8]]) + 'a;

/// Reads the parts of an input. It never fails: what is not there is zero or empty.
struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn bytes(&mut self, length: usize) -> &'a [u8] {
        let (bytes, rest) = self.0.split_at_checked(length).unwrap_or((self.0, &[]));
        self.0 = rest;
        bytes
    }

    fn byte(&mut self) -> u8 {
        self.bytes(1).first().copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{bits, file, grid, picture, seeds, text};

    #[test]
    fn targets_accept_their_seeds() {
        let mut targets = BTreeMap::new();
        for seed in seeds() {
            let run = match seed.target {
                "text" => text,
                "file" => file,
                "picture" => picture,
                "grid" => grid,
                "bits" => bits,
                other => panic!("no target {other}"),
            };
            let (target, name) = (seed.target, seed.name);
            assert_eq!(
                run(&seed.data),
                !name.starts_with("bad_"),
                "{target} {name}"
            );
            let names: &mut BTreeSet<_> = targets.entry(target).or_default();
            assert!(names.insert(name), "two seeds of {target} with one name");
        }
        assert_eq!(targets.len(), 5);
    }
}
