use std::fmt::Display;

#[derive(Debug, Eq, PartialEq)]
pub struct ExitCode(i32);

impl Display for ExitCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl ExitCode {
    pub const SUCCESS: Self = ExitCode(0);
    pub const FAILURE: Self = ExitCode(1);
}

impl From<i32> for ExitCode {
    fn from(value: i32) -> Self {
        Self(value)
    }
}

impl Default for ExitCode {
    fn default() -> Self {
        Self(0)
    }
}
