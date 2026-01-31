use anyhow::{Result, anyhow};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};
use winnow::{
    Parser,
    error::ContextError,
    stream::AsChar,
    token::{rest, take_while},
};
use winnow::{ascii::newline, combinator::seq};
use winnow::{
    combinator::{alt, opt},
    token::take_till,
};
use winnow::{
    combinator::{delimited, repeat},
    token::take_until,
};

pub mod spec;

pub mod report;
