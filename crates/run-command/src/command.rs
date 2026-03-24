use anyhow::Result;
use anyhow::bail;
use std::process::Stdio;
use std::{collections::HashMap, path::PathBuf};
use tokio::io::AsyncWriteExt;
use tokio::process::Command as TokioCommand;

#[derive(Debug)]
pub struct Command {
    exec: PathBuf,
    args: Vec<String>,
    env: HashMap<String, String>,
}

impl Command {
    pub fn builder(exec_name: &str) -> Result<CommandBuilder> {
        CommandBuilder::new(exec_name)
    }

    pub async fn run(self, input: Option<String>) -> Result<CommandOutput> {
        let mut cmd = TokioCommand::new(self.exec);
        cmd.stdout(Stdio::inherit());
        cmd.stderr(Stdio::inherit());
        cmd.stdin(Stdio::piped());

        let mut child = cmd.spawn()?;

        if let Some(input) = input {
            let mut stdin = child.stdin.take().expect("failed to open stdin");
            stdin.write_all(input.as_bytes()).await?;
            stdin.shutdown().await?;
        }

        let output = child.wait_with_output().await?;
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let code = output.status.code().expect("No exit code");

        let output = CommandOutput {
            stdout,
            stderr,
            code,
        };
        Ok(output)
    }
}

#[derive(Debug)]
pub struct CommandBuilder {
    exec: PathBuf,
    args: Vec<String>,
}

impl CommandBuilder {
    pub fn new(exec_name: &str) -> Result<Self> {
        let Ok(exec) = which::which(exec_name) else {
            bail!("Command not found: {exec_name}");
        };
        Ok(Self {
            exec,
            args: Vec::new(),
        })
    }

    pub fn build(self) -> Command {
        todo!();
    }

    pub fn arg(mut self, arg: String) -> Self {
        self.args.push(arg);
        self
    }
}

#[derive(Debug)]
pub struct CommandOutput {
    stdout: String,
    stderr: String,
    code: i32,
}
