# report

WIP status

Library crate for building and displaying structured test reports. Consumed by `spectacular`.

## Output format

A rendered `Report` looks like this:

```
# <report name>
<description if present>

## <section name>
- [PASS] <item name>: <description>
- [FAIL] <item name>: <description>
  <failure reason, indented 2 spaces>
- [SKIP] <item name>: <description>
  <skip reason, indented 2 spaces>
Section summary: passed: N, skipped: N, failed: N (N total)

## Summary
Passed: N, Skipped: N, Failed: N (N total)
Failures:
- <section>::<item>: <description>
```

Items are printed in insertion order within each status group: passes first, then skips,
then fails. The footer lists failures as `section::item` paths.

## Key types

### `Report`

Top-level type. Built via `Report::builder()`. Requires a `ReportHeader` and at least one
`ReportSection` (empty body is an error). Implements `Display`.

### `ReportHeader`

Title and optional description. Built via `ReportHeader::builder()`. Printed as
`# <name>` followed by description (if any) and a blank line.

### `ReportSection`

A named group of `ReportItem`s. Built via `ReportSection::builder()`. Must have at least
one item registered (empty section is a build error). Prints its own summary line.

### `ReportItem`

A single test result. Built via `ReportItem::builder()`. Required fields: `name`,
`status`. Optional: `description`, `duration` (duration is stored but not printed).

### `Status`

```rust
pub enum Status {
    Pass,
    Skip { reason: Reason },
    Fail { reason: Reason },
}
```

### `Reason`

Newtype around `String`. Used as the failure/skip message. Printed indented under the
item line. Multi-line reasons are indented as a whole block.

### `Indent`

```rust
pub enum Indent {
    None,
    Tab(usize),
    Space(usize),
}
```

Default is `Space(2)`. Used throughout for indenting failure/skip reasons and footer
items. Implements `Display` (outputs the actual whitespace string).

## Builder pattern

All three main types use builders. Missing required fields return `Err` from `.build()`.

```rust
// Report
Report::builder()
    .header(header)
    .section(section)   // repeat for each section
    .build()?

// ReportHeader
ReportHeader::builder()
    .name("my report".to_string())
    .description("optional desc")  // &str, not String
    .build()?

// ReportSection
ReportSection::builder()
    .name("section name".to_string())
    .description("optional desc".to_string())?  // returns Result<Self>
    .register(item)     // repeat for each item
    .build()?

// ReportItem
ReportItem::builder()
    .name("SPEC-1".to_string())
    .status(Status::Pass)
    .description("thing it tests".to_string())  // optional
    .duration(duration)                          // optional, not printed
    .build()?
```

## Format settings

`ReportFormatSettings` (and its sub-structs) control markers and indentation. The defaults
are wired in via `Default` impls and currently cannot be overridden through the public
builder API — `Report::builder()` always uses `ReportFormatSettings::default()`.

| Setting | Default | Effect |
|----------------------|----------|-------------------------------------|
| header marker | `"# "` | Prefix for report title line |
| body/section marker | `"## "` | Prefix for section and summary headers |
| item marker | `"- "` | Prefix for each item line |
| item indent | `Space(2)` | Indentation for reason text |
| display_description | `true` | Whether header description is shown |

## Internal structure

`ReportBody` holds `Items` (top-level items, currently unused by `spectacular`) and
`Vec<ReportSection>`. All counting and failure-listing methods delegate to `Items` and
sections. The footer (`ReportFooter`) is created from the body at display time and is not
a stored field.

## TODOs / known gaps

- `duration` is stored on `ReportItem` but never rendered
- `Report::builder()` does not expose a way to set `ReportFormatSettings` through the
  public API (the method exists on the builder but is not called anywhere)
- `ReportSection::description` is parsed and stored but never rendered
- `Indent` default is `Space(2)` but item reason indentation is hardcoded to
  `Indent::default()` inside `ReportItem::_fmt`, ignoring the `ReportItemFormatSettings`
  indent field
- `tokio` and `winnow` are listed as dependencies but are unused
- Top-level `Items` on `ReportBody` (items not inside a section) are never populated
  by `spectacular` — the feature exists but is untested
