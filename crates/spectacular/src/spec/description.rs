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
