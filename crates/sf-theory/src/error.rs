use std::fmt;

/// Everything that can go wrong in this crate. Every fallible function returns this,
/// so a caller (for example an assistant tool) can turn any failure into a clear message
/// instead of a crash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TheoryError {
    /// Text that could not be read as a note, interval, scale or chord.
    Parse {
        /// What was being parsed, such as "note" or "chord symbol".
        kind: &'static str,
        input: String,
        reason: String,
    },
    /// A value that falls outside what MIDI (0 to 127) or the type allows.
    OutOfRange(String),
    /// An argument that makes no sense, such as a grid of zero.
    Invalid(String),
}

impl TheoryError {
    pub(crate) fn parse(kind: &'static str, input: &str, reason: impl Into<String>) -> Self {
        TheoryError::Parse { kind, input: input.to_string(), reason: reason.into() }
    }
}

impl fmt::Display for TheoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TheoryError::Parse { kind, input, reason } => {
                write!(f, "cannot read {input:?} as a {kind}: {reason}")
            }
            TheoryError::OutOfRange(message) | TheoryError::Invalid(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for TheoryError {}

pub type Result<T> = std::result::Result<T, TheoryError>;
