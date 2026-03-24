# Plan: Migrate `spectacular` from Markdown to YAML Spec Format

## Overview

Replace the entire `winnow`-based Markdown parser with `serde_yaml_ng` deserialization. The public types consumed by `main.rs` (`Spec`, `SpecsFile`, `Inputs`, `ExpectedOutputs`, `Command`, `ID`) keep the same shapes; only how they are produced changes. `winnow` and `annotate-snippets` are removed from dependencies entirely.

______________________________________________________________________

## Phase 1 — New raw YAML types (add-only, no breakage)

**Approach:** Create a new private module with serde types and write tests against it. The existing Markdown path continues working throughout.

### 1.1 Create `src/spec/yaml_types.rs`

Define these raw deserialization structs:

```rust
// Private to spec — raw serde target before merge/build
#[derive(Debug, Deserialize)]
pub(super) struct RawSpecFile {
    pub prefix: String,
    #[serde(default)]
    pub input: RawInput,
    #[serde(default)]
    pub expect: RawExpect,
    pub specs: Vec<RawSpec>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct RawInput {
    pub cmd: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    pub cwd: Option<PathBuf>,
    pub stdin: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct RawExpect {
    pub stdout: Option<String>,
    pub stdout_file: Option<PathBuf>,
    pub stderr: Option<String>,
    pub stderr_file: Option<PathBuf>,
    pub exit: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RawSpec {
    pub name: Option<String>,
    #[serde(rename = "test")]
    pub test: Option<String>,
    #[serde(default)]
    pub input: RawInput,
    #[serde(default)]
    pub expect: RawExpect,
}

impl RawSpec {
    pub(super) fn effective_name(&self) -> Option<&str> {
        self.name.as_deref().or(self.test.as_deref())
    }
}
```

**Design decisions:**

- `RawExpect::exit` is `Option<i32>` so "not specified" is distinguishable from "explicitly 0" — default of 0 is applied during merging, not deserialization.
- `env` is `HashMap<String, String>` — natural merge target.
- `stdout`/`stdout_file` are both `Option` — mutual exclusivity is enforced during building, not deserialization.
- File-level `expect` field (`RawSpecFile::expect`) enables file-level stdout/exit defaults, symmetrically with `input`.

### 1.2 Write unit tests (in `yaml_types.rs`)

Write these tests; they should pass immediately once the types compile:

| Test | What it checks |
|------|----------------|
| `test_parse_minimal_file` | `prefix`, single spec, `name`, `args`, `exit` |
| `test_parse_file_level_defaults` | `cmd` and `env` at file level; spec level has neither |
| `test_parse_test_alias` | `test:` key instead of `name:` → `effective_name()` returns it |
| `test_parse_stdout_file` | `stdout_file` path is deserialized |
| `test_env_absent_at_spec_level_is_empty` | spec-level `env` defaults to empty map |
| `test_parse_multiple_specs` | 3-spec file → `specs.len() == 3` |
| `test_parse_file_level_expect` | file-level `expect.exit` |

### 1.3 Add `mod yaml_types;` to `spec.rs`

Add `mod yaml_types;` (private, not `pub`) near the top of `spec.rs`.

______________________________________________________________________

## Phase 2 — Merge/build layer (add-only, no breakage)

### 2.1 Add `EnvVars::from_map` to `spec/inputs/env.rs`

```rust
pub fn from_map(map: HashMap<String, String>) -> Self { Self(map) }
```

### 2.2 Implement `build_specs_file` in `spec.rs`

Add a new function (not yet wired to `SpecsFile::read`):

**Merge algorithm (pseudocode):**

```
merge_input(file, spec):
    cmd  = spec.cmd  OR file.cmd            (spec wins; file is fallback)
    args = spec.args if non-empty ELSE file.args   (spec wins entirely)
    env  = file.env MERGED WITH spec.env     (spec keys override file keys)
    cwd  = spec.cwd  OR file.cwd
    stdin= spec.stdin OR file.stdin

merge_expect(file, spec):
    stdout      = spec.stdout      OR file.stdout
    stdout_file = spec.stdout_file OR file.stdout_file
    stderr      = spec.stderr      OR file.stderr
    stderr_file = spec.stderr_file OR file.stderr_file
    exit        = spec.exit        OR file.exit   UNWRAP_OR 0
```

**Build function:**

```
build_specs_file(raw: RawSpecFile, spec_file_path: &Path) -> Result<SpecsFile>:

    spec_file_dir = spec_file_path.parent()
    prefix = raw.prefix

    for (index, raw_spec) in raw.specs.enumerate():
        name = raw_spec.effective_name()
               or bail "spec at index {index} has no 'name' or 'test' field"

        merged_input  = merge_input(&raw.input,  &raw_spec.input)
        merged_expect = merge_expect(&raw.expect, &raw_spec.expect)

        cmd_str = merged_input.cmd
                  or bail "spec '{name}' has no cmd (not provided at file or spec level)"

        // Validate mutual exclusivity
        if stdout AND stdout_file both Some → bail "spec '{name}': cannot specify both stdout and stdout_file"
        if stderr AND stderr_file both Some → bail "..."

        // Load stream content
        stdout = match (merged_expect.stdout, merged_expect.stdout_file):
            (Some(s), _)     → Some(Stream::from(s))
            (_, Some(path))  → Some(load_stream_file(spec_file_dir, path)?)
            (None, None)     → None

        stderr = (same pattern)

        // Resolve cwd relative to spec file
        cwd = merged_input.cwd.map(|p| spec_file_dir.join(p))

        id = ID::new(prefix.clone(), NonZeroUsize::try_from(index + 1).unwrap())

        push Spec {
            id,
            description: Some(Description::from_str(name).unwrap()),
            inputs: Inputs {
                command: Command { exec: cmd_str, args: merged_input.args },
                stdin: merged_input.stdin.map(Stream::from),
                env: if env.is_empty() { None } else { Some(EnvVars::from_map(env)) },
                cwd,
                extra_files: None,
            },
            outputs: ExpectedOutputs {
                stdout,
                stderr,
                code: ExitCode::from(merged_expect.exit),
                cwd: None,
                extra_files: None,
            },
        }

    SpecsFile { header: FileHeader { title: prefix, description: None }, specs }
```

**`load_stream_file`:**

```rust
fn load_stream_file(base: &Path, rel: &Path) -> Result<Stream> {
    let abs = base.join(rel);
    let s = fs::read_to_string(&abs)
        .with_context(|| format!("loading stdout_file {:?}", abs))?;
    Ok(Stream::from(s))
}
```

### 2.3 Write unit tests for build layer (in `spec.rs` `#[cfg(test)]`)

| Test | What it checks |
|------|----------------|
| `test_build_id_first` | index 0 → ID displays as `"SPEC-1"` |
| `test_build_id_tenth` | index 9 → `"SPEC-10"` |
| `test_build_env_merge_spec_wins` | `FOO=file,BAR=file` + `FOO=spec` → `FOO=spec, BAR=file` |
| `test_build_cmd_spec_overrides` | spec `cmd` wins over file `cmd` |
| `test_build_cmd_fallback_to_file` | spec has no `cmd`, file has `cmd` → uses file's |
| `test_build_exit_defaults_zero` | neither level specifies `exit` → `ExitCode(0)` |
| `test_build_exit_spec_wins` | file `exit: 0`, spec `exit: 1` → `ExitCode(1)` |
| `test_build_name_required_error` | spec with neither `name:` nor `test:` → `Err` containing `"no 'name' or 'test'"` |
| `test_build_cmd_required_error` | no `cmd` at any level → `Err` containing `"no cmd"` |
| `test_build_stdout_and_file_mutually_exclusive` | both `stdout` and `stdout_file` → `Err` |
| `test_build_stdout_file_loaded` | temp file with content, `stdout_file` points to it → `Stream` contains that content |
| `test_build_round_trip` | full minimal YAML → `SpecsFile` → verify `id`, `name`, `exec`, `args` |
| `test_build_cwd_resolved_relative` | `cwd: ./foo` + spec file at `/tmp/s.yaml` → `inputs.cwd == /tmp/foo` |

______________________________________________________________________

## Phase 3 — Wire new path into `SpecsFile::read`

**This is the first breaking change.** After this step the Markdown path is gone.

### 3.1 Replace `SpecsFile::read` in `spec.rs`

```rust
pub fn read(path: &Path) -> Result<Self> {
    let contents = fs::read_to_string(path)?;
    let raw: RawSpecFile = serde_yaml_ng::from_str(&contents)
        .map_err(|e| anyhow!("YAML parse error in {}: {}", path.display(), e))?;
    build_specs_file(raw, path)
}
```

### 3.2 Delete old `spec.rs` tests for winnow parsers

Delete the entire `#[cfg(test)]` block in `spec.rs` (all ~30 parser tests). The build tests from Phase 2.3 remain.

### 3.3 Delete `src/spec/id.rs` winnow tests and parser

Remove the 7 tests in `id.rs`, plus `id_prefix`, `id_number`, `id` (winnow parsers), and `FromStr for ID`. Keep `NonZeroUsize`, `ID`, `ID::new`, `Display for ID`.

______________________________________________________________________

## Phase 4 — Remove winnow parsers from all modules

Work module by module; after each, run `cargo build` to confirm it still compiles.

### 4.1 `src/spec/outputs/return_code.rs`

Remove: `exit_code` fn, `FromStr for ExitCode`, winnow imports.
Keep: `ExitCode`, `From<i32>`, `Display`, `Default`.

### 4.2 `src/spec/stream.rs`

Remove: `stream` fn, `FromStr for Stream`, winnow imports.
Keep: `Stream`, `From<String>`, `Display`, `as_bytes`.

### 4.3 `src/spec/command.rs`

Remove: `args` fn, `command` fn, `FromStr for Command`, winnow imports.
Keep: `Command { exec, args }`, `exec()`, `args()`.

### 4.4 `src/spec/inputs/args.rs`

**Delete the file.** Remove `pub mod args; pub use args::Args;` from `inputs.rs`. `Args` only existed for the Markdown multiline args block; the new format uses `Vec<String>` directly.

### 4.5 `src/spec/inputs.rs`

Remove: `inputs` fn, `InputField` enum, `input_command`/`input_stdin`/`input_env`/`input_workdir`/`input_extra_files` fns, all winnow imports.
Keep: `Inputs` struct and its fields (unchanged).

### 4.6 `src/spec/outputs.rs`

Remove: `outputs` fn, `OutputField` enum, `output_stdout`/`output_stderr`/`output_exit_code`/`output_workdir`/`output_extra_files` fns, all winnow imports, and the `use crate::spec::{..., exit_code as parse_exit_code, ...}` import line.
Keep: `ExpectedOutputs`, `CompOutputs`, `ProcessDiffs`, `StreamDiff`, `compare_stream`, both `TryFrom` impls, all `Display` impls.

### 4.7 `src/spec.rs`

Remove: `word`, `emptyline`, `optemptylines`, `header`, `sub_header`, `sub_sub_header`, `field_name`, `inline_string`, `inline_number`, `indent`, `backticks`, `markdown_block`, `inline_block`, `multiline_field`, `yaml_field`, `rest_of_line`, `spec_id`, `spec_description`, `spec` (parser fn), `file_title`, `file_description`, `file_header` (parser fn), `specs` (parser fn), `specs_file` (parser fn), `workdir`, `extra_files`, `stream`, `stdout`, `stderr`, `env`, `exit_code`, `args`, `IsNumber` trait, all winnow imports.
Keep: `Spec`, `SpecsFile`, `FileHeader`, `SpecsFile::read`, `SpecsFile::specs`, `SpecsFile::header`, all `mod`/`use` re-exports.

### 4.8 `src/spec/error.rs`

**Delete the file.** Remove `mod error; pub use error::ParseError;` from `spec.rs`. This module only wrapped `winnow::error::ParseError`.

### 4.9 `src/lib.rs`

Remove all winnow imports (copied there historically but unused at the library surface).

### 4.10 `Cargo.toml`

Remove `winnow` from `[dependencies]`.
Remove `annotate-snippets` from `[dependencies]` (only used in the now-deleted `error.rs`).

______________________________________________________________________

## Phase 5 — Rewrite test fixtures

### 5.1 Create `test-fixtures/bad-spec.yaml`

Design to trigger a deterministic build-level validation error:

```yaml
prefix: "SPEC"
specs:
  - name: Missing cmd
    expect:
      exit: 0
```

Expected error: `spec 'Missing cmd' has no cmd (not provided at file or spec level)`

Delete `test-fixtures/bad-spec.md`.

### 5.2 Create `test-fixtures/pattern-matching.yaml`

```yaml
prefix: "PAT"
specs:
  - name: "[..] matches rest of line"
    input:
      cmd: "echo"
      args: ["hello", "world"]
    expect:
      stdout: "hello [..]\n"
      stderr: ""
      exit: 0

  - name: "[...] skips intermediate lines"
    input:
      cmd: "printf"
      args: ["first\nmiddle\nlast\n"]
    expect:
      stdout: "first\n[...]\nlast\n"
      stderr: ""
      exit: 0

  - name: "[...] at end matches remaining output"
    input:
      cmd: "printf"
      args: ["start\nextra1\nextra2\n"]
    expect:
      stdout: "start\n[...]\n"
      stderr: ""
      exit: 0

  - name: "[CWD] matches test working directory"
    input:
      cmd: "pwd"
      cwd: "."
    expect:
      stdout: "[CWD]\n"
      stderr: ""
      exit: 0

  - name: "[HOME] matches HOME env var"
    input:
      cmd: "printenv"
      args: ["HOME"]
    expect:
      stdout: "[HOME]\n"
      stderr: ""
      exit: 0
```

Delete `test-fixtures/pattern-matching.md`.

### 5.3 Create `docs/specs.yaml` and delete `docs/specs.md`

```yaml
prefix: "SPEC"

specs:
  - name: No args prints usage
    input:
      cmd: "specs"
    expect:
      stdout: ""
      stderr: "Usage: specs <COMMAND>\n\nCommands:\n[...]\n\nOptions:\n[...]\n\n"
      exit: 2

  - name: --help flag prints full usage
    input:
      cmd: "specs"
      args: ["--help"]
    expect:
      stdout: |
        Usage: specs <COMMAND>

        Commands:
          lint    Parse spec files and report any format errors. Does not run specs
          verify  Lint spec files and, if they are valid, run the specs inside them
          help    Print this message or the help of the given subcommand(s)

        Options:
          -h, --help  Print help

      stderr: ""
      exit: 0

  - name: Nonexistent file prints lint error
    input:
      cmd: "specs"
      args: ["verify", "/nonexistent/file.yaml"]
    expect:
      stdout: ""
      stderr: |
        Lint error in /nonexistent/file.yaml:
        No such file or directory (os error 2)

      exit: 1

  - name: Lint valid spec file exits 0
    input:
      cmd: "specs"
      args: ["lint", "docs/specs.yaml"]
    expect:
      stdout: "Linted 1 file(s): OK\n"
      stderr: ""
      exit: 0

  - name: Lint malformed spec file exits 1
    input:
      cmd: "specs"
      args: ["lint", "test-fixtures/bad-spec.yaml"]
    expect:
      stdout: ""
      stderr: |
        Lint error in test-fixtures/bad-spec.yaml:
        spec 'Missing cmd' has no cmd (not provided at file or spec level)

      exit: 1
```

______________________________________________________________________

## Phase 6 — Update documentation

Update `CLAUDE.md`:

- Replace spec file format description (Markdown → YAML)
- Remove "Parser quirks" section; add YAML-specific notes
- Update module descriptions for deleted/changed files
- Remove all references to winnow, `sub_header`, `markdown_block`, etc.

Update `README.md` to reference `.yaml` extension.

______________________________________________________________________

## Sequencing

Phases must execute in this order to minimize broken-state time:

1. **Phase 1** — add `yaml_types.rs` and write tests. No existing code changes. Zero breakage.
1. **Phase 2** — add `build_specs_file` and merge logic; add `EnvVars::from_map`. Still additive. Zero breakage.
1. **Phase 2.3** — add build-layer tests to `spec.rs` test block. Zero breakage.
1. **Phase 3** — wire `SpecsFile::read` to new path; delete old winnow parser tests. **First breakage point.** All Markdown fixtures stop working here.
1. **Phase 5** — rewrite all three fixture files (bad-spec, pattern-matching, docs/specs) to YAML. Dogfood tests pass again.
1. **Phase 4** — delete winnow parsers module by module; run `cargo build` after each. Delete `error.rs`, `args.rs`. Remove deps from `Cargo.toml`.
1. **Phase 6** — documentation updates.

> **Low-risk alternative for step 4:** Keep `SpecsFile::read` dispatching on file extension during transition (`.md` → old winnow path, `.yaml` → new YAML path), rewrite fixtures to `.yaml`, then delete the Markdown path and winnow entirely. This keeps dogfood tests green throughout.

______________________________________________________________________

## Key Implementation Notes

**`winnow` removal is total.** After Phase 4, `winnow` appears nowhere in `spectacular`. `serde_yaml_ng` (already a dependency) handles all parsing.

**`main.rs` is untouched.** `Spec`, `SpecsFile`, `Inputs`, `ExpectedOutputs`, `Command` public API is preserved identically. `exec_command` uses `inputs.command.exec()` and `inputs.command.args()` unchanged.

**`FromStr for Spec` is deleted.** Used only in now-deleted tests.

**`stdout: ""` vs omitting stdout.** `stdout: ""` → `Option::Some("")` → `Output::Exists(Stream(""))`, which matches actual empty stdout. Omitting `stdout:` entirely → `Option::None` → `Output::Missing`, which fails comparison. Spec writers must write `stdout: ""` to assert empty stdout — exactly analogous to an empty Markdown block in the old format.

**`[...]` in YAML strings.** Pattern codes embedded in YAML `stdout`/`stderr` strings work transparently. `has_pattern_codes` detects them and the pattern matcher handles them. No special YAML treatment needed.

**Error messages.** YAML syntax errors surface as `"YAML parse error in <path>: <serde_yaml_ng message>"`. Build-level errors (missing `cmd`, missing `name`, mutual exclusivity) are plain `anyhow` strings. The dogfood SPEC-5 tests for a build-level error specifically to keep the message deterministic across `serde_yaml_ng` versions.

______________________________________________________________________

## Files Changed Summary

| File | Action | Notes |
|------|--------|-------|
| `src/spec/yaml_types.rs` | **CREATE** | Raw serde types; Phase 1 |
| `src/spec.rs` | **HEAVILY REWRITE** | Remove all winnow; add `build_specs_file`; new `SpecsFile::read`; replace test block |
| `src/spec/id.rs` | **MODIFY** | Remove winnow parser + 7 tests; keep `ID`, `NonZeroUsize`, `Display` |
| `src/spec/inputs.rs` | **MODIFY** | Remove all winnow parsers; keep `Inputs` struct |
| `src/spec/inputs/env.rs` | **MODIFY** | Add `from_map` constructor |
| `src/spec/inputs/args.rs` | **DELETE** | `Args` type obsolete |
| `src/spec/outputs.rs` | **MODIFY** | Remove winnow parsers + imports; keep all comparison logic |
| `src/spec/outputs/return_code.rs` | **MODIFY** | Remove winnow; keep `ExitCode` type |
| `src/spec/command.rs` | **MODIFY** | Remove winnow parser; keep `Command` struct + accessors |
| `src/spec/stream.rs` | **MODIFY** | Remove winnow; keep `Stream` + `From<String>` |
| `src/spec/error.rs` | **DELETE** | Wrapped winnow errors only |
| `src/spec/description.rs` | **NO CHANGE** | Pure value type |
| `src/spec/pattern.rs` | **NO CHANGE** | Self-contained; 22 tests kept |
| `src/spec/file_tree.rs` | **NO CHANGE** | Re-export |
| `src/spec/files.rs` | **NO CHANGE** | `Files` type; still TODO |
| `src/lib.rs` | **MODIFY** | Remove unused winnow imports |
| `src/main.rs` | **NO CHANGE** | Public API unchanged |
| `Cargo.toml` | **MODIFY** | Remove `winnow`, `annotate-snippets` |
| `docs/specs.md` | **DELETE** | Replaced by `docs/specs.yaml` |
| `docs/specs.yaml` | **CREATE** | 5 dogfood specs in YAML format |
| `test-fixtures/bad-spec.md` | **DELETE** | Replaced by `test-fixtures/bad-spec.yaml` |
| `test-fixtures/bad-spec.yaml` | **CREATE** | Triggers build-level "no cmd" error |
| `test-fixtures/pattern-matching.md` | **DELETE** | Replaced by YAML version |
| `test-fixtures/pattern-matching.yaml` | **CREATE** | 5 pattern tests in YAML format |
| `CLAUDE.md` | **UPDATE** | Reflect new format, remove winnow references |
