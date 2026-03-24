# Spec Linting Plan

Add `specs lint <files>` and `specs verify <files>` subcommands. Linting parses each
file and reports errors without running specs. Verify runs lint first; if lint fails it
stops and shows errors without running any specs.

______________________________________________________________________

## New CLI shape

```
specs lint <FILE>...       # parse files, report errors, exit 0/1
specs verify <FILE>...     # lint then run specs; lint failure skips run
```

Old `specs <FILE>` goes away. `specs` with no args still prints help and exits 2
(preserved by `arg_required_else_help = true`).

### Exit codes

| Situation | Exit code |
|-----------|-----------|
| `lint` — all files OK | 0 |
| `lint` — any file has a parse error | 1 |
| `verify` — lint failed | 1 |
| `verify` — lint passed, all specs passed | 0 |
| `verify` — lint passed, some specs failed | 0 (no change from current behavior) |

______________________________________________________________________

## Output formats

### `specs lint` success

```
Linted 2 file(s): OK
```

(to stdout)

### `specs lint` failure

```
Lint error in path/to/file.md:
error: expected 'Command:'
  |
3 | Cmnd: `foo`
  | ----
```

(to stderr, one block per failing file; all files processed before exiting)

### `specs verify` lint failure

Same as `lint` failure output, then no report is printed.

### `specs verify` success

Normal report output (unchanged).

______________________________________________________________________

## Files changed

| File | Change |
|------|--------|
| `crates/spectacular/src/main.rs` | Restructure CLI, add lint/verify dispatch |
| `crates/spectacular/test-fixtures/bad-spec.md` | New — intentionally malformed spec file |
| `crates/spectacular/docs/specs.md` | Update all 3 specs + add 2 new ones |

______________________________________________________________________

## Step 1 — Restructure `Cli` in `main.rs`

Replace the current flat `Cli` with a subcommand enum. Uses `clap::Subcommand` which
is already available (clap is an existing dep).

```rust
#[derive(Debug, Parser)]
#[command(arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Parse spec files and report any format errors. Does not run specs.
    Lint {
        /// One or more spec files to lint
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Lint spec files and, if they are valid, run the specs inside them.
    Verify {
        /// One or more spec files to lint and run
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
}
```

Add `use clap::Subcommand;` to the imports.

______________________________________________________________________

## Step 2 — Add `load_files` helper

Parses all files, returning success or error per file. Used by both `cmd_lint` and
`cmd_verify` so files are only read once.

```rust
fn load_files(paths: &[PathBuf]) -> Vec<(PathBuf, Result<SpecsFile>)> {
    paths
        .iter()
        .map(|p| (p.clone(), SpecsFile::read(p)))
        .collect()
}
```

______________________________________________________________________

## Step 3 — Add `print_lint_errors` helper

Prints lint failures to stderr in the format shown above. Called by both `cmd_lint`
and `cmd_verify`.

```rust
fn print_lint_errors(errors: &[(PathBuf, anyhow::Error)]) {
    for (path, err) in errors {
        eprintln!("Lint error in {}:", path.display());
        eprintln!("{err}");
    }
}
```

______________________________________________________________________

## Step 4 — Add `cmd_lint` function

```rust
fn cmd_lint(paths: Vec<PathBuf>) -> Result<()> {
    let loaded = load_files(&paths);

    let errors: Vec<(PathBuf, anyhow::Error)> = loaded
        .into_iter()
        .filter_map(|(p, r)| r.err().map(|e| (p, e)))
        .collect();

    if errors.is_empty() {
        println!("Linted {} file(s): OK", paths.len());
        Ok(())
    } else {
        print_lint_errors(&errors);
        bail!("") // causes main to exit non-zero; empty message avoids double-printing
    }
}
```

**Note on the error exit:** `main() -> Result<()>` prints the anyhow error message
when it propagates. To avoid printing a redundant "Error: " line after the lint
errors are already printed, `bail!("")` produces an empty message. Alternatively,
use `std::process::exit(1)` directly. Either approach is fine; pick the one that
avoids ugly double output.

The cleaner approach is to use `std::process::exit`:

```rust
fn cmd_lint(paths: Vec<PathBuf>) -> Result<()> {
    let loaded = load_files(&paths);

    let errors: Vec<(PathBuf, anyhow::Error)> = loaded
        .into_iter()
        .filter_map(|(p, r)| r.err().map(|e| (p, e)))
        .collect();

    if errors.is_empty() {
        println!("Linted {} file(s): OK", paths.len());
    } else {
        print_lint_errors(&errors);
        std::process::exit(1);
    }
    Ok(())
}
```

______________________________________________________________________

## Step 5 — Refactor `cmd_verify` (was `main` body)

The existing report-building logic moves into `cmd_verify`. It calls `load_files`
first, checks for errors, and only proceeds to run specs if lint passes.

```rust
fn cmd_verify(paths: Vec<PathBuf>) -> Result<()> {
    // Step 1: lint
    let loaded = load_files(&paths);
    let errors: Vec<(PathBuf, anyhow::Error)> = loaded
        .iter()
        .filter_map(|(p, r)| r.as_ref().err().map(|e| (p.clone(), anyhow::anyhow!("{e}"))))
        .collect();

    if !errors.is_empty() {
        print_lint_errors(&errors);
        std::process::exit(1);
    }

    // Step 2: run specs
    let files: Vec<SpecsFile> = loaded
        .into_iter()
        .map(|(_, r)| r.expect("lint passed"))
        .collect();

    let left_name = String::from("actual");
    let right_name = String::from("expected");
    let diff_settings = DiffSettings::default().names(left_name, right_name);

    let report = build_report(files, &diff_settings)?;
    println!("{report}");
    Ok(())
}
```

Rename the existing `report` function to `build_report` to avoid a name clash with
the `Report` type in scope.

______________________________________________________________________

## Step 6 — Update `main()`

```rust
fn main() -> Result<()> {
    env_logger::init();
    let args = Cli::parse();

    match args.command {
        Commands::Lint { files } => cmd_lint(files),
        Commands::Verify { files } => cmd_verify(files),
    }
}
```

______________________________________________________________________

## Step 7 — Create `crates/spectacular/test-fixtures/bad-spec.md`

A file with a recognisable parse error, used for dogfood specs. Minimal content that
will fail the parser predictably:

```markdown
# Bad spec file

This file is intentionally malformed for testing lint failure.

## SPEC-001

Cmnd: `specs`
Exit: 0
```

`Cmnd:` is not a recognised field name. The parser will consume it as description text
and then fail when it sees `Exit:` without having found `Command:` (which is required).

______________________________________________________________________

## Step 8 — Update `crates/spectacular/docs/specs.md`

The current three specs need to be updated and two new ones added.

### SPEC-001 (update): no args still exits 2

No change needed — `arg_required_else_help = true` is preserved, so `specs` with no
args still prints help to stderr and exits 2. The help text will change (now shows
subcommands instead of `<FILE>`). Update the expected stderr to match the new clap
output. **Verify the exact text by running `specs` after implementing.**

### SPEC-002 (update): `--help` shows subcommands

`specs --help` output changes — now shows `lint` and `verify` subcommands. Update
the expected stdout. **Verify exact text after implementing.**

### SPEC-003 (update): nonexistent file via `verify`

Change command from `specs /nonexistent/file.md` to
`specs verify /nonexistent/file.md`.

The behavior changes: previously the error came from `fs_err` IO (exit via anyhow).
Now it comes from the lint step, printed to stderr via `print_lint_errors`, then
`std::process::exit(1)`. The error message will be slightly different — prefixed
with `Lint error in /nonexistent/file.md:` followed by the OS error. **Verify exact
output after implementing.**

### SPEC-004 (new): `lint` on a valid file succeeds

```markdown
## SPEC-004

Running lint on a valid spec file exits 0 and prints an OK message.

Command: `specs lint docs/specs.md`
Exit: 0
Stdout:
```

Linted 1 file(s): OK

```
Stderr:
```

```
```

Note: requires `specs` and `docs/specs.md` accessible from the working directory.
Use `Workdir:` pointing at the `crates/spectacular/` directory if needed, or adjust
the command path.

### SPEC-005 (new): `lint` on a bad file fails

```markdown
## SPEC-005

Running lint on a malformed spec file exits 1 and prints an error to stderr.
The first line of stderr names the file.

Command: `specs lint test-fixtures/bad-spec.md`
Exit: 1
Stdout:
```

```
Stderr:
```

Lint error in test-fixtures/bad-spec.md:
\<error text — verify after implementing>

```
```

______________________________________________________________________

## Step 9 — Build and verify

```
cargo build --package spectacular
PATH="$PATH:$(pwd)/target/debug" \
  target/debug/specs verify crates/spectacular/docs/specs.md
```

All 5 dogfood specs should pass.

______________________________________________________________________

## Design notes / future work

- **Multiple file lint errors:** `cmd_lint` collects errors from all files before
  exiting, so the user sees all problems at once rather than stopping at the first.

- **`verify` exit code on spec failure:** Currently the binary exits 0 even when
  specs fail (it just prints a failing report). This plan preserves that behavior.
  If a non-zero exit for spec failures is wanted, `cmd_verify` can inspect the
  `Report` for failures and call `std::process::exit(2)`.

- **`load_files` error borrowing:** The `filter_map` in `cmd_verify` has to clone
  the path and re-format the error because `anyhow::Error` is not `Clone`. The
  cleanest way to avoid this is to collect into `Vec<(PathBuf, Result<SpecsFile>)>`
  and do two passes: one to check for errors, one to unwrap successes. See the
  implementation sketch above.

- **Streaming lint output:** For large batches, output could be flushed per-file.
  Not necessary at this scale.
