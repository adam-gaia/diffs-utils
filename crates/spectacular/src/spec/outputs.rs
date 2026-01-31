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
    error::{AddContext, ContextError, StrContext, StrContextValue},
    stream::AsChar,
    token::{rest, take_while},
};
use winnow::{ascii::newline, combinator::seq};
use winnow::{
    combinator::{alt, opt},
    token::take_till,
};
use winnow::{
    combinator::{delimited, fail, repeat},
    token::take_until,
};

use crate::spec::{
    exit_code as parse_exit_code, extra_files as parse_extra_files, optemptylines,
    stderr as parse_stderr, stdout as parse_stdout, sub_sub_header, workdir,
};
use crate::spec::{file_tree::Files, stream::Stream};
pub use return_code::ExitCode;

pub mod return_code;

#[derive(Debug, Eq, PartialEq)]
pub struct Outputs {
    pub stdout: Option<Stream>,
    pub stderr: Option<Stream>,
    pub code: ExitCode,
    pub cwd: Option<PathBuf>,
    pub extra_files: Option<Files>,
}

impl Default for Outputs {
    fn default() -> Self {
        Self {
            stdout: None,
            stderr: None,
            code: ExitCode::SUCCESS,
            cwd: None,
            extra_files: None,
        }
    }
}

enum OutputField {
    Stdout(Stream),
    Stderr(Stream),
    ExitCode(ExitCode),
    Workdir(PathBuf),
    ExtraFiles(Files),
}

fn output_stdout(s: &mut &str) -> winnow::Result<OutputField> {
    parse_stdout.map(OutputField::Stdout).parse_next(s)
}

fn output_stderr(s: &mut &str) -> winnow::Result<OutputField> {
    parse_stderr.map(OutputField::Stderr).parse_next(s)
}

fn output_exit_code(s: &mut &str) -> winnow::Result<OutputField> {
    parse_exit_code.map(OutputField::ExitCode).parse_next(s)
}

fn output_workdir(s: &mut &str) -> winnow::Result<OutputField> {
    workdir.map(OutputField::Workdir).parse_next(s)
}

fn output_extra_files(s: &mut &str) -> winnow::Result<OutputField> {
    parse_extra_files.map(OutputField::ExtraFiles).parse_next(s)
}
pub fn outputs(s: &mut &str) -> winnow::Result<Outputs> {
    sub_sub_header("Outputs").parse_next(s)?;
    let _ = optemptylines.parse_next(s)?;

    // Parse fields in any order
    let fields: Vec<OutputField> = repeat(
        0..,
        (
            alt((
                output_stdout,
                output_stderr,
                output_exit_code,
                output_workdir,
                output_extra_files,
            )),
            optemptylines,
        )
            .map(|(field, _)| field),
    )
    .parse_next(s)?;

    // Convert Vec<OutputField> to Outputs with duplicate detection
    let mut stdout_opt = None;
    let mut stderr_opt = None;
    let mut code_opt = None;
    let mut cwd_opt = None;
    let mut extra_files_opt = None;

    for field in fields {
        match field {
            OutputField::Stdout(v) => {
                if stdout_opt.is_some() {
                    return fail
                        .context(StrContext::Label("duplicate Stdout field"))
                        .context(StrContext::Expected(StrContextValue::Description(
                            "Stdout field should only appear once",
                        )))
                        .parse_next(s);
                }
                stdout_opt = Some(v);
            }
            OutputField::Stderr(v) => {
                if stderr_opt.is_some() {
                    return fail
                        .context(StrContext::Label("duplicate Stderr field"))
                        .context(StrContext::Expected(StrContextValue::Description(
                            "Stderr field should only appear once",
                        )))
                        .parse_next(s);
                }
                stderr_opt = Some(v);
            }
            OutputField::ExitCode(v) => {
                if code_opt.is_some() {
                    return fail
                        .context(StrContext::Label("duplicate Exit code field"))
                        .context(StrContext::Expected(StrContextValue::Description(
                            "Exit code field should only appear once",
                        )))
                        .parse_next(s);
                }
                code_opt = Some(v);
            }
            OutputField::Workdir(v) => {
                if cwd_opt.is_some() {
                    return fail
                        .context(StrContext::Label("duplicate Workdir field"))
                        .context(StrContext::Expected(StrContextValue::Description(
                            "Workdir field should only appear once",
                        )))
                        .parse_next(s);
                }
                cwd_opt = Some(v);
            }
            OutputField::ExtraFiles(v) => {
                if extra_files_opt.is_some() {
                    return fail
                        .context(StrContext::Label("duplicate Extra files field"))
                        .context(StrContext::Expected(StrContextValue::Description(
                            "Extra files field should only appear once",
                        )))
                        .parse_next(s);
                }
                extra_files_opt = Some(v);
            }
        }
    }

    Ok(Outputs {
        stdout: stdout_opt,
        stderr: stderr_opt,
        code: code_opt.unwrap_or(ExitCode::SUCCESS),
        cwd: cwd_opt,
        extra_files: extra_files_opt,
    })
}
