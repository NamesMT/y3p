use crate::values::Hash;

/// Every way a request can fail: the table "Errors" in `spec/sync.md`. No variant has a
/// secret or an id, so none can get into a log.
#[derive(Clone, Copy)]
pub enum Error {
    Origin,
    /// No such request, vault, device or file.
    NotFound,
    /// The path exists, with the methods in this text.
    Method(&'static str),
    /// A limit of time, and the seconds to wait.
    Busy(u64),
    Unauthorized,
    TooLarge,
    Invalid,
    Code,
    Taken,
    NotYours,
    Condition,
    /// Another file is stored: this one, or none.
    Changed(Option<Hash>),
    Full,
    Unavailable,
}

impl Error {
    /// The status and the word of the answer.
    #[must_use]
    pub fn parts(&self) -> (u16, &'static str) {
        match self {
            Self::Origin => (403, "origin"),
            Self::NotFound => (404, "notFound"),
            Self::Method(_) => (405, "method"),
            Self::Busy(_) => (429, "busy"),
            Self::Unauthorized => (401, "unauthorized"),
            Self::TooLarge => (413, "tooLarge"),
            Self::Invalid => (400, "invalid"),
            Self::Code => (403, "code"),
            Self::Taken => (409, "taken"),
            Self::NotYours => (403, "notYours"),
            Self::Condition => (428, "condition"),
            Self::Changed(_) => (412, "changed"),
            Self::Full => (507, "full"),
            Self::Unavailable => (503, "unavailable"),
        }
    }
}

impl From<rusqlite::Error> for Error {
    /// Only the kind of the failure goes to the log: the text of SQLite could name a value.
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error() {
            Some(cause) => crate::log::problem(&format!(
                "the database failed: {:?} ({})",
                cause.code, cause.extended_code
            )),
            None => crate::log::problem("the database has something unexpected"),
        }
        Self::Unavailable
    }
}
