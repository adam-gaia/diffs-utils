use anyhow::{Result, anyhow};
use different::DiffSettings;
use log::warn;
use serde::Deserialize;
use std::{
    collections::HashMap,
    fmt::Display,
    fs::{self, DirEntry, Metadata},
    path::{Path, PathBuf},
    str::FromStr,
};

#[derive(Debug, Eq, PartialEq, Deserialize)]
pub struct Dir {
    children: Vec<File>,
}

impl Dir {
    pub fn from_path(path: &Path) -> Result<Self> {
        let mut children = Vec::new();
        for entry in fs::read_dir(&path)? {
            let entry = entry?;
            let child = File::from_entry(entry)?;
            children.push(child);
        }
        Ok(Self { children })
    }
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
pub struct Symlink {
    target: PathBuf,
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
pub enum FileKind {
    File,
    Symlink(Symlink),
    Dir(Dir),
    Unknown,
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
pub struct File {
    path: PathBuf,
    kind: FileKind,
}

impl File {
    pub fn new_dir(path: PathBuf) -> Result<Self> {
        let dir = Dir::from_path(&path)?;
        Ok(Self {
            path,
            kind: FileKind::Dir(dir),
        })
    }
}

fn kind(entry: DirEntry) -> Result<FileKind> {
    let metadata = entry.metadata()?;
    let path = entry.path();
    let kind = if metadata.is_symlink() {
        // TODO: handle invalid symlinks?
        let target = fs::canonicalize(path)?;
        let link = Symlink { target };
        FileKind::Symlink(link)
    } else if metadata.is_dir() {
        let dir = Dir::from_path(&path)?;
        FileKind::Dir(dir)
    } else if metadata.is_file() {
        FileKind::File
    } else {
        warn!("Unable to handle file kind for {}", path.display());
        FileKind::Unknown
    };
    Ok(kind)
}

impl File {
    pub fn from_entry(entry: DirEntry) -> Result<Self> {
        let path = entry.path();
        let kind = kind(entry)?;
        Ok(Self { path, kind })
    }
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
pub struct FileTree {
    root: File,
}

impl Display for FileTree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!();
    }
}

impl FileTree {
    pub fn read_from_path(dir: PathBuf) -> Result<Self> {
        let root = File::new_dir(dir)?;
        Ok(Self { root })
    }
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
pub struct Files(Vec<FileTree>);

impl Files {
    pub fn empty() -> Self {
        Self(Vec::new())
    }
}
