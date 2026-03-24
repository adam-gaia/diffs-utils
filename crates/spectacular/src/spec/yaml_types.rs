use serde::Deserialize;
use std::{collections::HashMap, path::PathBuf};

// Private raw serde deserialization targets — converted to public types by build_specs_file.

#[derive(Debug, Deserialize)]
pub(super) struct RawSpecFile {
    pub prefix: String,
    /// Base directory for all relative paths in this file (cwd, stdout_file, stderr_file).
    /// This path itself is always resolved relative to the spec file's directory.
    pub paths_relative_to: Option<PathBuf>,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_minimal_file() {
        let yaml = r#"
prefix: "SPEC"
specs:
  - name: My test
    input:
      args: ["--foo"]
    expect:
      exit: 0
"#;
        let raw: RawSpecFile = serde_yaml_ng::from_str(yaml).unwrap();
        assert_eq!(raw.prefix, "SPEC");
        assert_eq!(raw.specs.len(), 1);
        assert_eq!(raw.specs[0].effective_name(), Some("My test"));
        assert_eq!(raw.specs[0].input.args, vec!["--foo"]);
        assert_eq!(raw.specs[0].expect.exit, Some(0));
    }

    #[test]
    fn test_parse_file_level_defaults() {
        let yaml = r#"
prefix: "SPEC"
input:
  cmd: "echo"
  env:
    FOO: "bar"
specs:
  - name: Spec without cmd
"#;
        let raw: RawSpecFile = serde_yaml_ng::from_str(yaml).unwrap();
        assert_eq!(raw.input.cmd.as_deref(), Some("echo"));
        assert_eq!(raw.input.env.get("FOO").map(|s| s.as_str()), Some("bar"));
        assert!(raw.specs[0].input.cmd.is_none());
    }

    #[test]
    fn test_parse_test_alias() {
        let yaml = r#"
prefix: "SPEC"
specs:
  - test: My test name
    input:
      cmd: "echo"
"#;
        let raw: RawSpecFile = serde_yaml_ng::from_str(yaml).unwrap();
        assert_eq!(raw.specs[0].effective_name(), Some("My test name"));
        assert!(raw.specs[0].name.is_none());
    }

    #[test]
    fn test_parse_stdout_file() {
        let yaml = r#"
prefix: "SPEC"
specs:
  - name: Test
    expect:
      stdout_file: "./expected_output.txt"
"#;
        let raw: RawSpecFile = serde_yaml_ng::from_str(yaml).unwrap();
        assert_eq!(
            raw.specs[0].expect.stdout_file,
            Some(PathBuf::from("./expected_output.txt"))
        );
    }

    #[test]
    fn test_env_absent_at_spec_level_is_empty() {
        let yaml = r#"
prefix: "SPEC"
specs:
  - name: Test
"#;
        let raw: RawSpecFile = serde_yaml_ng::from_str(yaml).unwrap();
        assert!(raw.specs[0].input.env.is_empty());
    }

    #[test]
    fn test_parse_multiple_specs() {
        let yaml = r#"
prefix: "SPEC"
specs:
  - name: First
  - name: Second
  - name: Third
"#;
        let raw: RawSpecFile = serde_yaml_ng::from_str(yaml).unwrap();
        assert_eq!(raw.specs.len(), 3);
    }

    #[test]
    fn test_parse_file_level_expect() {
        let yaml = r#"
prefix: "SPEC"
expect:
  exit: 1
specs:
  - name: Test
"#;
        let raw: RawSpecFile = serde_yaml_ng::from_str(yaml).unwrap();
        assert_eq!(raw.expect.exit, Some(1));
    }
}
