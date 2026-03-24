use anyhow::{Result, anyhow, bail};
use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};

pub mod inputs;
pub mod outputs;
pub mod pattern;

mod yaml_types;

mod files;
pub use file_tree::FileTree;
pub use files::Files;

mod description;
pub use description::Description;

mod command;
pub use command::Command;

mod id;
pub use id::ID;

mod stream;
pub use stream::Stream;

use crate::spec::{
    inputs::{EnvVars, Inputs},
    outputs::{ExitCode, ExpectedOutputs},
};

#[derive(Debug, Eq, PartialEq)]
pub struct Spec {
    pub id: ID,
    pub description: Option<Description>,
    pub inputs: Inputs,
    pub outputs: ExpectedOutputs,
}

#[derive(Debug, Eq, PartialEq)]
pub struct FileHeader {
    title: String,
    description: Option<String>,
}

impl FileHeader {
    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn description(&self) -> Option<&String> {
        self.description.as_ref()
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct SpecsFile {
    header: FileHeader,
    specs: Vec<Spec>,
}

fn load_stream_file(base: &Path, rel: &Path) -> Result<Stream> {
    let abs = base.join(rel);
    let s =
        fs::read_to_string(&abs).map_err(|e| anyhow!("loading stdout_file {:?}: {}", abs, e))?;
    Ok(Stream::from(s))
}

fn build_specs_file(raw: yaml_types::RawSpecFile, spec_file_path: &Path) -> Result<SpecsFile> {
    let spec_file_dir = spec_file_path.parent().unwrap_or(Path::new("."));

    // `paths_relative_to` itself is always resolved relative to the spec file.
    // All other relative paths (cwd, stdout_file, stderr_file) are resolved relative to base_dir.
    let base_dir = match raw.paths_relative_to {
        Some(ref ptr) if ptr.is_absolute() => ptr.clone(),
        Some(ref ptr) => spec_file_dir.join(ptr),
        None => spec_file_dir.to_path_buf(),
    };

    let prefix = raw.prefix.clone();

    let mut specs = Vec::new();

    for (index, raw_spec) in raw.specs.into_iter().enumerate() {
        let name = raw_spec
            .effective_name()
            .ok_or_else(|| anyhow!("spec at index {index} has no 'name' or 'test' field"))?
            .to_string();

        // Merge inputs: spec wins over file-level
        let merged_cmd = raw_spec.input.cmd.or(raw.input.cmd.clone());
        let merged_args = if !raw_spec.input.args.is_empty() {
            raw_spec.input.args
        } else {
            raw.input.args.clone()
        };
        let merged_env = {
            let mut env = raw.input.env.clone();
            env.extend(raw_spec.input.env);
            env
        };
        let merged_cwd = raw_spec.input.cwd.or(raw.input.cwd.clone());
        let merged_stdin = raw_spec.input.stdin.or(raw.input.stdin.clone());

        // Merge expects: spec wins over file-level
        let merged_stdout = raw_spec.expect.stdout.or(raw.expect.stdout.clone());
        let merged_stdout_file = raw_spec
            .expect
            .stdout_file
            .or(raw.expect.stdout_file.clone());
        let merged_stderr = raw_spec.expect.stderr.or(raw.expect.stderr.clone());
        let merged_stderr_file = raw_spec
            .expect
            .stderr_file
            .or(raw.expect.stderr_file.clone());
        let merged_exit = raw_spec.expect.exit.or(raw.expect.exit).unwrap_or(0);

        let cmd_str = merged_cmd.ok_or_else(|| {
            anyhow!("spec '{name}' has no cmd (not provided at file or spec level)")
        })?;

        // Validate mutual exclusivity
        if merged_stdout.is_some() && merged_stdout_file.is_some() {
            bail!("spec '{name}': cannot specify both stdout and stdout_file");
        }
        if merged_stderr.is_some() && merged_stderr_file.is_some() {
            bail!("spec '{name}': cannot specify both stderr and stderr_file");
        }

        // Load stream content
        let stdout = match (merged_stdout, merged_stdout_file) {
            (Some(s), _) => Some(Stream::from(s)),
            (None, Some(path)) => Some(load_stream_file(&base_dir, &path)?),
            (None, None) => None,
        };
        let stderr = match (merged_stderr, merged_stderr_file) {
            (Some(s), _) => Some(Stream::from(s)),
            (None, Some(path)) => Some(load_stream_file(&base_dir, &path)?),
            (None, None) => None,
        };

        // Resolve cwd relative to base_dir
        let cwd = merged_cwd.map(|p| base_dir.join(p));

        let id = ID::new(
            prefix.clone(),
            id::NonZeroUsize::try_from(index + 1).unwrap(),
        );

        let command = Command {
            exec: cmd_str,
            args: merged_args,
        };

        specs.push(Spec {
            id,
            description: Some(Description::from_str(&name).unwrap()),
            inputs: Inputs {
                command,
                stdin: merged_stdin.map(Stream::from),
                env: if merged_env.is_empty() {
                    None
                } else {
                    Some(EnvVars::from_map(merged_env))
                },
                cwd,
                extra_files: None,
            },
            outputs: ExpectedOutputs {
                stdout,
                stderr,
                code: ExitCode::from(merged_exit),
                cwd: None,
                extra_files: None,
            },
        });
    }

    Ok(SpecsFile {
        header: FileHeader {
            title: prefix,
            description: None,
        },
        specs,
    })
}

impl SpecsFile {
    pub fn read(path: &Path) -> Result<Self> {
        let contents = fs::read_to_string(path)?;
        let raw: yaml_types::RawSpecFile = serde_yaml_ng::from_str(&contents)
            .map_err(|e| anyhow!("YAML parse error in {}: {}", path.display(), e))?;
        build_specs_file(raw, path)
    }

    pub fn specs(self) -> impl Iterator<Item = Spec> {
        self.specs.into_iter()
    }

    pub fn header(&self) -> &FileHeader {
        &self.header
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    // ── BUILD LAYER TESTS ────────────────────────────────────────────────────

    fn make_raw_spec_file(yaml: &str) -> yaml_types::RawSpecFile {
        serde_yaml_ng::from_str(yaml).unwrap()
    }

    #[test]
    fn test_build_id_first() {
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
specs:
  - name: First
    input:
      cmd: "echo"
"#,
        );
        let sf = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap();
        assert_eq!(sf.specs[0].id.to_string(), "SPEC-001");
    }

    #[test]
    fn test_build_id_tenth() {
        let specs_yaml = (1..=10)
            .map(|i| format!("  - name: Spec {i}\n    input:\n      cmd: \"echo\"\n"))
            .collect::<String>();
        let yaml = format!("prefix: \"SPEC\"\nspecs:\n{specs_yaml}");
        let raw = make_raw_spec_file(&yaml);
        let sf = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap();
        assert_eq!(sf.specs[9].id.to_string(), "SPEC-010");
    }

    #[test]
    fn test_build_env_merge_spec_wins() {
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
input:
  cmd: "echo"
  env:
    FOO: "file"
    BAR: "file"
specs:
  - name: Test
    input:
      env:
        FOO: "spec"
"#,
        );
        let sf = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap();
        let env = sf.specs[0].inputs.env.as_ref().unwrap();
        let map: HashMap<_, _> = env.inner_iter().collect();
        assert_eq!(
            map.get(&"FOO".to_string()).map(|s| s.as_str()),
            Some("spec")
        );
        assert_eq!(
            map.get(&"BAR".to_string()).map(|s| s.as_str()),
            Some("file")
        );
    }

    #[test]
    fn test_build_cmd_spec_overrides() {
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
input:
  cmd: "file-cmd"
specs:
  - name: Test
    input:
      cmd: "spec-cmd"
"#,
        );
        let sf = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap();
        assert_eq!(sf.specs[0].inputs.command.exec(), "spec-cmd");
    }

    #[test]
    fn test_build_cmd_fallback_to_file() {
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
input:
  cmd: "file-cmd"
specs:
  - name: Test
"#,
        );
        let sf = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap();
        assert_eq!(sf.specs[0].inputs.command.exec(), "file-cmd");
    }

    #[test]
    fn test_build_exit_defaults_zero() {
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
specs:
  - name: Test
    input:
      cmd: "echo"
"#,
        );
        let sf = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap();
        assert_eq!(sf.specs[0].outputs.code, ExitCode::from(0));
    }

    #[test]
    fn test_build_exit_spec_wins() {
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
expect:
  exit: 0
specs:
  - name: Test
    input:
      cmd: "echo"
    expect:
      exit: 1
"#,
        );
        let sf = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap();
        assert_eq!(sf.specs[0].outputs.code, ExitCode::from(1));
    }

    #[test]
    fn test_build_name_required_error() {
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
specs:
  - input:
      cmd: "echo"
"#,
        );
        let err = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap_err();
        assert!(
            err.to_string().contains("no 'name' or 'test'"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn test_build_cmd_required_error() {
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
specs:
  - name: Missing cmd
"#,
        );
        let err = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap_err();
        assert!(
            err.to_string().contains("no cmd"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn test_build_stdout_and_file_mutually_exclusive() {
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
specs:
  - name: Test
    input:
      cmd: "echo"
    expect:
      stdout: "hello"
      stdout_file: "./out.txt"
"#,
        );
        let err = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap_err();
        assert!(
            err.to_string().contains("stdout") && err.to_string().contains("stdout_file"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn test_build_stdout_file_loaded() {
        use std::io::Write;
        use tempfile::NamedTempFile;

        let mut tmp = NamedTempFile::new().unwrap();
        writeln!(tmp, "expected content").unwrap();
        let tmp_path = tmp.path().to_path_buf();
        let dir = tmp_path.parent().unwrap();
        let filename = tmp_path.file_name().unwrap();

        let yaml = format!(
            r#"
prefix: "SPEC"
specs:
  - name: Test
    input:
      cmd: "echo"
    expect:
      stdout_file: "{}"
"#,
            filename.to_string_lossy()
        );
        let raw: yaml_types::RawSpecFile = serde_yaml_ng::from_str(&yaml).unwrap();
        let fake_spec_path = dir.join("spec.yaml");
        let sf = build_specs_file(raw, &fake_spec_path).unwrap();
        let stdout = sf.specs[0].outputs.stdout.as_ref().unwrap();
        assert_eq!(stdout.to_string(), "expected content\n");
    }

    #[test]
    fn test_build_round_trip() {
        let raw = make_raw_spec_file(
            r#"
prefix: "HELLO"
specs:
  - name: Basic test
    input:
      cmd: "echo"
      args: ["hello", "world"]
    expect:
      exit: 0
"#,
        );
        let sf = build_specs_file(raw, Path::new("/tmp/test.yaml")).unwrap();
        assert_eq!(sf.specs.len(), 1);
        assert_eq!(sf.specs[0].id.to_string(), "HELLO-001");
        assert_eq!(
            sf.specs[0].description.as_ref().unwrap().to_string(),
            "Basic test"
        );
        assert_eq!(sf.specs[0].inputs.command.exec(), "echo");
        assert_eq!(sf.specs[0].inputs.command.args(), &["hello", "world"]);
    }

    #[test]
    fn test_build_cwd_resolved_relative() {
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
specs:
  - name: Test
    input:
      cmd: "pwd"
      cwd: "foo"
"#,
        );
        let sf = build_specs_file(raw, Path::new("/tmp/s.yaml")).unwrap();
        assert_eq!(sf.specs[0].inputs.cwd, Some(PathBuf::from("/tmp/foo")));
    }

    // ── paths_relative_to ────────────────────────────────────────────────────

    #[test]
    fn test_paths_relative_to_changes_cwd_base() {
        // With paths_relative_to: "data", cwd: "files" resolves to /tmp/data/files,
        // not /tmp/files.
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
paths_relative_to: "data"
specs:
  - name: Test
    input:
      cmd: "pwd"
      cwd: "files"
"#,
        );
        let sf = build_specs_file(raw, Path::new("/tmp/s.yaml")).unwrap();
        assert_eq!(
            sf.specs[0].inputs.cwd,
            Some(PathBuf::from("/tmp/data/files"))
        );
    }

    #[test]
    fn test_paths_relative_to_absolute_path() {
        // An absolute paths_relative_to is used as-is (not joined to spec_file_dir).
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
paths_relative_to: "/absolute/base"
specs:
  - name: Test
    input:
      cmd: "pwd"
      cwd: "files"
"#,
        );
        let sf = build_specs_file(raw, Path::new("/tmp/s.yaml")).unwrap();
        assert_eq!(
            sf.specs[0].inputs.cwd,
            Some(PathBuf::from("/absolute/base/files"))
        );
    }

    #[test]
    fn test_paths_relative_to_does_not_affect_paths_relative_to_itself() {
        // paths_relative_to is always resolved relative to the spec file, not itself.
        // Two consecutive specs: make sure base_dir is stable across specs.
        let raw = make_raw_spec_file(
            r#"
prefix: "SPEC"
paths_relative_to: "base"
specs:
  - name: First
    input:
      cmd: "pwd"
      cwd: "a"
  - name: Second
    input:
      cmd: "pwd"
      cwd: "b"
"#,
        );
        let sf = build_specs_file(raw, Path::new("/proj/s.yaml")).unwrap();
        assert_eq!(sf.specs[0].inputs.cwd, Some(PathBuf::from("/proj/base/a")));
        assert_eq!(sf.specs[1].inputs.cwd, Some(PathBuf::from("/proj/base/b")));
    }

    #[test]
    fn test_paths_relative_to_stdout_file() {
        use std::io::Write;
        use tempfile::TempDir;

        // Layout:
        //   tmp/
        //     base/
        //       expected.txt   <- stdout_file lives here
        //     spec.yaml        <- spec file (paths_relative_to: "base")
        let tmp = TempDir::new().unwrap();
        let base = tmp.path().join("base");
        std::fs::create_dir(&base).unwrap();
        let mut f = std::fs::File::create(base.join("expected.txt")).unwrap();
        writeln!(f, "hello from base").unwrap();

        let yaml = r#"
prefix: "SPEC"
paths_relative_to: "base"
specs:
  - name: Test
    input:
      cmd: "echo"
    expect:
      stdout_file: "expected.txt"
"#;
        let raw: yaml_types::RawSpecFile = serde_yaml_ng::from_str(yaml).unwrap();
        let spec_path = tmp.path().join("spec.yaml");
        let sf = build_specs_file(raw, &spec_path).unwrap();
        assert_eq!(
            sf.specs[0].outputs.stdout.as_ref().unwrap().to_string(),
            "hello from base\n"
        );
    }

    #[test]
    fn test_paths_relative_to_misuse_stdout_file_not_found() {
        use tempfile::TempDir;

        // Misuse: paths_relative_to points to "base", but stdout_file "expected.txt"
        // exists next to the spec file, NOT inside "base/". This is the common mistake:
        // the user forgets that all paths are now relative to base_dir, not the spec file.
        //
        // Layout:
        //   tmp/
        //     expected.txt     <- exists here (wrong place)
        //     spec.yaml        <- spec file (paths_relative_to: "base")
        //   (no tmp/base/ at all)
        let tmp = TempDir::new().unwrap();
        let mut f = std::fs::File::create(tmp.path().join("expected.txt")).unwrap();
        std::io::Write::write_all(&mut f, b"content").unwrap();

        let yaml = r#"
prefix: "SPEC"
paths_relative_to: "base"
specs:
  - name: Misuse
    input:
      cmd: "echo"
    expect:
      stdout_file: "expected.txt"
"#;
        let raw: yaml_types::RawSpecFile = serde_yaml_ng::from_str(yaml).unwrap();
        let spec_path = tmp.path().join("spec.yaml");
        // Should fail: looks for tmp/base/expected.txt, which does not exist.
        let err = build_specs_file(raw, &spec_path).unwrap_err();
        assert!(
            err.to_string().contains("stdout_file"),
            "expected error mentioning stdout_file, got: {err}"
        );
    }
}
