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
enum FileKind {
    File,
    Dir { children: Vec<File> },
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
struct File {
    path: PathBuf,
    kind: FileKind,
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
pub struct FileTree {
    root: Option<File>,
}

impl FileTree {
    pub fn empty() -> Self {
        Self { root: None }
    }
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
pub struct Files(Vec<FileTree>);

impl Files {
    pub fn empty() -> Self {
        Self(Vec::new())
    }
}
