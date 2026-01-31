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

use crate::spec::{command::Command, file_tree::Files, stream::Stream};
use crate::spec::{
    env as parse_env, extra_files as parse_extra_files, multiline_field, optemptylines, stream,
    sub_sub_header, workdir,
};

pub mod env;
pub use env::EnvVars;

pub mod args;
pub use args::Args;

enum InputField {
    Command(Command),
    Stdin(Stream),
    Env(EnvVars),
    Workdir(PathBuf),
    ExtraFiles(Files),
}

pub(crate) fn stdin(s: &mut &str) -> winnow::Result<Stream> {
    stream("Stdin").parse_next(s)
}

pub(crate) fn command(s: &mut &str) -> winnow::Result<Command> {
    multiline_field("Command").parse_next(s)
}

fn input_command(s: &mut &str) -> winnow::Result<InputField> {
    command.map(InputField::Command).parse_next(s)
}

fn input_stdin(s: &mut &str) -> winnow::Result<InputField> {
    stdin.map(InputField::Stdin).parse_next(s)
}

fn input_env(s: &mut &str) -> winnow::Result<InputField> {
    parse_env.map(InputField::Env).parse_next(s)
}

fn input_workdir(s: &mut &str) -> winnow::Result<InputField> {
    workdir.map(InputField::Workdir).parse_next(s)
}

fn input_extra_files(s: &mut &str) -> winnow::Result<InputField> {
    parse_extra_files.map(InputField::ExtraFiles).parse_next(s)
}

#[derive(Debug, Eq, PartialEq)]
pub struct Inputs {
    pub command: Command,
    pub stdin: Option<Stream>,
    pub env: Option<EnvVars>,
    pub cwd: Option<PathBuf>,
    pub extra_files: Option<Files>,
}

pub fn inputs(s: &mut &str) -> winnow::Result<Inputs> {
    sub_sub_header("Inputs").parse_next(s)?;
    let _ = optemptylines.parse_next(s)?;

    // Parse fields in any order
    let fields: Vec<InputField> = repeat(
        0..,
        (
            alt((
                input_command,
                input_stdin,
                input_env,
                input_workdir,
                input_extra_files,
            )),
            optemptylines,
        )
            .map(|(field, _)| field),
    )
    .parse_next(s)?;

    // Convert Vec<InputField> to Inputs with duplicate detection
    let mut command_opt = None;
    let mut stdin_opt = None;
    let mut env_opt = None;
    let mut cwd_opt = None;
    let mut extra_files_opt = None;

    for field in fields {
        match field {
            InputField::Command(v) => {
                if command_opt.is_some() {
                    return fail
                        .context(StrContext::Label("duplicate Command field"))
                        .context(StrContext::Expected(StrContextValue::Description(
                            "Command field should only appear once",
                        )))
                        .parse_next(s);
                }
                command_opt = Some(v);
            }
            InputField::Stdin(v) => {
                if stdin_opt.is_some() {
                    return fail
                        .context(StrContext::Label("duplicate Stdin field"))
                        .context(StrContext::Expected(StrContextValue::Description(
                            "Stdin field should only appear once",
                        )))
                        .parse_next(s);
                }
                stdin_opt = Some(v);
            }
            InputField::Env(v) => {
                if env_opt.is_some() {
                    return fail
                        .context(StrContext::Label("duplicate Env field"))
                        .context(StrContext::Expected(StrContextValue::Description(
                            "Env field should only appear once",
                        )))
                        .parse_next(s);
                }
                env_opt = Some(v);
            }
            InputField::Workdir(v) => {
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
            InputField::ExtraFiles(v) => {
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

    let command = match command_opt {
        Some(command) => command,
        None => {
            return fail
                .context(StrContext::Label("missing required field"))
                .context(StrContext::Expected(StrContextValue::Description(
                    "Inputs section must contain a Command field",
                )))
                .parse_next(s);
        }
    };

    Ok(Inputs {
        command: command,
        stdin: stdin_opt,
        env: env_opt,
        cwd: cwd_opt,
        extra_files: extra_files_opt,
    })
}
