use anyhow::{Result, anyhow};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};
use winnow::combinator::seq;
use winnow::combinator::{alt, opt};
use winnow::{Parser, error::ContextError};
use winnow::{combinator::repeat, token::rest};

#[derive(Debug, Eq, PartialEq)]
pub struct Stream(String);
impl Default for Stream {
    fn default() -> Self {
        Self(String::new())
    }
}

impl Stream {
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

fn stream(s: &mut &str) -> winnow::Result<Stream> {
    rest.map(|s: &str| Stream(s.to_string())).parse_next(s)
}

impl FromStr for Stream {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        stream.parse(s).map_err(|e| anyhow!("{e}"))
    }
}
