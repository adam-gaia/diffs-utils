use crate::{ColorMode, DEFAULT_LEFT_COLOR, DEFAULT_RIGHT_COLOR, DiffSettings, apply_color};
use anyhow::Result;
use file_tree::{Change, FileTree, Tree, TreeChanges};
use std::fmt::{Display, Formatter};

pub struct TreeDiff<'a> {
    pub settings: &'a DiffSettings,
    pub diff: TreeChanges,
}

impl TreeDiff<'_> {
    pub fn is_clean(&self) -> bool {
        self.diff == TreeChanges::Same
    }

    pub fn is_dirty(&self) -> bool {
        !self.is_clean()
    }
}

pub fn tree_diff<'a>(
    left: &FileTree,
    right: &FileTree,
    settings: &'a DiffSettings,
) -> Result<TreeDiff<'a>> {
    let diff = left.diff(right)?;
    Ok(TreeDiff { settings, diff })
}

// --- Display ---

impl Display for TreeDiff<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        if let TreeChanges::Same = &self.diff {
            return Ok(());
        }
        let mode = self.settings.color_mode();
        fmt_tree_changes(f, &self.diff, self.settings, mode, 0)
    }
}

fn fmt_tree_changes(
    f: &mut Formatter<'_>,
    changes: &TreeChanges,
    settings: &DiffSettings,
    mode: ColorMode,
    depth: usize,
) -> std::fmt::Result {
    let TreeChanges::Diff(changes) = changes else {
        return Ok(());
    };

    let left_color = settings.left_color.unwrap_or(DEFAULT_LEFT_COLOR);
    let right_color = settings.right_color.unwrap_or(DEFAULT_RIGHT_COLOR);
    let indent = " ".repeat(settings.indent_spaces * depth);

    for change in changes {
        match change {
            Change::Same => {}
            Change::Insert => {
                let marker = settings
                    .right_marker
                    .to_string()
                    .repeat(settings.marker_count);
                writeln!(
                    f,
                    "{}",
                    apply_color(format!("{indent}{marker}"), right_color, mode)
                )?;
            }
            Change::Delete => {
                let marker = settings
                    .left_marker
                    .to_string()
                    .repeat(settings.marker_count);
                writeln!(
                    f,
                    "{}",
                    apply_color(format!("{indent}{marker}"), left_color, mode)
                )?;
            }
            Change::Modified(inner) => {
                fmt_tree_changes(f, inner, settings, mode, depth + 1)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use file_tree::{Change, TreeChanges};

    fn default_settings() -> DiffSettings {
        DiffSettings::new()
    }

    fn make_tree_diff(diff: TreeChanges) -> TreeDiff<'static> {
        // SAFETY: We leak the settings so the lifetime is 'static for test purposes.
        let settings = Box::leak(Box::new(default_settings()));
        TreeDiff { settings, diff }
    }

    #[test]
    fn is_clean_when_same() {
        let td = make_tree_diff(TreeChanges::Same);
        assert!(td.is_clean());
        assert!(!td.is_dirty());
    }

    #[test]
    fn is_dirty_when_diff() {
        let td = make_tree_diff(TreeChanges::Diff(vec![Change::Insert]));
        assert!(td.is_dirty());
        assert!(!td.is_clean());
    }

    #[test]
    fn display_same_is_empty() {
        let td = make_tree_diff(TreeChanges::Same);
        assert_eq!("", td.to_string());
    }
}
