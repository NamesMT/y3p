//! Several devices with one vault, with everything that can go wrong between them, and an
//! oracle that knows outside the core which edits every device has seen.
//!
//! A run is one seed of a profile. It is the same every time. To repeat one, for many, or
//! for as many as fit in a time:
//!
//! ```sh
//! Y3P_SIM=<first seed>:<count> cargo nextest run -p y3p-core --test simulator <profile>
//! Y3P_SIM=<first seed>:<seconds>s cargo nextest run -p y3p-core --test simulator <profile>
//! ```
//!
//! A run that fails prints its steps, and with a time it is the last one. With
//! `--success-output final`, each profile also says how many seeds it ran.
//!
//! The runs take shortcuts (`take_shortcuts`): small padding, no Argon2id, and each body
//! is decoded once. Unit tests have the real ones.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::panic,
    clippy::unwrap_used
)]

#[path = "simulator/client.rs"]
mod client;
#[path = "simulator/end.rs"]
mod end;
#[path = "simulator/fresh.rs"]
mod fresh;
#[path = "simulator/locks.rs"]
mod locks;
#[path = "simulator/moves.rs"]
mod moves;
#[path = "simulator/oracle.rs"]
mod oracle;
#[path = "simulator/profiles.rs"]
mod profiles;
#[path = "simulator/stories.rs"]
mod stories;
#[path = "simulator/user.rs"]
mod user;
#[path = "simulator/world.rs"]
mod world;

use std::collections::BTreeMap;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::profiles::Profile;
use crate::world::World;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// How many seeds each profile runs. WebAssembly gets only a few, because it is slower.
const SEEDS: u64 = if cfg!(target_arch = "wasm32") { 2 } else { 180 };

/// How often each thing happened.
type Counts = BTreeMap<&'static str, u32>;

/// For how long a profile runs seeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Length {
    Seeds(u64),
    Seconds(u64),
}

/// The first seed and the length, from `<first seed>:<count>` or `<first seed>:<seconds>s`.
fn parse(text: &str) -> Option<(u64, Length)> {
    let (first, length) = text.split_once(':')?;
    let length = match length.strip_suffix('s') {
        Some(seconds) => Length::Seconds(seconds.parse().ok()?),
        None => Length::Seeds(length.parse().ok()?),
    };
    Some((first.parse().ok()?, length))
}

/// What became of the seeds that ran.
#[derive(Default)]
struct Ran {
    seeds: u64,
    failed: Vec<u64>,
    counts: Counts,
}

impl Ran {
    fn add(&mut self, counts: Counts) {
        for (what, count) in counts {
            *self.counts.entry(what).or_default() += count;
        }
    }
}

/// Runs seeds in order on all cores. With `is_over`, it runs until that is true or a seed
/// has failed, and no seed before the last one is left out.
fn run_seeds(
    seeds: Range<u64>,
    is_over: Option<&(dyn Fn() -> bool + Sync)>,
    run: impl Fn(u64) -> Option<Counts> + Sync,
) -> Ran {
    let threads = if cfg!(target_arch = "wasm32") {
        1
    } else {
        std::thread::available_parallelism().map_or(1, usize::from)
    };
    let (next, has_failed) = (AtomicU64::new(seeds.start), AtomicBool::new(false));
    let work = || {
        let mut ran = Ran::default();
        // Asks before it takes a seed: each seed that is taken runs.
        while !is_over.is_some_and(|is_over| has_failed.load(Ordering::Relaxed) || is_over()) {
            let seed = next.fetch_add(1, Ordering::Relaxed);
            if seed >= seeds.end {
                break;
            }
            ran.seeds += 1;
            if let Some(counts) = run(seed) {
                ran.add(counts);
            } else {
                has_failed.store(true, Ordering::Relaxed);
                ran.failed.push(seed);
            }
        }
        ran
    };
    if threads == 1 {
        return work();
    }
    let mut all = Ran::default();
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        for thread in threads {
            let ran = thread.join().unwrap();
            all.seeds += ran.seeds;
            all.failed.extend(ran.failed);
            all.add(ran.counts);
        }
    });
    all.failed.sort_unstable();
    all
}

fn simulate(profile: &'static Profile) {
    simulate_with(profile, |seed| user::run(profile, seed));
}

fn simulate_with(profile: &'static Profile, run: impl Fn(u64) -> World + Sync) {
    let (first, length) = std::env::var("Y3P_SIM").map_or((0, Length::Seeds(SEEDS)), |text| {
        parse(&text).unwrap_or_else(|| {
            panic!("Y3P_SIM is <first seed>:<count> or <first seed>:<seconds>s, not {text}")
        })
    });
    let run = |seed| {
        let run = AssertUnwindSafe(|| run(seed).oracle.counts().clone());
        catch_unwind(run).ok()
    };
    let ran = match length {
        Length::Seeds(count) => run_seeds(first..first + count, None, run),
        Length::Seconds(seconds) => {
            let end = Instant::now() + Duration::from_secs(seconds);
            run_seeds(first..u64::MAX, Some(&|| Instant::now() >= end), run)
        }
    };
    let Ran {
        seeds,
        failed,
        counts,
    } = ran;
    let name = profile.name;
    println!(
        "{name}: {seeds} seeds from {first}, {} failed",
        failed.len()
    );
    for (what, count) in &counts {
        println!("  {count:6}  {what}");
    }
    assert!(
        failed.is_empty(),
        "{name}: {} of {seeds} seeds failed: {failed:?}",
        failed.len()
    );
    assert!(seeds > 0, "{name}: no seed ran");
    if let Length::Seeds(count) = length {
        assert_eq!(seeds, count, "{name}: seeds were left out");
    }
    if seeds >= SEEDS && SEEDS >= 100 {
        for what in profile.expects {
            assert!(counts.contains_key(what), "{name}: no {what}");
        }
    }
}

#[test]
fn every_seed_runs_once() {
    let run = |seed| (seed % 10 != 3).then(|| Counts::from([("odd", (seed % 2) as u32)]));
    let ran = run_seeds(5..105, None, run);
    assert_eq!(ran.seeds, 100);
    assert_eq!(ran.failed, [13, 23, 33, 43, 53, 63, 73, 83, 93, 103]);
    assert_eq!(ran.counts, Counts::from([("odd", 40)]));
}

#[test]
fn timed_run_leaves_no_seed_out() {
    let (time, seen) = (AtomicU64::new(0), Mutex::new(vec![]));
    let is_over = || time.fetch_add(1, Ordering::Relaxed) >= 100;
    let run = |seed| {
        seen.lock().unwrap().push(seed);
        Some(Counts::new())
    };
    let ran = run_seeds(7..u64::MAX, Some(&is_over), run);
    let mut seen = seen.into_inner().unwrap();
    seen.sort_unstable();
    assert_eq!(ran.seeds, 100);
    assert_eq!(seen, Vec::from_iter(7..107));
}

#[test]
fn failed_seed_ends_a_timed_run() {
    let run = |seed| (seed != 50).then(Counts::new);
    let ran = run_seeds(0..u64::MAX, Some(&|| false), run);
    assert_eq!(ran.failed, [50]);
    assert!(ran.seeds > 50);
}

#[test]
fn length_is_a_count_or_a_time() {
    assert_eq!(parse("12:34"), Some((12, Length::Seeds(34))));
    assert_eq!(parse("12:34s"), Some((12, Length::Seconds(34))));
    for wrong in ["", "12", "12:", "12:s", ":34", "12:34m", "12:3:4", "-1:5"] {
        assert_eq!(parse(wrong), None, "{wrong}");
    }
}

macro_rules! profiles {
    ($($test:ident: $profile:ident,)*) => {
        $(
            #[test]
            fn $test() {
                simulate(&profiles::$profile);
            }
        )*
    };
}

profiles! {
    edits: EDITS,
    tabs: TABS,
    storage: STORAGE,
    copies: COPIES,
    backups: BACKUPS,
    removals: REMOVALS,
    removed_copies: REMOVED_COPIES,
    clocks: CLOCKS,
    large: LARGE,
    settings: SETTINGS,
    locks: LOCKS,
    uploads: UPLOADS,
    moves: MOVES,
    moves_and_removals: MOVES_AND_REMOVALS,
    conditions: CONDITIONS,
    everything: EVERYTHING,
}

#[test]
fn fresh_keys() {
    simulate_with(&profiles::FRESH_KEYS, fresh::run);
}
