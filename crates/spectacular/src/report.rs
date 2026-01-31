use std::fmt::Display;

#[derive(Debug, Eq, PartialEq)]
pub enum TestStatus {
    Success,
    Failed(String),
    Skipped(String),
}

#[derive(Debug, Eq, PartialEq)]
pub struct TestResult {
    status: TestStatus,
}

impl TestResult {
    pub fn new(status: TestStatus) -> Self {
        Self { status }
    }
}

#[derive(Debug)]
pub struct Report {}

impl Report {
    pub fn builder() -> ReportBuilder {
        ReportBuilder {}
    }
}

impl Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!();
    }
}

#[derive(Debug)]
pub struct ReportBuilder {}

impl ReportBuilder {
    pub fn new() -> Self {
        Self {}
    }

    pub fn register(&mut self, res: TestResult) {
        todo!();
    }

    pub fn build(self) -> Report {
        Report {}
    }
}
