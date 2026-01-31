use anyhow::{Result, bail};
use clap::Parser;
use fs_err as fs;
use log::debug;
use spectacular::report::{Report, TestResult, TestStatus};
use spectacular::spec::{Spec, SpecsFile, inputs::Inputs, outputs::ExitCode, outputs::Outputs};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use tempfile::TempDir;

#[derive(Debug, Parser)]
#[command(arg_required_else_help = true)]
struct Cli {
    file: PathBuf,
}

fn copy_dir_recursive(src: impl AsRef<Path>, dst: impl AsRef<Path>) -> Result<()> {
    let src = src.as_ref();
    let dst = dst.as_ref();

    fs::create_dir_all(dst)?;

    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if ty.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if ty.is_file() {
            fs::copy(&src_path, &dst_path)?;
        } else if ty.is_symlink() {
            let target = fs::read_link(&src_path)?;
            std::os::unix::fs::symlink(target, &dst_path)?;
        }
    }

    Ok(())
}

fn setup_test_dir(inputs: &Inputs) -> Result<TempDir> {
    let dir = tempfile::tempdir()?;
    let dest = dir.path();

    if let Some(src) = &inputs.cwd {
        copy_dir_recursive(src, dest)?;
    }

    Ok(dir)
}

#[derive(Debug, Eq, PartialEq)]
pub struct CommandOutputs {
    code: ExitCode,
    stdout: String,
    stderr: String,
    working_dir: PathBuf,
}

impl CommandOutputs {
    pub fn new(outputs: std::process::Output, working_dir: PathBuf) -> Self {
        let code = ExitCode::from(outputs.status.code().unwrap());
        let stdout = String::from_utf8_lossy(&outputs.stdout).to_string();
        let stderr = String::from_utf8_lossy(&outputs.stderr).to_string();
        Self {
            code,
            stdout,
            stderr,
            working_dir,
        }
    }
}

fn compare_results(actual: CommandOutputs, expected: Outputs) -> Result<TestStatus> {
    todo!();
}

fn exec_command(inputs: Inputs, input_dir: PathBuf) -> Result<CommandOutputs> {
    let cmd = inputs.command;
    let cmd_name = cmd.exec();
    let Ok(exec) = which::which(cmd_name) else {
        bail!("Command '{cmd_name}' not found");
    };

    let mut command = Command::new(exec);
    command.args(cmd.args());
    command.current_dir(&input_dir);
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());

    if let Some(vars) = inputs.env {
        command.envs(vars.inner_iter());
    }

    debug!("Running command {command:?}");

    let mut child = command.spawn()?;

    if let Some(input) = inputs.stdin {
        debug!("Sending stdin to child process");
        let stdin = child.stdin.as_mut().expect("Failed to open stdin");
        stdin.write_all(input.as_bytes())?;
    }

    let res = child.wait_with_output()?;
    let exit_code = res.status.code().unwrap();
    debug!("Child exit code: {exit_code}");

    let output = CommandOutputs::new(res, input_dir);
    Ok(output)
}

fn run_test(spec: Spec) -> Result<TestResult> {
    let tmpdir = setup_test_dir(&spec.inputs)?;
    let input_dir = tmpdir.path().to_path_buf();

    let actual = exec_command(spec.inputs, input_dir)?;

    let status = compare_results(actual, spec.outputs)?;
    Ok(TestResult::new(status))
}

fn main() -> Result<()> {
    env_logger::init();
    let args = Cli::parse();
    let specs = SpecsFile::read(&args.file)?;

    let mut report_builder = Report::builder();
    for spec in specs.specs() {
        debug!("{spec:?}");

        let res = run_test(spec)?;
        report_builder.register(res);
    }

    let report = report_builder.build();
    println!("{report}");

    todo!();
}
