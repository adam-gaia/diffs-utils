use anyhow::{Result, anyhow};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};

use crate::spec::word;
use winnow::{
    Parser,
    combinator::separated,
    error::{ContextError, StrContext},
};
use winnow::{ascii::newline, combinator::seq};
use winnow::{
    ascii::space1,
    combinator::{delimited, repeat},
};
use winnow::{
    combinator::{alt, opt},
    token::take_till,
};

#[derive(Debug, Eq, PartialEq)]
pub struct Command {
    pub(crate) exec: String,
    pub(crate) args: Vec<String>,
}

impl Command {
    pub fn exec(&self) -> &str {
        &self.exec
    }

    pub fn args(&self) -> &[String] {
        &self.args
    }
}

fn args(s: &mut &str) -> winnow::Result<Vec<String>> {
    let _ = space1.parse_next(s)?;
    separated(0.., word, space1).parse_next(s)
}

fn command(s: &mut &str) -> winnow::Result<Command> {
    let exec = word
        .context(StrContext::Label("command executable"))
        .parse_next(s)?;
    let args = opt(args).parse_next(s)?;
    let args = match args {
        Some(args) => args,
        None => Vec::new(),
    };
    Ok(Command { exec, args })
}

impl FromStr for Command {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        command.parse(s).map_err(|e| anyhow!("{e}"))
    }
}
