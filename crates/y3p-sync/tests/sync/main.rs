//! Sync as the apps use it, against our real server and the small services of `tools/sync-lab`.
//! They need Node and `pnpm install`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default
)]

mod again;
mod garage;
mod many;
mod mixed;
mod rounds;
mod tools;
