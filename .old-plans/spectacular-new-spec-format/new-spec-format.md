# New spec format

Switching from markdown to yaml for specs.
Use serde-yaml-ng for yaml parsing.

Here an annotated example of the new spec format

```yaml

---
# This is an example spec file for a simple compiler 
prefix: "JANIE"
# We no longer have to manually specify each test's ID. The tests are a list and each test takes this prefix then the test index+1 number for a test id

# Top level 'input' and 'expect' values are inherited by all spec tests. Test-level values always override file-level values. Maps are merged, overridden by test-specific 
input:
  env:
    JANIE_COLOR: true
    JANIE_NO_USER_CONFIG: true
  cmd: "janie" # each test runs the same binary with different args

specs: # list of specs to test
  # Each test has a 'name', 'input', and 'expect'. Name is required. The others may be omitted iff there is a top-level value that supplies everything needed.
  - name: No args prints usage
    # This first test has ID `JANIE-001`
    expect:
      stderr: |
        The janie-lang's swiss army knife

        Usage: janie [OPTIONS] [COMMAND]

        Options:
          -D, --dir        Act as if invoked in this directory
          -V, --version    Print version and exit
          -v, --verbose    Use verbose output. Repeat to increase verbosity
          -h, --help       Show the help message

        Commands:
          check, c    Check a project without building
          build, b    Build a project
          test, t     Run a project's tests
          run, r      Run a project's binary
          help, h     Show a command's help message

      exit: 0

  - name: Lex simple-bin
    # This first test has ID `JANIE-002`
    input:
      cwd: ./in/simple-bin
      args: ["check", "--emit-tokens"]
    expect:
      # Instead of an inline stdout, this tests specifies a file (relative to this spec file) that stdout should match
      # Stderr may be specified the same way
      stdout_file: ./out/simple-bin-tokens
      exit: 0

  - name: Parse simple-bin
    input:
      cwd: ./in/simple-bin
      args: ["check", "--emit-ast"]
    expect:
      stdout: "TODO"
      exit: 0

  - name: simple-bin IR
    input:
      cwd: ./spec-tests/simple-bin
      args: ["check", "--emit-hir"]
    expect:
      stdout: "TODO"
      exit: 0

  - test: simple-bin HIR
    input:
      cwd: ./spec-tests/simple-bin
      args: ["check", "--emit-hir"]
    expect:
      stdout: "TODO"
      exit: 0

```
