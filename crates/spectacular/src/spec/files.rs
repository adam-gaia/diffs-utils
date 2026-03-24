use serde::Deserialize;
use std::path::PathBuf;

// These types mirror the filesystem tree structure for YAML deserialization
// in spec files. They are distinct from the `file_tree` crate's runtime types.

#[derive(Debug, Eq, PartialEq, Deserialize)]
struct Dir {
    children: Vec<File>,
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
struct Symlink {
    target: PathBuf,
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
enum FileKind {
    File,
    Symlink(Symlink),
    Dir(Dir),
    Unknown,
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
struct File {
    path: PathBuf,
    kind: FileKind,
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
struct FileSpec {
    root: File,
}

#[derive(Debug, Eq, PartialEq, Deserialize)]
pub struct Files(Vec<FileSpec>);

impl Files {
    pub fn empty() -> Self {
        Self(Vec::new())
    }
}
