use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use different::ColorMode as DiffColorMode;
use different::{Diff, DiffSettings, Diffable};
use fs_err as fs;
use log::debug;
use report::{
    ColorMode as ReportColorMode, Report, ReportHeader, ReportItem, ReportSection, Status,
};
use spectacular::spec::outputs::{CompOutputs, Output, ProcessDiffs};
use spectacular::spec::{FileTree, Stream};
use spectacular::spec::{
    Spec, SpecsFile, inputs::Inputs, outputs::ExitCode, outputs::ExpectedOutputs,
};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;
use tempfile::TempDir;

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

impl TryFrom<CommandOutputs> for CompOutputs {
    type Error = anyhow::Error;
    fn try_from(value: CommandOutputs) -> Result<Self, Self::Error> {
        let stdout = Diffable::new(Output::Exists(Stream::from(value.stdout)));
        let stderr = Diffable::new(Output::Exists(Stream::from(value.stderr)));
        let code = Diffable::new(value.code);
        let working_dir = Output::Exists(FileTree::from_dir(value.working_dir)?);
        let extra_files = Output::Missing; // TODO: need to make sure to compare this
        Ok(CompOutputs {
            stdout,
            stderr,
            code,
            working_dir,
            extra_files,
        })
    }
}

fn exec_command(inputs: Inputs, input_dir: PathBuf) -> Result<CommandOutputs> {
    let cmd = inputs.command;
    let cmd_name = cmd.exec();
    let Ok(exec) = which::which(cmd_name) else {
        bail!("Command '{cmd_name}' not found");
    };

    let mut command = Command::new(exec);
    command.args(cmd.args());
    if inputs.cwd.is_some() {
        command.current_dir(&input_dir);
    }
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    if inputs.stdin.is_some() {
        command.stdin(Stdio::piped());
    }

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

fn run_test(spec: Spec, settings: &DiffSettings) -> Result<ReportItem> {
    let tmpdir = setup_test_dir(&spec.inputs)?;
    let input_dir = tmpdir.path().to_path_buf();

    let start = Instant::now();
    let actual_outputs = exec_command(spec.inputs, input_dir.clone())?;
    let duration = start.elapsed();

    debug!("Actual:\n{actual_outputs:#?}");
    debug!("Expected:\n{:#?}", spec.outputs);

    let actual = CompOutputs::try_from(actual_outputs)?;
    let expected = CompOutputs::try_from(spec.outputs)?;
    let diff = actual.compare(&expected, settings, &input_dir)?;
    let status = if diff.is_clean() {
        Status::Pass
    } else {
        let reason = format!("{diff}");
        Status::Fail {
            reason: reason.into(),
        }
    };

    let name = spec.id.to_string();
    let mut item = ReportItem::builder()
        .name(name)
        .status(status)
        .duration(duration);

    if let Some(description) = spec.description {
        item = item.description(description.to_string());
    }

    let item = item.build()?;
    Ok(item)
}

fn build_section(file: SpecsFile, settings: &DiffSettings) -> Result<ReportSection> {
    let header = file.header();
    let title = header.title();
    let mut section = ReportSection::builder().name(title.to_string());

    if let Some(description) = header.description() {
        section = section.description(description.to_string())?;
    };

    for spec in file.specs() {
        debug!("{spec:?}");

        let res = run_test(spec, settings)?;
        section = section.register(res);
    }

    let section = section.build()?;
    Ok(section)
}

fn build_report(files: Vec<SpecsFile>, settings: &DiffSettings) -> Result<Report> {
    let header = ReportHeader::builder()
        .name("TODO: report name".to_string())
        .build()?;

    let report_color_mode = match settings.color_mode() {
        DiffColorMode::Always => ReportColorMode::Always,
        DiffColorMode::Never => ReportColorMode::Never,
        DiffColorMode::Auto => ReportColorMode::Auto,
    };

    let mut report = Report::builder()
        .header(header)
        .color_mode(report_color_mode);

    for file in files {
        let section = build_section(file, settings)?;
        report = report.section(section);
    }

    let report = report.build()?;
    Ok(report)
}

fn load_files(paths: &[PathBuf]) -> Vec<(PathBuf, Result<SpecsFile>)> {
    paths
        .iter()
        .map(|p| (p.clone(), SpecsFile::read(p)))
        .collect()
}

fn print_lint_errors(errors: &[(PathBuf, String)]) {
    for (path, err) in errors {
        eprintln!("Lint error in {}:", path.display());
        eprintln!("{err}");
    }
}

fn cmd_lint(paths: Vec<PathBuf>) -> Result<()> {
    let n = paths.len();
    let loaded = load_files(&paths);

    let errors: Vec<(PathBuf, String)> = loaded
        .into_iter()
        .filter_map(|(p, r)| r.err().map(|e| (p, e.to_string())))
        .collect();

    if errors.is_empty() {
        println!("Linted {n} file(s): OK");
    } else {
        print_lint_errors(&errors);
        std::process::exit(1);
    }
    Ok(())
}

fn cmd_verify(paths: Vec<PathBuf>) -> Result<()> {
    let loaded = load_files(&paths);

    let errors: Vec<(PathBuf, String)> = loaded
        .iter()
        .filter_map(|(p, r)| r.as_ref().err().map(|e| (p.clone(), e.to_string())))
        .collect();

    if !errors.is_empty() {
        print_lint_errors(&errors);
        std::process::exit(1);
    }

    let files: Vec<SpecsFile> = loaded
        .into_iter()
        .map(|(_, r)| r.expect("lint passed"))
        .collect();

    let left_name = String::from("actual");
    let right_name = String::from("expected");
    let diff_settings = DiffSettings::default().names(left_name, right_name);
    debug!("{diff_settings:?}");

    let report = build_report(files, &diff_settings)?;
    println!("{report}");
    Ok(())
}

fn main() -> Result<()> {
    env_logger::init();
    let args = Cli::parse();

    match args.command {
        Commands::Lint { files } => cmd_lint(files),
        Commands::Verify { files } => cmd_verify(files),
    }
}
