# Report Formatting Improvements — Implementation Plan

Two improvements:

1. All `ReportItem` content indented consistently; word-wrap at configurable max-width.
1. Strip newlines from spec descriptions/titles before they reach the report.

______________________________________________________________________

## Part 1: ReportItem indentation + word-wrap

### Current state

`ReportItem::_fmt` emits:

```
- [FAIL] name: description text
  failure reason
```

The description is inline on the same line as the status badge. The reason is indented
by `Indent::default()` (hardcoded `Space(2)`), ignoring the `indent` field on
`ReportItemFormatSettings`. There is no word-wrap and no max-width setting.

### Target format

```
- [FAIL] name
  description text, wrapped at max-width
  failure reason, also wrapped at max-width
```

Description and reason both appear on their own line(s), indented to the same level
(marker width = `"- ".len()` = 2, so `Space(2)`). Long lines are broken at word
boundaries so no line exceeds `max_width` characters.

### Step 1 — Add `max_width` to `ReportItemFormatSettings`

In `crates/report/src/lib.rs`, add a `max_width: usize` field to
`ReportItemFormatSettings`:

```rust
pub struct ReportItemFormatSettings {
    marker: String,
    indent: Indent,
    max_width: usize,   // ← new
}
```

Update its `Default` impl:

```rust
impl Default for ReportItemFormatSettings {
    fn default() -> Self {
        Self {
            marker: "- ".to_string(),
            indent: *DEFAULT_INDENT,
            max_width: 120,   // ← new
        }
    }
}
```

### Step 2 — Add a `word_wrap` helper function

Add this free function near the top of `lib.rs` (alongside `make_indented`):

```rust
/// Wrap `text` so that each output line (including its `indent` prefix) fits
/// within `max_width` columns. Words are split on ASCII whitespace; a word
/// that alone exceeds `max_width` is placed on its own line without breaking.
/// Returns a single String with embedded `\n` between lines (no trailing `\n`).
fn word_wrap(text: &str, indent: &Indent, max_width: usize) -> String {
    let indent_str = indent.to_string();
    let indent_len = indent_str.len();
    let usable = if max_width > indent_len { max_width - indent_len } else { 1 };

    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.len() + 1 + word.len() <= usable {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(format!("{indent_str}{current}"));
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(format!("{indent_str}{current}"));
    }

    lines.join("\n")
}
```

### Step 3 — Rewrite `ReportItem::_fmt`

Replace the current body of `_fmt` with:

```rust
fn _fmt(
    &self,
    f: &mut std::fmt::Formatter<'_>,
    settings: &ReportItemFormatSettings,
) -> std::fmt::Result {
    let (status, reason) = match &self.status {
        Status::Pass => ("PASS", None),
        Status::Skip { reason } => ("SKIP", Some(reason)),
        Status::Fail { reason } => ("FAIL", Some(reason)),
    };

    // Header line: "- [STATUS] name"
    writeln!(f, "{}[{status}] {}", settings.marker, self.name)?;

    // Description on its own indented, word-wrapped line(s)
    if let Some(desc) = &self.description {
        let wrapped = word_wrap(desc, &settings.indent, settings.max_width);
        writeln!(f, "{wrapped}")?;
    }

    // Reason (skip/fail) on its own indented, word-wrapped line(s)
    if let Some(reason) = reason {
        let reason_str = reason.to_string();
        let wrapped = word_wrap(&reason_str, &settings.indent, settings.max_width);
        writeln!(f, "{wrapped}")?;
    }

    Ok(())
}
```

This also fixes the existing bug where `let n = settings.marker.len()` was computed
but never used, and `Indent::default()` was used instead of `settings.indent`.

### Step 4 — Update the existing test

The existing `test_report_format` test in `lib.rs` has expected output with descriptions
inline (e.g. `- [PASS] item-1: Do thing 1`). Update the expected string to match the new
format:

```
- [PASS] item-1
  Do thing 1
- [PASS] item-2
  Do thing 2
...
- [SKIP] item-4
  Do thing 4
  Was skipped this time around
...
- [FAIL] item-7
  Do thing 7
  Failed for some reason
...
```

The footer failure list (`- section-3::item-7: Do thing 7`) is rendered by
`Failure::_fmt`, not `ReportItem::_fmt`, so those lines stay unchanged.

### Step 5 — Verify tests pass

```
cargo test --package report
```

______________________________________________________________________

## Part 2: Normalize newlines in spec descriptions

### Current state

`spec/description.rs` stores the raw parsed string (which may contain `\n` from
multi-line markdown) and passes it through unchanged in `Display::fmt`. In `main.rs`
line 165, `description.to_string()` flows directly into `ReportItem::description`.
When the report renders, those embedded newlines break the indented block structure.

### Step 6 — Normalize in `Description::Display`

In `crates/spectacular/src/spec/description.rs`, change `Display::fmt` to collapse
whitespace:

```rust
impl Display for Description {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Replace newlines (and any surrounding whitespace) with a single space
        // so descriptions render as a single prose line in reports.
        let normalized = self.0
            .split('\n')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        write!(f, "{normalized}")
    }
}
```

This keeps `FromStr` storing the raw value (useful if the raw text is ever needed
elsewhere), while producing a clean single-line string for display in reports.

### Step 7 — Check spec file title (SpecsFile header)

In `main.rs` line 175, `header.title()` is used as section name. Read
`spec.rs` to confirm whether `title` (file-level `# Title` line) can contain
newlines. The `# Title` is a single line, so it should be fine already. If it
turns out to be multi-line, apply the same `split('\n').trim().join(" ")` pattern
to the title type as well.

### Step 8 — Run spectacular build + existing specs to verify

```
cargo build --package spectacular
PATH="$PATH:$(pwd)/target/debug" target/debug/specs crates/spectacular/docs/specs.md
```

______________________________________________________________________

## Summary of files changed

| File | Change |
|------|--------|
| `crates/report/src/lib.rs` | Add `max_width` to `ReportItemFormatSettings`; add `word_wrap` helper; rewrite `ReportItem::_fmt`; update `test_report_format` expected output |
| `crates/spectacular/src/spec/description.rs` | Normalize newlines in `Display::fmt` |

No new crate dependencies are needed. Terminal-width detection is deferred — the
`max_width` setting is the effective limit. If terminal-width awareness is wanted
later, call `terminal_size::terminal_size()` at the `spectacular` call site to
populate `max_width` before building the report.
