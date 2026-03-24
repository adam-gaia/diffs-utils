# Color Support Plan for `different`

## Current problems

1. `parse_color` is `todo!()` — `--left-color` / `--right-color` CLI flags don't work at all
1. Global mutable state in `fmt()` — both `Display for Diff<T>` and `Display for TreeDiff`
   call `colored::control::set_override()` inside `fmt()`, which mutates a process-wide global
   from inside a `Display` impl. Broken for concurrent use and leaves the global permanently changed.
1. `NO_COLOR` env var not explicitly handled — the `no_color` flag is a separate thing;
   `NO_COLOR` is implicitly handled by `colored`'s auto-detect but only if no override has been
   set, making the interaction fragile.
1. `force_color` / `no_color` mutual exclusion noted as TODO but not enforced.
1. Color resolution duplicated — both `Diff<T>` and `TreeDiff` independently re-implement the
   same `if force_color / if no_color` logic.

______________________________________________________________________

## Step 1 — Implement `parse_color`

Replace the `todo!()` in `parse_color` with a real case-insensitive parser over the named
`colored::Color` variants:

```
"black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
"bright black", "bright red", "bright green", "bright yellow",
"bright blue", "bright magenta", "bright cyan", "bright white"
```

Return `Err` with a helpful message listing valid names if the input doesn't match.

______________________________________________________________________

## Step 2 — Add `DiffSettings::color_mode() -> ColorMode`

Introduce a small enum and a resolver method on `DiffSettings`:

```rust
pub enum ColorMode {
    Always,  // force_color: true
    Never,   // no_color: true OR NO_COLOR env var set
    Auto,    // delegate to colored's TTY detection
}
```

Resolution priority (highest wins):

1. `force_color: true` → `Always`
1. `NO_COLOR` env var is set to a non-empty value → `Never`
1. `no_color: true` → `Never`
1. Otherwise → `Auto`

This makes `NO_COLOR` an explicit, documented first-class check rather than an implicit
side-effect of `colored`'s internals.

______________________________________________________________________

## Step 3 — Add `apply_color` free function in `lib.rs`

```rust
fn apply_color(s: String, color: Color, mode: ColorMode) -> impl Display
```

- `Always` → `s.color(color)` (let colored force ANSI output)
- `Never` → plain `s` (no ANSI codes; use `colored::control::set_override(false)` locally
  or just skip calling `.color()`)
- `Auto` → `s.color(color)` and let `colored`'s TTY detection decide at write time

Shared by both `Diff<T>` and `TreeDiff` so the logic is not duplicated.

______________________________________________________________________

## Step 4 — Rewrite color application in `Display for Diff<T>`

- Remove the `colored::control::set_override()` calls
- Call `settings.color_mode()` once at the top of `fmt()`
- Replace all `.color(left_color)`, `.color(right_color)`, `.dimmed()` calls
  with `apply_color(...)` using the resolved mode

______________________________________________________________________

## Step 5 — Rewrite color application in `Display for TreeDiff`

Same as Step 4:

- Remove `set_override` calls from `fmt_tree_changes`
- Resolve `color_mode` once in `Display::fmt`
- Thread it through to `fmt_tree_changes` as a parameter

______________________________________________________________________

## Key `NO_COLOR` test cases

- `NO_COLOR` unset → color output
- `NO_COLOR=""` (empty string) → treat as not set; color output
- `NO_COLOR=1` → no color output
- `force_color=true` + `NO_COLOR=1` → color output (`force_color` wins)
