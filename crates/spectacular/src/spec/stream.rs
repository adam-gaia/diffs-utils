use anyhow::anyhow;
use std::{fmt::Display, str::FromStr};

#[derive(Debug, Eq, PartialEq)]
pub struct Stream(String);

impl Default for Stream {
    fn default() -> Self {
        Self(String::new())
    }
}

impl Display for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Stream {
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

impl From<String> for Stream {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl FromStr for Stream {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Ok(Self(s.to_string()))
    }
}
