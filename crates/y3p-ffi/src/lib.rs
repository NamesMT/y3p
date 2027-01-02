//! `y3p-client` for the apps. Dart draws the screens, and Kotlin does what Android asks of an app,
//! such as filling in a password, also while no screen of ours was ever started. Both call this
//! library, which is in a process only once, so they share the open vaults (`state.rs`). Here are
//! only conversions: every rule is in `y3p-client` or the core.
//!
//! What crosses is copied by code that others have generated, into memory that it does not clear.
//! So the allocator clears everything that Rust gives back. Strings of Dart and Kotlin stay until
//! these collect them: only what is shown or asked for goes there.

pub mod dart;
#[allow(clippy::all, clippy::restriction, clippy::pedantic, unsafe_code)]
#[rustfmt::skip]
mod frb_generated;
pub mod kotlin;
mod locking;
mod passkeys;
mod problem;
mod settings;
mod state;
pub(crate) mod sync;
#[cfg(test)]
mod tests;

pub use problem::Problem;

#[global_allocator]
static MEMORY: zeroizing_alloc::ZeroAlloc<std::alloc::System> =
    zeroizing_alloc::ZeroAlloc(std::alloc::System);

uniffi::setup_scaffolding!("y3p");
