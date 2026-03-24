use anyhow::{Result, anyhow};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};

#[derive(Debug, Eq, PartialEq)]
pub struct Description(String);

impl FromStr for Description {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Ok(Description(s.to_string()))
    }
}

impl Display for Description {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Normalize multi-line text to a single prose line for use in reports.
        let normalized = self
            .0
            .split('\n')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        write!(f, "{normalized}")
    }
}
