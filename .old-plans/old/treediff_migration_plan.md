# TreeDiff Migration Plan

Move `TreeDiff` out of `file_tree` and into `different`, adding `DiffSettings` support and a
`tree_diff()` function in the style of `line_diff_t()`.

## Overview

Keep the raw diff algorithm in `file_tree` but rename its result type. Create a new
settings-aware `TreeDiff` in `different` that wraps it — mirroring how `Diff<T>` wraps
`Vec<diff::Result<T>>` + `&DiffSettings`. Use `FileTree` concretely rather than a generic
`T: Tree`.

______________________________________________________________________

## Step 1 — Rename `TreeDiff` → `TreeChanges` in `file_tree`

In `crates/file_tree/src/lib.rs`:

- Rename the `TreeDiff` enum to `TreeChanges`
- Update `Change::Modified(TreeDiff)` → `Change::Modified(TreeChanges)`
- Update `Tree::diff()` return type to `Result<TreeChanges>`
- Update all internal call sites and all tests

______________________________________________________________________

## Step 2 — Add `file_tree` as a dependency of `different`

In `crates/different/Cargo.toml`:

```toml
[dependencies]
file_tree = { path = "../file_tree" }
```

______________________________________________________________________

## Step 3 — Create `crates/different/src/tree.rs`

Define a new `TreeDiff` type mirroring the `Diff<T>` pattern:

```rust
pub struct TreeDiff<'a> {
    pub settings: &'a DiffSettings,
    pub diff: file_tree::TreeChanges,
}

impl TreeDiff<'_> {
    pub fn is_clean(&self) -> bool { self.diff == file_tree::TreeChanges::Same }
    pub fn is_dirty(&self) -> bool { !self.is_clean() }
}
```

______________________________________________________________________

## Step 4 — Add `tree_diff()` to `different`

In `tree.rs`, a concrete function for `FileTree`:

```rust
pub fn tree_diff<'a>(
    left: &file_tree::FileTree,
    right: &file_tree::FileTree,
    settings: &'a DiffSettings,
) -> Result<TreeDiff<'a>> {
    let diff = left.diff(right)?;
    Ok(TreeDiff { settings, diff })
}
```

______________________________________________________________________

## Step 5 — Implement `Display` for `TreeDiff`

In `tree.rs`, implement `Display` for `TreeDiff<'_>`. The `Change` variants map naturally
using `settings`:

- `TreeChanges::Same` → print nothing (or "no changes")
- `Change::Same` → neutral/dimmed entry name
- `Change::Insert` → `right_color`, `right_marker`, entry name
- `Change::Delete` → `left_color`, `left_marker`, entry name
- `Change::Modified(inner)` → recurse with increased indent

`settings.indent_spaces` drives nesting depth visually.

______________________________________________________________________

## Step 6 — Re-export and update tests

- Add `pub mod tree;` and `pub use tree::{TreeDiff, tree_diff};` in `different/src/lib.rs`
- Update all `file_tree` tests to use `TreeChanges` instead of `TreeDiff`
- Add tests in `different` for `tree_diff()` using `file_tree::FileTree`

______________________________________________________________________

## Dependency graph after the change

```
file_tree   (TreeChanges, Change, Tree trait, FileTree, Dir, File)
    ↑
different   (DiffSettings, Diff<T>, TreeDiff, tree_diff(), line_diff_t(), ...)
```
