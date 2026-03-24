use std::path::PathBuf;

use crate::spec::{command::Command, files::Files, stream::Stream};

pub mod env;
pub use env::EnvVars;

#[derive(Debug, Eq, PartialEq)]
pub struct Inputs {
    pub command: Command,
    pub stdin: Option<Stream>,
    pub env: Option<EnvVars>,
    pub cwd: Option<PathBuf>,
    pub extra_files: Option<Files>,
}
