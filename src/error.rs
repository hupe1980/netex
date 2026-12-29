//! Errors of checking and reading.

use std::{fmt, io, path::PathBuf};

use crate::{Rule, xml::shorten};

/// Why a delivery could not be checked or read.
///
/// In a check, what is wrong inside the delivery is a [`Finding`](crate::Finding), not an error.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The delivery could not be opened.
    #[non_exhaustive]
    Open {
        /// The delivery.
        path: PathBuf,
        /// Why.
        error: io::Error,
    },
    /// The archive is damaged or ambiguous.
    #[non_exhaustive]
    Archive {
        /// The archive.
        path: PathBuf,
        /// Why.
        reason: String,
    },
    /// The delivery holds no XML document, or nothing in its documents that could be checked.
    #[non_exhaustive]
    Empty {
        /// The delivery.
        path: PathBuf,
    },
    /// The delivery exceeds a limit.
    #[non_exhaustive]
    Limit {
        /// What there is too much of.
        what: &'static str,
        /// The limit.
        limit: usize,
    },
    /// While reading: a document could not be read to the end. The iterator continues with the next document.
    #[non_exhaustive]
    Unreadable {
        /// The name of the document inside the delivery.
        document: String,
        /// The line, from 1; 0 if it is not known.
        line: u64,
        /// The character on the line, from 1.
        column: u64,
        /// Why.
        reason: String,
    },
    /// While reading: a value is present but malformed.
    #[non_exhaustive]
    Invalid {
        /// Kind and identifier of the element.
        element: String,
        /// The value, shortened if it is long.
        value: String,
        /// What was expected.
        expected: &'static str,
    },
    /// The days on which a journey runs cannot be determined; see [`Calendar`](crate::Calendar).
    #[non_exhaustive]
    NoDays {
        /// Kind and identifier of the element.
        element: String,
        /// Why.
        reason: String,
    },
    /// The rule cannot be allowed.
    NotAllowable(Rule),
    /// The function given to [`Check::on_progress`](crate::Check::on_progress) ended the check.
    Stopped,
    /// A thread failed. This is a bug in this crate; please report it.
    Failed,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Archive { path, reason } => {
                write!(f, "{}: the archive cannot be read: {reason}", path.display())
            }
            Self::Empty { path } => write!(f, "{}: there is no NeTEx object in it", path.display()),
            Self::Limit { what, limit } => {
                write!(f, "there are more than {limit} {what}, which is the limit")
            }
            Self::Unreadable { document, line: 0, reason, .. } => write!(f, "{document}: {reason}"),
            Self::Unreadable { document, line, column, reason } => {
                write!(f, "{document}:{line}:{column}: {reason}")
            }
            Self::Invalid { element, value, expected } => {
                write!(f, "{element}: {value:?} is not {expected}")
            }
            Self::NoDays { element, reason } => write!(f, "the days of {element} are not known: {reason}"),
            Self::NotAllowable(rule) => {
                write!(f, "{rule} cannot be allowed: what was not read cannot be accepted")
            }
            Self::Stopped => f.write_str("the check was stopped"),
            Self::Failed => f.write_str("a thread failed; this is a fault of netex, please report it"),
        }
    }
}

impl Error {
    pub(crate) fn invalid(element: &str, value: &str, expected: &'static str) -> Self {
        Self::Invalid { element: element.to_owned(), value: shorten(value).into_owned(), expected }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Open { error, .. } => Some(error),
            _ => None,
        }
    }
}
