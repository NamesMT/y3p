//! What the user has chosen for this device.

use crate::Problem;
pub use crate::settings::Settings;
use crate::state;

pub fn settings() -> Result<Settings, Problem> {
    state::settings()
}

/// All of them at once. Before there is a vault, they count only until the app ends.
pub fn change_settings(settings: Settings) -> Result<(), Problem> {
    state::change_settings(settings)
}
