use anyhow::{Result, anyhow};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};

use winnow::{Parser, combinator::separated, error::ContextError, token::take_until};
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
pub struct Arg(String);

impl Arg {
    pub fn new(arg: &str) -> Self {
        Self(arg.to_string())
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Args(Vec<Arg>);

impl Args {
    pub fn new(args: &[&str]) -> Self {
        Self(args.iter().map(|arg| Arg::new(arg)).collect())
    }
}

impl FromStr for Args {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        args.parse(s).map_err(|e| anyhow!("{e}"))
    }
}

fn arg(s: &mut &str) -> winnow::Result<Arg> {
    alt((take_until(1.., "\n"), take_till(1.., |_| false)))
        .map(|arg: &str| Arg(arg.to_string()))
        .parse_next(s)
}

fn args(s: &mut &str) -> winnow::Result<Args> {
    separated(0.., arg, newline)
        .map(|args| Args(args))
        .parse_next(s)
}
