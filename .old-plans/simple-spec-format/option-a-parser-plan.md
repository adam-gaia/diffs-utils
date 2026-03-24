# Option A Parser Plan

Drop `**...**` bold markers and `### Inputs`/`### Outputs` sub-headers. All spec
fields appear flat under `## SPEC-ID`, in any order, using plain `Name:` labels.

## New format summary

```markdown
## ECHO-001: echo prints its argument

Optional description text here.

Command: `echo hello`
Exit: 0
Stdout:
```

hello

```
```

Changes from the current format:

- ```` **Command:**\n``` block ```   ```` → `Command: \`echo hello\`\` (inline backtick, no code block)
- `**Exit code:** 0` → `Exit: 0` (renamed, no stars)
- ```` **Stdin:**\n``` block ```   ```` → ```` Stdin:\n``` block ```   ```` (no stars, otherwise same)
- ```` **Stdout:**\n``` block ```  ```` → ```` Stdout:\n``` block ```  ```` (no stars)
- ```` **Stderr:**\n``` block ```  ```` → ```` Stderr:\n``` block ```  ```` (no stars)
- ```` **Env:**\n``` block ```   ```` → ```` Env:\n``` block ```   ```` (no stars)
- `**Workdir:** \`path\``        →  `Workdir: \`path\`\` (no stars)
- `### Inputs` / `### Outputs` → removed entirely

______________________________________________________________________

## Files changed

| File | What changes |
|------|-------------|
| `spec.rs` | `field_name`, `inline_string`, `inline_number`, `spec_description`, `spec`, `exit_code` |
| `spec/inputs.rs` | `command()`, `inputs()` — remove sub-header requirement |
| `spec/outputs.rs` | `outputs()` — remove sub-header requirement; rename "Exit code" → "Exit" |
| `example-specs/option-a.md` | Remove stars from field names |
| `crates/spectacular/docs/specs.md` | Convert dogfood specs to new format |

______________________________________________________________________

## Step 1 — Write failing tests (RED)

Add the following tests to `spec.rs`. All will fail because `field_name` still
requires `**...**` and `command` still requires a multiline block.

### 1a. `test_field_name_plain`

```rust
#[test]
fn test_field_name_plain() {
    let mut input = "Command: ";
    let result = field_name("Command").parse_next(&mut input);
    assert!(result.is_ok());
    assert_eq!(input, " ");
}
```

### 1b. `test_inline_number_plain`

```rust
#[test]
fn test_inline_number_plain() {
    let input = "Exit: 0\n";
    let expected = Ok(0u8);
    assert_eq!(inline_number("Exit").parse(input), expected);
}
```

### 1c. `test_inline_string_plain`

```rust
#[test]
fn test_inline_string_plain() {
    let input = "Foo: `foo bar`\n";
    let expected = Ok(Foo("foo bar".to_string()));
    assert_eq!(inline_string("Foo").parse(input), expected);
}
```

### 1d. `test_parse_command_inline`

```rust
#[test]
fn test_parse_command_inline() {
    let input = "Command: `my-command --flag value`\n";
    let expected = Ok(Command {
        exec: "my-command".to_string(),
        args: vec!["--flag".to_string(), "value".to_string()],
    });
    assert_eq!(command.parse(input), expected);
}
```

### 1e. `test_multiline_field_plain`

````rust
#[test]
fn test_multiline_field_plain() {
    let input = indoc! {r#"
        Name:
        ```
        foobar
        ```
    "#};
    let expected = Ok(FooBar {});
    assert_eq!(multiline_field("Name").parse(input), expected);
}
````

### 1f. `test_parse_stdin_plain`

````rust
#[test]
fn test_parse_stdin_plain() {
    let input = indoc! {r#"
        Stdin:
        ```
        hello program
        ```
    "#};
    let expected = Ok(Stream::from_str("hello program").unwrap());
    assert_eq!(stdin.parse(input), expected);
}
````

### 1g. `test_parse_exit_code_plain`

```rust
#[test]
fn test_parse_exit_code_plain() {
    let input = "Exit: 0\n";
    let expected = Ok(ExitCode::SUCCESS);
    assert_eq!(exit_code.parse(input), expected);
}
```

### 1h. `test_parse_spec_flat`

A complete flat spec with no `### Inputs` / `### Outputs` headers.

````rust
#[test]
fn test_parse_spec_flat() {
    let input = indoc! {r#"
        ## SPEC-001
        Description text goes here

        Command: `foo`
        Stdin:
        ```
        stdin
        ```
        Env:
        ```
        FOO: "foo"
        ```
        Workdir: `/tmp/test`
        Exit: 0
        Stdout:
        ```
        stdout
        ```
        Stderr:
        ```
        stderr
        ```
    "#};
    let expected = Ok(Spec {
        id: ID::from_str("SPEC-001").unwrap(),
        description: Some(Description::from_str("Description text goes here").unwrap()),
        inputs: Inputs {
            command: Command::from_str("foo").unwrap(),
            stdin: Some(Stream::from_str("stdin").unwrap()),
            env: Some(EnvVars::from_tuples(&[("FOO", "foo")])),
            cwd: Some(PathBuf::from("/tmp/test")),
            extra_files: None,
        },
        outputs: ExpectedOutputs {
            stdout: Some(Stream::from_str("stdout").unwrap()),
            stderr: Some(Stream::from_str("stderr").unwrap()),
            code: ExitCode::SUCCESS,
            cwd: None,
            extra_files: None,
        },
    });
    assert_eq!(spec.parse(input), expected);
}
````

### 1i. `test_parse_file_flat`

A two-spec file in the new format.

````rust
#[test]
fn test_parse_file_flat() {
    let input = indoc! {r#"
        # Hello world spec

        Description goes here.

        ## HELLO-001
        Description 1

        Command: `hello`
        Stdout:
        ```
        hello
        ```

        ## HELLO-002
        Description 2

        Command: `hello`
        Stdout:
        ```
        hello
        ```
    "#};
    // ... expected SpecsFile with two specs, same structure as test_parse_file
    assert!(specs_file.parse(input).is_ok());
}
````

______________________________________________________________________

## Step 2 — Implement changes (GREEN)

### 2a. Update `field_name` in `spec.rs`

Remove the `**...**` wrapping. Parse `Name:` instead of `**Name:**`.

```rust
fn field_name<'a>(name: &'static str) -> impl Parser<&'a str, (), ContextError> {
    move |input: &mut &'a str| {
        let _ = name
            .context(StrContext::Label("field name"))
            .context(StrContext::Expected(StrContextValue::Description(name)))
            .parse_next(input)?;
        let _ = ":"
            .context(StrContext::Expected(StrContextValue::Description(
                "colon after field name",
            )))
            .parse_next(input)?;
        Ok(())
    }
}
```

This single change will cause all old `**Name:**` tests to fail — those are updated in step 3.

### 2b. Rename `exit_code` field name in `spec.rs`

Change `inline_number("Exit code")` to `inline_number("Exit")`.

### 2c. Change `command()` from multiline to inline in `spec/inputs.rs`

```rust
pub(crate) fn command(s: &mut &str) -> winnow::Result<Command> {
    inline_string("Command").parse_next(s)
}
```

`Command` already implements `FromStr`, which parses whitespace-separated tokens, so
`inline_string` will work unchanged.

### 2d. Remove `sub_sub_header("Inputs")` from `inputs()` in `spec/inputs.rs`

Delete the `sub_sub_header("Inputs").parse_next(s)?` call at the top of `inputs()`.
The field loop that follows (`repeat(0.., alt(...))`) already handles any order.

### 2e. Remove `sub_sub_header("Outputs")` from `outputs()` in `spec/outputs.rs`

Delete the `sub_sub_header("Outputs").parse_next(s)?` call at the top of `outputs()`.
Rename the `"Exit code"` field reference to `"Exit"`.

### 2f. Update `spec_description` stop condition in `spec.rs`

Currently stops at `\n###`. Change to stop when the current position begins with a
known field name. Add a helper:

```rust
fn is_field_start(s: &str) -> bool {
    const FIELDS: &[&str] = &[
        "Command:", "Stdin:", "Stdout:", "Stderr:",
        "Exit:", "Env:", "Workdir:", "Extra files:",
    ];
    FIELDS.iter().any(|f| s.starts_with(f))
}
```

Then rewrite `spec_description` to consume characters until `is_field_start` is true
at the current position or until a `\n## ` (next spec) is reached:

```rust
fn spec_description(s: &mut &str) -> winnow::Result<Description> {
    let start = *s;
    let mut cur = *s;

    while !cur.is_empty() {
        if cur.starts_with("\n## ") || is_field_start(cur.trim_start_matches('\n')) {
            break;
        }
        cur = &cur[1..];
    }

    let text = &start[..start.len() - cur.len()];
    *s = cur;

    let trimmed = text.trim_matches('\n').trim_end_matches(' ');
    if trimmed.is_empty() {
        return Err(ErrMode::Backtrack(ContextError::new()));
    }
    Description::from_str(trimmed).map_err(|_| ContextError::new())
}
```

### 2g. Update `spec()` in `spec.rs`

The `spec()` function currently calls `inputs` then `opt(outputs)`. Since both
`inputs()` and `outputs()` no longer require their `### ...` headers, they now just
greedily consume whatever fields they recognise.

The current approach of two separate passes works fine because the field sets are
mostly disjoint. The only overlap is `Workdir` and `Extra files`, which appear in both
Inputs and Outputs. For now, keep the two-pass approach and document that Workdir/
Extra files in Outputs are not supported in the flat format (they were already
unimplemented in comparison logic). If needed later, a single merged field loop can
replace the two-pass approach.

No code change needed here beyond removing the `### Inputs`/`### Outputs` headers
in the sub-parsers — `spec()` itself stays the same.

______________________________________________________________________

## Step 3 — Update tests to new format

Update the input strings in all existing tests that used the old `**...**` format.
These tests will be failing after step 2a. The changes are mechanical:

| Old input | New input |
|-----------|-----------|
| `"**Number:** 10\n"` | `"Number: 10\n"` |
| `"**Foo:** \`foo bar\`\\n"`|`"Foo: \`foo bar\`\\n"`| |`"**Exit code:** 0\\n"`|`"Exit: 0\\n"`| |`"**Command:**\\n`\nfoo bar\n`\\n"`|`"Command: \`foo bar\`\\n"`| |`"**Stdin:**\\n`\n...\n`\\n"`|`"Stdin:\\n`\n...\n`\\n"`| |`"**Stdout:**\\n`\n...\n`\\n"`|`"Stdout:\\n`\n...\n`\\n"`| |`"**Stderr:**\\n`\n...\n`\\n"`|`"Stderr:\\n`\n...\n`\\n"`| |`"**Env:**\\n`\n...\n`\\n"`|`"Env:\\n`\n...\n`\\n"`| |`"**Name:**\\n`\nfoobar\n`\\n"`|`"Name:\\n`\nfoobar\n`\\n"`| |`"**Args:**\\n`\n...\n`\\n"`|`"Args:\\n`\n...\n`\\n"`| | HELLO_FULL_SPEC / HELLO_SMALL_SPEC constants | Rewrite to flat format | |`test_parse_spec`input | Rewrite to flat format | |`test_parse_file\` input | Rewrite to flat format |

Also delete the `test_parse_sub_sub_header` test (or keep it if `sub_sub_header` is
kept for other purposes — it can stay in the parser as dead code for now).

______________________________________________________________________

## Step 4 — Update `example-specs/option-a.md`

Remove `**...**` from all field names. Change Command from multiline block to inline.
Rename `Exit code` to `Exit`. (These are already in the right structure, just need
the stars stripped.)

______________________________________________________________________

## Step 5 — Update `crates/spectacular/docs/specs.md`

Convert the three dogfood specs to the new format. Run
`target/debug/specs crates/spectacular/docs/specs.md` to verify all still pass.

______________________________________________________________________

## Non-changes (out of scope)

- `Workdir:` for outputs (checking post-run working dir) is not supported in flat
  format — this was already unimplemented in comparison logic
- `Args:` field — currently unused by spectacular, keep it as-is
- `Extra files:` output comparison — already marked TODO, no change
- `sub_sub_header` helper — keep it in `spec.rs` in case it's useful later
