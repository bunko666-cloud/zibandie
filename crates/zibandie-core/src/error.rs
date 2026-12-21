use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZbdError {
    pub message: String,
}

impl ZbdError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
        }
    }
}

impl fmt::Display for ZbdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ZbdError {}

pub type ZbdResult<T> = Result<T, ZbdError>;
