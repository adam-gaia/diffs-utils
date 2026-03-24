use anyhow::{Result, anyhow};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};

#[derive(Debug, Eq, PartialEq, Deserialize)]
pub struct EnvVars(HashMap<String, String>);

impl EnvVars {
    pub fn from_tuples(tuples: &[(&str, &str)]) -> Self {
        Self(
            tuples
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    }

    pub fn from_map(map: HashMap<String, String>) -> Self {
        Self(map)
    }

    pub fn inner_iter<'a>(&'a self) -> impl Iterator<Item = (&'a String, &'a String)> {
        self.0.iter()
    }
}
