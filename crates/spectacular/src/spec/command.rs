use anyhow::anyhow;
use std::str::FromStr;

#[derive(Debug, Eq, PartialEq)]
pub struct Command {
    pub(crate) exec: String,
    pub(crate) args: Vec<String>,
}

impl Command {
    pub fn exec(&self) -> &str {
        &self.exec
    }

    pub fn args(&self) -> &[String] {
        &self.args
    }
}

impl FromStr for Command {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let mut parts = s.split_whitespace();
        let exec = parts
            .next()
            .ok_or_else(|| anyhow!("empty command string"))?
            .to_string();
        let args = parts.map(|a| a.to_string()).collect();
        Ok(Command { exec, args })
    }
}
