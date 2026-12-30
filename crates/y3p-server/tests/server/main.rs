//! The server as a client sees it: every test talks to it over a real connection.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::panic_in_result_fn,
    clippy::string_slice,
    clippy::unwrap_used
)]

mod access;
mod again;
#[cfg(unix)]
mod commands;
mod files;
mod limits;
#[cfg(unix)]
mod process;
mod slow;
mod table;
mod tools;
