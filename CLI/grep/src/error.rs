use std::fmt;

// ─────────────────────────── GrepError ────────────────────────────────────

#[derive(Debug)]
pub enum GrepError {
    Io(std::io::Error),
    Regex(regex::Error),
    InvalidArgs(String),
}

impl fmt::Display for GrepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GrepError::Io(e) => write!(f, "I/O error: {}", e),
            GrepError::Regex(e) => write!(f, "Invalid regex pattern: {}", e),
            GrepError::InvalidArgs(msg) => write!(f, "Invalid argument: {}", msg),
        }
    }
}

impl From<std::io::Error> for GrepError {
    fn from(e: std::io::Error) -> Self {
        GrepError::Io(e)
    }
}

impl From<regex::Error> for GrepError {
    fn from(e: regex::Error) -> Self {
        GrepError::Regex(e)
    }
}
