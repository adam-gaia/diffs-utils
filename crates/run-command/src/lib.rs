use anyhow::Result;
use anyhow::bail;
use futures::future::try_join_all;

use crate::command::Command;
use crate::command::CommandOutput;

pub mod command;

pub async fn run(cmd: Command, input: Option<String>) -> Result<CommandOutput> {
    cmd.run(input).await
}

pub async fn run_many(jobs: Vec<(Command, Option<String>)>) -> Result<Vec<CommandOutput>> {
    try_join_all(jobs.into_iter().map(|(cmd, input)| run(cmd, input))).await
}
