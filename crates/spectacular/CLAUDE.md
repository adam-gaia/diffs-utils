# spectacular

A command-line test runner that executes programs against YAML spec files and
reports pass/fail for each spec. The binary is named `specs`.

Usage: `specs <FILE>`

## Architecture

```
main.rs          CLI entry point — parse args, load spec file, run all specs, print report
spec.rs          SpecsFile loader (serde_yaml_ng) + top-level types + build logic
spec/yaml_types.rs  Raw serde deserialization targets (RawSpecFile, RawInput, RawExpect, RawSpec)
spec/inputs.rs   Inputs struct; holds Command, Stdin, Env, Workdir, ExtraFiles
spec/outputs.rs  ExpectedOutputs + CompOutputs/ProcessDiffs comparison logic
spec/command.rs  Command type — exec name + arg list
spec/id.rs       Spec ID type (PREFIX-N format, built from prefix + 1-indexed counter)
spec/stream.rs   Stream type (stdout/stderr content)
spec/files.rs    Files type (YAML file tree for extra_files)
spec/file_tree.rs FileTree re-export (delegates to file_tree crate)
spec/description.rs  Spec description type
spec/pattern.rs  Pattern matching ([..], [...], [CWD], [HOME], etc.)
spec/inputs/env.rs  EnvVars type
```

Dependencies: `different` (diffs), `file_tree` (filesystem trees), `report` (output formatting).

## Spec file format

YAML with a fixed schema. Parsed by `serde_yaml_ng` via `SpecsFile::read`.

```yaml
prefix: "PREFIX"

# Optional file-level defaults (inherited by all specs unless overridden)
input:
  cmd: "my-program"
  args: []
  env: {}
  cwd: null
  stdin: null

expect:
  stdout: null
  stdout_file: null
  stderr: null
  stderr_file: null
  exit: null  # defaults to 0

specs:
  - name: My first spec        # or use 'test:' as an alias for 'name:'
    input:
      cmd: "my-program"        # overrides file-level cmd
      args: ["--flag", "val"]
      env:
        KEY: "value"           # merged with file-level env (spec wins on conflicts)
      cwd: "./relative/path"   # resolved relative to the spec file
      stdin: "piped input\n"
    expect:
      stdout: "expected output\n"
      stderr: ""
      exit: 0
```

### Merge rules

| Field | Rule |
|-------|------|
| `cmd` | spec wins; file is fallback |
| `args` | spec wins entirely (if non-empty); otherwise file's args |
| `env` | file env merged with spec env; spec keys override file keys |
| `cwd` | spec wins; file is fallback |
| `stdin` | spec wins; file is fallback |
| `stdout` / `stderr` | spec wins; file is fallback |
| `exit` | spec wins; file is fallback; default 0 if neither specified |

### Spec ID format

IDs are assigned automatically: `PREFIX-N` where `PREFIX` is the file-level `prefix`
field and `N` is the 1-based index of the spec within the file. IDs are not stored in
the YAML — they're computed during build.

### stdout / stderr

`stdout: ""` → `Option::Some("")` → matches actual empty stdout.
Omitting `stdout:` → `Option::None` → `Output::Missing`, which fails comparison with
any actual output. Write `stdout: ""` to assert empty stdout.

`stdout_file` and `stdout` are mutually exclusive; same for `stderr_file` and `stderr`.
`stdout_file` paths are resolved relative to the spec file.

### Pattern codes

Pattern codes embedded in `stdout`/`stderr` strings work transparently:

- `[..]` — matches rest of current line
- `[...]` — skips zero or more intermediate lines
- `[CWD]` — matches the test's working directory path
- `[HOME]` — matches the `HOME` environment variable

## Execution flow (`main.rs`)

1. Parse the spec file via `SpecsFile::read` (YAML deserialize + build)
1. For each spec:
   a. Create a temp dir; copy `inputs.cwd` into it if specified
   b. Resolve the executable via `which`
   c. Spawn the process with args, env, working dir, and optional stdin
   d. Capture stdout, stderr, exit code
   e. Wrap actual outputs in `CompOutputs`, convert expected outputs to `CompOutputs`
   f. Call `CompOutputs::compare` to produce `ProcessDiffs`
   g. Build a `ReportItem` (PASS/FAIL) from `ProcessDiffs::is_clean()`
1. Build a `Report` from all items and `println!` it

## Comparison logic (`spec/outputs.rs`)

`CompOutputs::compare` diffs each output field using the `different` crate:

| Field | How compared | Missing = skip? |
|--------------|---------------------------------------------------|-----------------|
| `code` | `char_diff_t` on Display strings | No (defaults 0) |
| `stdout` | `line_diff_t` on Display strings | No |
| `stderr` | `line_diff_t` on Display strings | No |
| `working_dir`| `file_tree` diff (TreeChanges) | Yes |
| `extra_files`| Not yet implemented — always passes | N/A |

## Dogfood specs

`docs/specs.yaml` contains specs for `specs` itself. Run them with:

```
specs docs/specs.yaml
```

(requires `specs` to be on PATH)

## Error messages

YAML syntax errors surface as `"YAML parse error in <path>: <serde_yaml_ng message>"`.
Build-level errors (missing `cmd`, missing `name`, mutual exclusivity) are plain
`anyhow` strings, e.g.:

- `spec 'Missing cmd' has no cmd (not provided at file or spec level)`
- `spec at index 0 has no 'name' or 'test' field`
- `spec 'Foo': cannot specify both stdout and stdout_file`

## TODOs

- Implement `extra_files` comparison in `CompOutputs::compare`
- Report header name is hardcoded as `"TODO: report name"` in `main.rs`
- Accept multiple spec files as input
- `parse_indent` is `todo!()` — the `--indent` CLI flag is unimplemented
- `parse_color` is implemented but the `--left-color`/`--right-color` CLI flags need
  wiring through to the diff settings used in `run_test`
