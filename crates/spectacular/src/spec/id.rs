use crate::spec::error::ParseError;
use anyhow::{Result, anyhow, bail};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};
use winnow::combinator::repeat;
use winnow::combinator::seq;
use winnow::combinator::{alt, opt};
use winnow::token::take_while;
use winnow::{
    Parser,
    error::{ContextError, StrContext, StrContextValue},
};

#[derive(Debug, Eq, PartialEq)]
pub struct NonZeroUsize(usize);

impl Display for NonZeroUsize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl TryFrom<usize> for NonZeroUsize {
    type Error = anyhow::Error;
    fn try_from(value: usize) -> std::result::Result<Self, Self::Error> {
        if value == 0 {
            bail!("Must be > 0");
        }
        Ok(Self(value))
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ID {
    prefix: String,
    number: NonZeroUsize,
}

impl ID {
    pub fn new(prefix: String, number: NonZeroUsize) -> Self {
        Self { prefix, number }
    }
}

impl Display for ID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{}", self.prefix, self.number)
    }
}

fn id_prefix(s: &mut &str) -> winnow::Result<String> {
    take_while(1.., |c: char| c.is_ascii_uppercase())
        .context(StrContext::Label("ID prefix"))
        .context(StrContext::Expected(StrContextValue::Description(
            "uppercase letters",
        )))
        .map(|s: &str| s.to_string())
        .parse_next(s)
}

fn id_number(s: &mut &str) -> winnow::Result<NonZeroUsize> {
    take_while(3.., |c: char| c.is_ascii_digit())
        .context(StrContext::Label("ID number"))
        .context(StrContext::Expected(StrContextValue::Description(
            "at least 3 digits",
        )))
        .verify_map(|s: &str| {
            let num = s.parse::<usize>().ok()?;
            NonZeroUsize::try_from(num).ok()
        })
        .context(StrContext::Expected(StrContextValue::Description(
            "number greater than zero",
        )))
        .parse_next(s)
}

fn id(s: &mut &str) -> winnow::Result<ID> {
    seq! {ID{
        prefix: id_prefix,
        _: "-",
        number: id_number,
    }}
    .context(StrContext::Label("ID"))
    .context(StrContext::Expected(StrContextValue::Description(
        "format PREFIX-NNN",
    )))
    .parse_next(s)
}

impl FromStr for ID {
    type Err = ParseError;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        id.parse(s).map_err(|e| ParseError::from_parse(e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::indoc;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    #[test]
    fn test_parse_id() {
        let parsed = ID::from_str("FOO-001").unwrap();
        let expected = ID::new("FOO".to_string(), NonZeroUsize::try_from(1).unwrap());
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_id_big_number() {
        let parsed = ID::from_str("FOO-1000").unwrap();
        let expected = ID::new("FOO".to_string(), NonZeroUsize::try_from(1000).unwrap());
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_id_fails_with_special_char_prefix() {
        let parse_err = ID::from_str("F**-001").unwrap_err();
        let error_msg = parse_err.to_string();
        let expected = "error: invalid ID
       expected format PREFIX-NNN
  |
1 | F**-001
  |  -";
        assert_eq!(error_msg, expected);
    }

    #[test]
    fn test_parse_id_fails_with_lowercase_prefix() {
        let parse_err = ID::from_str("foo-001").unwrap_err();
        let error_msg = parse_err.to_string();
        let expected = "error: invalid ID prefix
       expected uppercase letters, format PREFIX-NNN
  |
1 | foo-001
  | -";
        assert_eq!(error_msg, expected);
    }

    #[test]
    fn test_parse_id_fails_with_zero() {
        let parse_err = ID::from_str("FOO-000").unwrap_err();
        let error_msg = parse_err.to_string();
        let expected = "error: invalid ID
       expected number greater than zero, format PREFIX-NNN
  |
1 | FOO-000
  |     -";
        assert_eq!(error_msg, expected);
    }

    #[test]
    fn test_parse_id_fails_with_single_digit() {
        let parse_err = ID::from_str("FOO-1").unwrap_err();
        let error_msg = parse_err.to_string();
        let expected = "error: invalid ID number
       expected at least 3 digits, number greater than zero, format PREFIX-NNN
  |
1 | FOO-1
  |     -";
        assert_eq!(error_msg, expected);
    }

    #[test]
    fn test_parse_id_fails_with_two_digits() {
        let parse_err = ID::from_str("FOO-01").unwrap_err();
        let error_msg = parse_err.to_string();
        let expected = "error: invalid ID number
       expected at least 3 digits, number greater than zero, format PREFIX-NNN
  |
1 | FOO-01
  |     -";
        assert_eq!(error_msg, expected);
    }
}
