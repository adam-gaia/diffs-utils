use anyhow::Result;
use std::{fmt::Display, path::PathBuf};

use crate::spec::{
    FileTree,
    pattern::{has_pattern_codes, match_pattern, parse_pattern},
};
use crate::spec::{files::Files, stream::Stream};
use file_tree::{Change, Tree, TreeChanges};
pub use return_code::ExitCode;

pub mod return_code;

use different::DiffSettings;
use different::{Diff, Diffable, char_diff_t, line_diff_t};

#[derive(Debug, Eq, PartialEq)]
pub enum Output<T> {
    Exists(T),
    Missing,
}

impl<T> Display for Output<T>
where
    T: Display,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exists(x) => {
                write!(f, "{x}")
            }
            Self::Missing => {
                write!(f, "<missing>")
            }
        }
    }
}

impl<T> From<Option<T>> for Output<T> {
    fn from(value: Option<T>) -> Self {
        match value {
            Some(x) => Output::Exists(x),
            None => Output::Missing,
        }
    }
}

/// Comparable outputs
#[derive(Debug)]
pub struct CompOutputs {
    pub stdout: Diffable<Output<Stream>>,
    pub stderr: Diffable<Output<Stream>>,
    pub code: Diffable<ExitCode>,
    pub working_dir: Output<FileTree>,
    pub extra_files: Output<Files>,
}

#[derive(Debug)]
pub enum StreamDiff<'a> {
    /// Myers diff — used when expected has no pattern codes.
    Exact(Diff<'a, &'a str>),
    /// Pattern match result — used when expected has pattern codes.
    Pattern {
        matched: bool,
        failure: Option<String>,
    },
}

impl StreamDiff<'_> {
    pub fn is_clean(&self) -> bool {
        match self {
            Self::Exact(d) => d.is_clean(),
            Self::Pattern { matched, .. } => *matched,
        }
    }
}

impl Display for StreamDiff<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exact(d) => write!(f, "{d}"),
            Self::Pattern {
                failure: Some(msg), ..
            } => write!(f, "{msg}"),
            Self::Pattern { failure: None, .. } => Ok(()),
        }
    }
}

#[derive(Debug)]
pub struct ProcessDiffs<'a> {
    settings: &'a DiffSettings,
    code: Diff<'a, char>,
    stdout: StreamDiff<'a>,
    stderr: StreamDiff<'a>,
    working_dir: TreeChanges,
    extra_files: Vec<TreeChanges>,
}

fn extra_files_is_clean(files: &[TreeChanges]) -> bool {
    for file in files {
        if !matches!(file, TreeChanges::Same) {
            return false;
        }
    }

    true
}

impl<'a> ProcessDiffs<'a> {
    fn new_clean(settings: &'a DiffSettings) -> Self {
        Self {
            settings,
            code: Diff::Same,
            stdout: StreamDiff::Exact(Diff::Same),
            stderr: StreamDiff::Exact(Diff::Same),
            working_dir: TreeChanges::Same,
            extra_files: Vec::new(),
        }
    }

    pub fn is_clean(&self) -> bool {
        self.code.is_clean()
            && self.stdout.is_clean()
            && self.stderr.is_clean()
            && matches!(self.working_dir, TreeChanges::Same)
            && extra_files_is_clean(&self.extra_files)
    }
}

impl Display for ProcessDiffs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Diff::Diff { .. } = &self.code {
            writeln!(f, "Mismatched code:")?;
            writeln!(f, "{}", &self.code)?;
        }

        if !self.stdout.is_clean() {
            writeln!(f, "Mismatched stdout:")?;
            writeln!(f, "{}", &self.stdout)?;
        }

        if !self.stderr.is_clean() {
            writeln!(f, "Mismatched stderr:")?;
            writeln!(f, "{}", &self.stderr)?;
        }

        if let TreeChanges::Diff(_) = &self.working_dir {
            writeln!(f, "Mismatched working_dir")?;
            writeln!(f, "{}", &self.working_dir)?;
            // TODO
        }

        for _file in &self.extra_files {
            writeln!(f, "Mismatched extra_files")?;
            for file in &self.extra_files {
                writeln!(f, "{}", file)?;
            }
            // TODO
        }
        Ok(())
    }
}

pub fn compare_stream<'a>(
    actual: &'a Diffable<Output<Stream>>,
    expected: &'a Diffable<Output<Stream>>,
    settings: &'a DiffSettings,
    cwd: &std::path::Path,
) -> StreamDiff<'a> {
    let expected_str = expected.repr();
    if has_pattern_codes(expected_str) {
        let pattern = parse_pattern(expected_str);
        let result = match_pattern(actual.repr(), &pattern, cwd);
        StreamDiff::Pattern {
            matched: result.matched,
            failure: result.failure,
        }
    } else {
        StreamDiff::Exact(line_diff_t(actual, expected, settings))
    }
}

impl CompOutputs {
    /// Compare actual (self) with expected
    pub fn compare<'a>(
        &'a self,
        expected: &'a Self,
        settings: &'a DiffSettings,
        cwd: &std::path::Path,
    ) -> Result<ProcessDiffs<'a>> {
        let code = char_diff_t(&self.code, &expected.code, settings);
        let stdout = compare_stream(&self.stdout, &expected.stdout, settings, cwd);
        let stderr = compare_stream(&self.stderr, &expected.stderr, settings, cwd);

        let working_dir = match (&self.working_dir, &expected.working_dir) {
            (_, Output::Missing) => TreeChanges::Same,
            (Output::Missing, Output::Exists(_)) => TreeChanges::Diff(vec![Change::Delete]),
            (Output::Exists(actual), Output::Exists(exp)) => actual.diff(exp)?,
        };

        // TODO: implement extra_files comparison
        let extra_files = Vec::new();

        Ok(ProcessDiffs {
            settings,
            code,
            stdout,
            stderr,
            working_dir,
            extra_files,
        })
    }
}

impl TryFrom<ExpectedOutputs> for CompOutputs {
    type Error = anyhow::Error;
    fn try_from(value: ExpectedOutputs) -> Result<Self, Self::Error> {
        let stdout = Diffable::new(value.stdout.into());
        let stderr = Diffable::new(value.stderr.into());
        let code = Diffable::new(value.code.into());
        let working_dir = match value.cwd {
            Some(dir) => Output::Exists(FileTree::from_dir(dir)?),
            None => Output::Missing,
        };
        let extra_files = value.extra_files.into();
        Ok(CompOutputs {
            stdout,
            stderr,
            code,
            working_dir,
            extra_files,
        })
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ExpectedOutputs {
    pub stdout: Option<Stream>,
    pub stderr: Option<Stream>,
    pub code: ExitCode,
    pub cwd: Option<PathBuf>,
    pub extra_files: Option<Files>,
}

impl Default for ExpectedOutputs {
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
