//! `y3p-server`: what it does is in the library.

use std::process::ExitCode;

fn main() -> ExitCode {
    y3p_server::commands::run()
}
