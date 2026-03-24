use anyhow::{Result, anyhow, bail};
use colored::{Color, Colorize};
use std::{fmt::Display, str::FromStr, time::Duration};
use winnow::Parser;
use winnow::token::take_while;

pub use colored::Color as ReportColor;

/// Whether to emit ANSI color codes in report output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    /// Always emit ANSI color codes.
    Always,
    /// Never emit ANSI color codes.
    Never,
    /// Let `colored`'s TTY detection decide (default).
    Auto,
}

/// Colors used for the `[PASS]`, `[FAIL]`, and `[SKIP]` status badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportColorSettings {
    pub mode: ColorMode,
    pub pass_color: Color,
    pub fail_color: Color,
    pub skip_color: Color,
}

impl Default for ReportColorSettings {
    fn default() -> Self {
        Self {
            mode: ColorMode::Auto,
            pass_color: Color::Green,
            fail_color: Color::Red,
            skip_color: Color::Yellow,
        }
    }
}

fn apply_badge_color(s: String, color: Color, mode: ColorMode) -> impl Display {
    match mode {
        ColorMode::Never => s.normal(),
        ColorMode::Always | ColorMode::Auto => s.color(color),
    }
}

const DEFAULT_INDENT: &Indent = &Indent::Space(2);
const DEFAULT_MAX_WIDTH: usize = 120;

fn make_indented<T>(indent: &Indent, input: &T) -> String
where
    T: Display,
{
    let input = input.to_string();
    let indent = indent.to_string();

    input
        .lines()
        .map(|line| {
            let mut s = String::new();
            s.push_str(&indent);
            s.push_str(line);
            s
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Wrap `text` so each output line (including its `indent` prefix) fits within
/// `max_width` columns. Words are split on ASCII whitespace; a word that alone
/// exceeds `max_width` is placed on its own line without breaking.
/// Returns a single String with embedded `\n` between lines (no trailing `\n`).
fn word_wrap(text: &str, indent: &Indent, max_width: usize) -> String {
    let indent_str = indent.to_string();
    let indent_len = indent_str.len();
    let usable = if max_width > indent_len {
        max_width - indent_len
    } else {
        1
    };

    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.len() + 1 + word.len() <= usable {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(format!("{indent_str}{current}"));
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(format!("{indent_str}{current}"));
    }

    lines.join("\n")
}

#[derive(Debug, Eq, PartialEq)]
pub struct Reason(String);

impl Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<String> for Reason {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl Reason {
    pub fn new(reason: String) -> Self {
        Self(reason)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum Status {
    Pass,
    Skip { reason: Reason },
    Fail { reason: Reason },
}

#[derive(Debug, Eq, PartialEq)]
pub struct ReportItemFormatSettings {
    marker: String,
    indent: Indent,
    max_width: usize,
    pub color: ReportColorSettings,
}

impl ReportItemFormatSettings {}

impl Default for ReportItemFormatSettings {
    fn default() -> Self {
        Self {
            marker: "- ".to_string(),
            indent: *DEFAULT_INDENT,
            max_width: DEFAULT_MAX_WIDTH,
            color: ReportColorSettings::default(),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ItemPath {
    section: Option<String>,
    name: String,
}

impl Display for ItemPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(section) = &self.section {
            write!(f, "{section}::")?;
        }
        write!(f, "{}", self.name)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ReportItem {
    name: String,
    description: Option<String>,
    status: Status,
    duration: Option<Duration>,
}

impl ReportItem {
    pub fn new(
        name: String,
        description: Option<String>,
        status: Status,
        duration: Option<Duration>,
    ) -> Self {
        Self {
            name: name.into(),
            description,
            status,
            duration,
        }
    }

    pub fn builder() -> ReportItemBuilder {
        ReportItemBuilder::new()
    }

    fn _fmt(
        &self,
        f: &mut std::fmt::Formatter<'_>,
        settings: &ReportItemFormatSettings,
    ) -> std::fmt::Result {
        let (status, reason) = match &self.status {
            Status::Pass => ("PASS", None),
            Status::Skip { reason } => ("SKIP", Some(reason)),
            Status::Fail { reason } => ("FAIL", Some(reason)),
        };

        // Header line: "- [STATUS] name"
        let badge_color = match &self.status {
            Status::Pass => settings.color.pass_color,
            Status::Skip { .. } => settings.color.skip_color,
            Status::Fail { .. } => settings.color.fail_color,
        };
        let badge = apply_badge_color(format!("[{status}]"), badge_color, settings.color.mode);
        writeln!(f, "{}{badge} {}", settings.marker, self.name)?;

        // Description on its own indented, word-wrapped line(s)
        if let Some(desc) = &self.description {
            let wrapped = word_wrap(desc, &settings.indent, settings.max_width);
            writeln!(f, "{wrapped}")?;
        }

        // Reason (skip/fail) indented line-by-line; newlines are structural (diff output)
        if let Some(reason) = reason {
            let indented = make_indented(&settings.indent, reason);
            writeln!(f, "{indented}")?;
        }

        Ok(())
    }
}

#[derive(Debug)]
pub struct ReportItemBuilder {
    name: Option<String>,
    description: Option<String>,
    status: Option<Status>,
    duration: Option<Duration>,
}

impl ReportItemBuilder {
    pub fn new() -> Self {
        Self {
            name: None,
            description: None,
            status: None,
            duration: None,
        }
    }

    pub fn name(mut self, name: String) -> Self {
        self.name = Some(name);
        self
    }

    pub fn description(mut self, description: String) -> Self {
        self.description = Some(description);
        self
    }

    pub fn status(mut self, status: Status) -> Self {
        self.status = Some(status);
        self
    }

    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = Some(duration);
        self
    }

    pub fn build(self) -> Result<ReportItem> {
        let Some(name) = self.name else {
            bail!("Report item name not set");
        };

        let description = self.description;

        let Some(status) = self.status else {
            bail!("Report item status not set");
        };

        let duration = self.duration;

        Ok(ReportItem {
            name,
            description,
            status,
            duration,
        })
    }
}

#[derive(Debug, Eq, PartialEq, Copy, Clone)]
pub enum Indent {
    None,
    Tab(usize),
    Space(usize),
}

impl Default for Indent {
    fn default() -> Self {
        *DEFAULT_INDENT
    }
}

impl Display for Indent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Indent::None => String::new(),
            Indent::Tab(n) => "\t".repeat(*n),
            Indent::Space(n) => " ".repeat(*n),
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct BodyFormatSettings {
    marker: String,
    item_settings: ReportItemFormatSettings,
}

impl Default for BodyFormatSettings {
    fn default() -> Self {
        Self {
            marker: String::from("## "),
            item_settings: ReportItemFormatSettings::default(),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct HeaderFormatSettings {
    marker: String,
    display_description: bool,
}

impl Default for HeaderFormatSettings {
    fn default() -> Self {
        Self {
            marker: String::from("# "),
            display_description: true,
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct FooterFormatSettings {
    marker: String,
    item_indent: Indent,
    item_marker: String,
}

impl Default for FooterFormatSettings {
    fn default() -> Self {
        Self {
            marker: String::from("## "),
            item_indent: *DEFAULT_INDENT,
            item_marker: String::from("- "),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ReportFormatSettings {
    header: HeaderFormatSettings,
    body: BodyFormatSettings,
    footer: FooterFormatSettings,
}

impl Default for ReportFormatSettings {
    fn default() -> Self {
        Self {
            header: HeaderFormatSettings::default(),
            body: BodyFormatSettings::default(),
            footer: FooterFormatSettings::default(),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ReportSection {
    name: String,
    description: Option<String>,
    items: Items,
}

impl ReportSection {
    pub fn builder() -> SectionBuilder {
        SectionBuilder::new()
    }

    pub fn failures(&self) -> Vec<Failure> {
        self.items.failures(Some(self.name.clone()))
    }

    fn num_passed(&self) -> usize {
        self.items.num_passed()
    }

    fn num_skipped(&self) -> usize {
        self.items.num_skipped()
    }

    fn num_failed(&self) -> usize {
        self.items.num_failed()
    }

    fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn _fmt(
        &self,
        f: &mut std::fmt::Formatter<'_>,
        settings: &BodyFormatSettings,
    ) -> std::fmt::Result {
        writeln!(f, "{}{}", settings.marker, self.name)?;
        self.items._fmt(f, settings)?;

        writeln!(
            f,
            "Section summary: passed: {}, skipped: {}, failed: {} ({} total)",
            self.num_passed(),
            self.num_skipped(),
            self.num_failed(),
            self.items.len()
        )?;

        Ok(())
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Items {
    passes: Vec<ReportItem>,
    skips: Vec<ReportItem>,
    fails: Vec<ReportItem>,
}

impl Items {
    fn new() -> Self {
        Self {
            passes: Vec::new(),
            skips: Vec::new(),
            fails: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.passes.len() + self.skips.len() + self.fails.len()
    }

    pub fn failures(&self, section: Option<String>) -> Vec<Failure> {
        let mut failures = Vec::with_capacity(self.num_failed());
        for fail in &self.fails {
            failures.push(Failure {
                item_path: ItemPath {
                    section: section.clone(),
                    name: fail.name.clone(),
                },
                description: fail.description.clone(),
            });
        }
        failures
    }

    fn num_passed(&self) -> usize {
        self.passes.len()
    }

    fn num_skipped(&self) -> usize {
        self.skips.len()
    }

    fn num_failed(&self) -> usize {
        self.fails.len()
    }

    fn is_empty(&self) -> bool {
        self.passes.is_empty() && self.skips.is_empty() && self.fails.is_empty()
    }

    pub fn register(mut self, item: ReportItem) -> Self {
        match &item.status {
            Status::Pass => self.passes.push(item),
            Status::Skip { .. } => self.skips.push(item),
            Status::Fail { .. } => self.fails.push(item),
        }
        self
    }

    fn _fmt(
        &self,
        f: &mut std::fmt::Formatter<'_>,
        settings: &BodyFormatSettings,
    ) -> std::fmt::Result {
        for item in &self.passes {
            item._fmt(f, &settings.item_settings)?;
        }

        for item in &self.skips {
            item._fmt(f, &settings.item_settings)?;
        }

        for item in &self.fails {
            item._fmt(f, &settings.item_settings)?;
        }

        Ok(())
    }
}

#[derive(Debug)]
pub struct SectionBuilder {
    name: Option<String>,
    description: Option<String>,
    items: Items,
}

impl SectionBuilder {
    fn new() -> Self {
        Self {
            name: None,
            description: None,
            items: Items::new(),
        }
    }

    pub fn name(mut self, name: String) -> Self {
        self.name = Some(name);
        self
    }

    pub fn description(mut self, description: String) -> Result<Self> {
        self.description = Some(description);
        Ok(self)
    }

    pub fn build(self) -> Result<ReportSection> {
        let Some(name) = self.name else {
            bail!("Section name not set");
        };

        let description = self.description;
        let items = self.items;

        if items.is_empty() {
            bail!("Report section has no items registered");
        }

        Ok(ReportSection {
            name,
            description,
            items,
        })
    }

    pub fn register(mut self, item: ReportItem) -> Self {
        let items = self.items.register(item);
        self.items = items;
        self
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Failure {
    item_path: ItemPath,
    description: Option<String>,
}

impl Failure {
    fn _fmt(
        &self,
        f: &mut std::fmt::Formatter<'_>,
        settings: &ReportFormatSettings,
    ) -> std::fmt::Result {
        write!(
            f,
            "{}{}",
            settings.body.item_settings.marker, self.item_path
        )?;
        if let Some(desc) = &self.description {
            write!(f, ": {desc}")?;
        }
        writeln!(f, "")?;
        Ok(())
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ReportBody {
    items: Items,
    sections: Vec<ReportSection>,
}

impl ReportBody {
    fn new() -> Self {
        Self {
            items: Items::new(),
            sections: Vec::new(),
        }
    }

    pub fn failures(&self) -> Vec<Failure> {
        let mut failures = self.items.failures(None);

        for section in &self.sections {
            failures.append(&mut section.failures());
        }

        failures
    }

    pub fn num_passed(&self) -> usize {
        let mut n = self.items.num_passed();
        for section in &self.sections {
            n += section.num_passed()
        }
        n
    }

    pub fn num_skipped(&self) -> usize {
        let mut n = self.items.num_skipped();
        for section in &self.sections {
            n += section.num_skipped()
        }
        n
    }

    pub fn num_failed(&self) -> usize {
        let mut n = self.items.num_failed();
        for section in &self.sections {
            n += section.num_failed()
        }
        n
    }

    pub fn insert(&mut self, section: ReportSection) {
        self.sections.push(section);
    }

    fn is_empty(&self) -> bool {
        if self.items.is_empty() && self.sections.is_empty() {
            return true;
        }

        for section in &self.sections {
            if !section.is_empty() {
                return false;
            }
        }

        true
    }

    fn _fmt(
        &self,
        f: &mut std::fmt::Formatter<'_>,
        settings: &BodyFormatSettings,
    ) -> std::fmt::Result {
        self.items._fmt(f, settings)?;

        for section in &self.sections {
            section._fmt(f, &settings)?;
            writeln!(f, "")?;
        }

        Ok(())
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Report {
    header: ReportHeader,
    body: ReportBody,
    settings: ReportFormatSettings,
}

impl Report {
    pub fn builder() -> ReportBuilder {
        ReportBuilder::new()
    }
}

impl Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.header._fmt(f, &self.settings.header)?;

        self.body._fmt(f, &self.settings.body)?;

        let footer = ReportFooter::from_body(&self.body);
        footer._fmt(f, &self.settings)?;

        Ok(())
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ReportHeader {
    name: String,
    description: Option<String>,
}

impl ReportHeader {
    pub fn builder() -> ReportHeaderBuilder {
        ReportHeaderBuilder::new()
    }

    fn _fmt(
        &self,
        f: &mut std::fmt::Formatter<'_>,
        settings: &HeaderFormatSettings,
    ) -> std::fmt::Result {
        writeln!(f, "{}{}", settings.marker, self.name)?;
        if settings.display_description {
            if let Some(description) = &self.description {
                writeln!(f, "{description}")?;
            }
        }
        writeln!(f, "")?;
        Ok(())
    }
}

#[derive(Debug)]
pub struct ReportHeaderBuilder {
    name: Option<String>,
    description: Option<String>,
}

impl ReportHeaderBuilder {
    fn new() -> Self {
        Self {
            name: None,
            description: None,
        }
    }

    pub fn name(mut self, name: String) -> Self {
        self.name = Some(name);
        self
    }

    pub fn description(mut self, description: &str) -> Self {
        self.description = Some(description.to_string());
        self
    }

    pub fn build(self) -> Result<ReportHeader> {
        let Some(name) = self.name else {
            bail!("No report header name set");
        };

        let description = self.description;

        Ok(ReportHeader { name, description })
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ReportFooter<'a> {
    body: &'a ReportBody,
}

impl<'a> ReportFooter<'a> {
    fn from_body(body: &'a ReportBody) -> Self {
        Self { body }
    }

    fn _fmt(
        &self,
        f: &mut std::fmt::Formatter<'_>,
        settings: &ReportFormatSettings,
    ) -> std::fmt::Result {
        writeln!(f, "{}Summary", settings.body.marker)?;

        let num_passed = self.body.num_passed();
        let num_skipped = self.body.num_skipped();
        let num_failed = self.body.num_failed();
        let total = num_passed + num_skipped + num_failed;
        writeln!(
            f,
            "Passed: {num_passed}, Skipped: {num_skipped}, Failed: {num_failed} ({total} total)"
        )?;

        if num_failed > 0 {
            writeln!(f, "Failures:")?;
            for failure in self.body.failures() {
                failure._fmt(f, settings)?;
            }
        }

        Ok(())
    }
}

#[derive(Debug)]
pub struct ReportBuilder {
    header: Option<ReportHeader>,
    body: ReportBody,
    settings: ReportFormatSettings,
}

impl ReportBuilder {
    fn new() -> Self {
        Self {
            header: None,
            body: ReportBody::new(),
            settings: ReportFormatSettings::default(),
        }
    }

    pub fn section(mut self, section: ReportSection) -> Self {
        self.body.insert(section);
        self
    }

    pub fn header(mut self, header: ReportHeader) -> Self {
        self.header = Some(header);
        self
    }

    pub fn settings(mut self, settings: ReportFormatSettings) -> Self {
        self.settings = settings;
        self
    }

    pub fn color_mode(mut self, mode: ColorMode) -> Self {
        self.settings.body.item_settings.color.mode = mode;
        self
    }

    pub fn build(self) -> Result<Report> {
        let Some(header) = self.header else {
            bail!("No report header set");
        };

        let body = self.body;
        if body.is_empty() {
            bail!("Empty report body");
        }

        let settings = self.settings;

        Ok(Report {
            header,
            body,
            settings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::indoc;
    use pretty_assertions::assert_eq;

    #[test]
    fn test_report_format() {
        let pass1 = ReportItem {
            name: String::from("item-1"),
            description: Some("Do thing 1".to_string()),
            status: Status::Pass,
            duration: None,
        };

        let pass2 = ReportItem {
            name: String::from("item-2"),
            description: Some("Do thing 2".to_string()),
            status: Status::Pass,
            duration: None,
        };

        let pass3 = ReportItem {
            name: String::from("item-3"),
            description: Some("Do thing 3".to_string()),
            status: Status::Pass,
            duration: None,
        };

        let skip1 = ReportItem {
            name: String::from("item-4"),
            description: Some("Do thing 4".to_string()),
            status: Status::Skip {
                reason: Reason("Was skipped this time around".to_string()),
            },
            duration: None,
        };

        let skip2 = ReportItem {
            name: String::from("item-5"),
            description: Some("Do thing 5".to_string()),
            status: Status::Skip {
                reason: Reason("Was skipped because I didn't want to do it".to_string()),
            },
            duration: None,
        };

        let skip3 = ReportItem {
            name: String::from("item-6"),
            description: Some("Do thing 6".to_string()),
            status: Status::Skip {
                reason: Reason("Was skipped for no good reason".to_string()),
            },
            duration: None,
        };

        let fail1 = ReportItem {
            name: String::from("item-7"),
            description: Some("Do thing 7".to_string()),
            status: Status::Fail {
                reason: Reason("Failed for some reason".to_string()),
            },
            duration: None,
        };
        let fail2 = ReportItem {
            name: String::from("item-8"),
            description: Some("Do thing 8".to_string()),
            status: Status::Fail {
                reason: Reason("Failed for another reason".to_string()),
            },
            duration: None,
        };
        let fail3 = ReportItem {
            name: String::from("item-9"),
            description: Some("Do thing 9".to_string()),
            status: Status::Fail {
                reason: Reason("Failed because of a stupid mistake".to_string()),
            },
            duration: None,
        };

        let report = Report::builder()
            .header(
                ReportHeader::builder()
                    .name("Report".to_string())
                    .description("This is a report.")
                    .build()
                    .unwrap(),
            )
            .section(
                ReportSection::builder()
                    .name("section-1".to_string())
                    .register(pass1)
                    .register(pass2)
                    .register(pass3)
                    .build()
                    .unwrap(),
            )
            .section(
                ReportSection::builder()
                    .name("section-2".to_string())
                    .register(skip1)
                    .register(skip2)
                    .register(skip3)
                    .build()
                    .unwrap(),
            )
            .section(
                ReportSection::builder()
                    .name("section-3".to_string())
                    .register(fail1)
                    .register(fail2)
                    .register(fail3)
                    .build()
                    .unwrap(),
            )
            .build()
            .unwrap();

        let actual = report.to_string();
        let expected = indoc! {r#"
            # Report
            This is a report.

            ## section-1
            - [PASS] item-1
              Do thing 1
            - [PASS] item-2
              Do thing 2
            - [PASS] item-3
              Do thing 3
            Section summary: passed: 3, skipped: 0, failed: 0 (3 total)

            ## section-2
            - [SKIP] item-4
              Do thing 4
              Was skipped this time around
            - [SKIP] item-5
              Do thing 5
              Was skipped because I didn't want to do it
            - [SKIP] item-6
              Do thing 6
              Was skipped for no good reason
            Section summary: passed: 0, skipped: 3, failed: 0 (3 total)

            ## section-3
            - [FAIL] item-7
              Do thing 7
              Failed for some reason
            - [FAIL] item-8
              Do thing 8
              Failed for another reason
            - [FAIL] item-9
              Do thing 9
              Failed because of a stupid mistake
            Section summary: passed: 0, skipped: 0, failed: 3 (3 total)

            ## Summary
            Passed: 3, Skipped: 3, Failed: 3 (9 total)
            Failures:
            - section-3::item-7: Do thing 7
            - section-3::item-8: Do thing 8
            - section-3::item-9: Do thing 9
        "#};
        assert_eq!(actual, expected);
    }
}
