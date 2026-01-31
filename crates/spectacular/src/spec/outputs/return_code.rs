use anyhow::{Result, anyhow};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};
use winnow::{Parser, error::ContextError};
use winnow::{ascii::newline, combinator::seq};
use winnow::{
    ascii::{dec_int, dec_uint},
    combinator::{delimited, repeat},
};
use winnow::{
    combinator::{alt, opt},
    token::take_till,
};

#[derive(Debug, Eq, PartialEq)]
pub struct ExitCode(i32);

impl ExitCode {
    pub const SUCCESS: Self = ExitCode(0);
    pub const FAILURE: Self = ExitCode(1);
}

impl From<i32> for ExitCode {
    fn from(value: i32) -> Self {
        Self(value)
    }
}

impl Default for ExitCode {
    fn default() -> Self {
        Self(0)
    }
}

fn exit_code(s: &mut &str) -> winnow::Result<ExitCode> {
    dec_int.map(|code| ExitCode(code)).parse_next(s)
}

impl FromStr for ExitCode {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        exit_code.parse(s).map_err(|e| anyhow!("{e}"))
    }
}
