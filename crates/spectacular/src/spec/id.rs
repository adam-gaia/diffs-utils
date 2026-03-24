use anyhow::bail;
use std::fmt::Display;

#[derive(Debug, Eq, PartialEq)]
pub struct NonZeroUsize(usize);

impl Display for NonZeroUsize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl TryFrom<usize> for NonZeroUsize {
    type Error = anyhow::Error;
    fn try_from(value: usize) -> std::result::Result<Self, Self::Error> {
        if value == 0 {
            bail!("Must be > 0");
        }
        Ok(Self(value))
    }
}

impl NonZeroUsize {
    pub fn get(&self) -> usize {
        self.0
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ID {
    prefix: String,
    number: NonZeroUsize,
}

impl ID {
    pub fn new(prefix: String, number: NonZeroUsize) -> Self {
        Self { prefix, number }
    }
}

impl Display for ID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{:03}", self.prefix, self.number.get())
    }
}
