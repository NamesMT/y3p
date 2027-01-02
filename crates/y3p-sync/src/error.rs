use std::fmt;

use y3p_client::Problem;
use y3p_core::DeviceId;

/// Every way a call can fail. None has a secret or a text of the storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The storage, or the way to it.
    Storage {
        problem: Problem,
        /// How long the storage asked to wait.
        wait_ms: u64,
    },
    /// The vault or what is saved here. `NotOpen` if it was locked meanwhile.
    Client(y3p_client::Error),
    /// Somebody called [`Stop::stop`](crate::Stop::stop).
    Stopped,
    /// The vault is not synced, or its access to the server was never asked for.
    NotSynced,
    /// Another storage is used by now, or the vault is synced with another one already.
    Changed,
    /// The vault cannot be joined without the file of this device.
    Unread(DeviceId),
}

impl Error {
    /// What is wrong with the storage.
    pub fn problem(self) -> Option<Problem> {
        match self {
            Self::Storage { problem, .. } => Some(problem),
            _ => None,
        }
    }

    pub(crate) fn is(self, problem: Problem) -> bool {
        self.problem() == Some(problem)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage { problem, .. } => write!(f, "the storage: {problem:?}"),
            Self::Client(error) => error.fmt(f),
            Self::Stopped => f.write_str("stopped"),
            Self::NotSynced => f.write_str("the vault is not synced"),
            Self::Changed => f.write_str("the storage was changed meanwhile"),
            Self::Unread(_) => f.write_str("a file could not be read"),
        }
    }
}

impl std::error::Error for Error {}

impl From<Problem> for Error {
    fn from(problem: Problem) -> Self {
        Self::Storage {
            problem,
            wait_ms: 0,
        }
    }
}

impl From<y3p_client::Error> for Error {
    fn from(error: y3p_client::Error) -> Self {
        Self::Client(error)
    }
}

impl From<y3p_core::Error> for Error {
    fn from(error: y3p_core::Error) -> Self {
        Self::Client(error.into())
    }
}
