pub mod tree;
pub use tree::{TreeDiff, tree_diff};

use colored::{Color, Colorize};
use std::fmt::Display;

pub(crate) const DEFAULT_LEFT_MARKER: char = '-';
pub(crate) const DEFAULT_RIGHT_MARKER: char = '+';
pub(crate) const DEFAULT_MARKER_COUNT: usize = 4;
pub(crate) const DEFAULT_INDENT_SPACES: usize = 2;
pub(crate) const DEFAULT_LEFT_COLOR: Color = Color::Green;
pub(crate) const DEFAULT_RIGHT_COLOR: Color = Color::Red;
use anyhow::Result;

fn parse_color(s: &str) -> Result<Color> {
    match s.to_lowercase().as_str() {
        "black" => Ok(Color::Black),
        "red" => Ok(Color::Red),
        "green" => Ok(Color::Green),
        "yellow" => Ok(Color::Yellow),
        "blue" => Ok(Color::Blue),
        "magenta" => Ok(Color::Magenta),
        "cyan" => Ok(Color::Cyan),
        "white" => Ok(Color::White),
        "bright black" => Ok(Color::BrightBlack),
        "bright red" => Ok(Color::BrightRed),
        "bright green" => Ok(Color::BrightGreen),
        "bright yellow" => Ok(Color::BrightYellow),
        "bright blue" => Ok(Color::BrightBlue),
        "bright magenta" => Ok(Color::BrightMagenta),
        "bright cyan" => Ok(Color::BrightCyan),
        "bright white" => Ok(Color::BrightWhite),
        other => anyhow::bail!(
            "unknown color {:?}; valid values: black, red, green, yellow, blue, magenta, cyan, \
             white, bright black, bright red, bright green, bright yellow, bright blue, \
             bright magenta, bright cyan, bright white",
            other
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    /// Always emit ANSI color codes (overrides NO_COLOR and TTY detection).
    Always,
    /// Never emit ANSI color codes.
    Never,
    /// Let `colored`'s TTY detection decide.
    Auto,
}

/// Wrap `s` with ANSI color codes according to `mode`.
/// For `Never` the string is returned as-is; for `Always`/`Auto` coloring is
/// applied and `colored`'s own TTY / NO_COLOR logic handles the rest.
pub(crate) fn apply_color(s: String, color: Color, mode: ColorMode) -> impl Display {
    match mode {
        ColorMode::Never => s.normal(),
        ColorMode::Always | ColorMode::Auto => s.color(color),
    }
}

/// Same as `apply_color` but for the `.dimmed()` style used on unchanged lines.
pub(crate) fn apply_dimmed(s: String, mode: ColorMode) -> impl Display {
    match mode {
        ColorMode::Never => s.normal(),
        ColorMode::Always | ColorMode::Auto => s.dimmed(),
    }
}

#[derive(Debug)]
enum Side {
    Left,
    Right,
}

impl Display for Side {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Left => write!(f, "left"),
            Self::Right => write!(f, "right"),
        }
    }
}

fn header(side: Side, name: Option<&String>, marker: char, marker_len: usize) -> String {
    let marker_bar = marker.to_string().repeat(marker_len);

    let name = match name {
        Some(name) => {
            let extra_space = match side {
                Side::Left => " ", // 'right' is one more character than 'left' so we need a padding space
                Side::Right => "",
            };
            format!("{side}:{extra_space} {name}")
        }
        None => format!("{side}"),
    };

    format!("{marker_bar} {name}")
}

enum ColorSide {
    Left,
    Right,
    Both,
}

fn display_str(num: Option<usize>, max_width: Option<usize>) -> String {
    match max_width {
        Some(width) => match num {
            Some(num) => format!("{num:>width$}"),
            None => " ".repeat(width),
        },
        None => match num {
            Some(num) => num.to_string(),
            None => String::from(" "),
        },
    }
    /*
    if let Some(num) = num {
        num.to_string()
    } else {
        String::from(" ")
    }
    */
}

#[derive(Debug)]
pub enum Diff<'a, T> {
    Same,
    Diff {
        settings: &'a DiffSettings,
        diff: Vec<diff::Result<T>>,
    },
}

impl<T> Diff<'_, T> {
    pub fn is_clean(&self) -> bool {
        if let Diff::Same = self { true } else { false }
    }

    pub fn is_dirty(&self) -> bool {
        !self.is_clean()
    }
}

impl<T> Display for Diff<'_, T>
where
    T: Display,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Same => write!(f, "")?,
            Self::Diff { settings, diff } => {
                let max_num_width = settings.max_line_number.map(|x| x.ilog10() as usize + 1);
                let left_color = settings.left_color.unwrap_or(DEFAULT_LEFT_COLOR);
                let right_color = settings.right_color.unwrap_or(DEFAULT_RIGHT_COLOR);
                let indent = " ".repeat(settings.indent_spaces);
                let mode = settings.color_mode();

                let left_header = header(
                    Side::Left,
                    settings.left_name.as_ref(),
                    settings.left_marker,
                    settings.marker_count,
                );
                let right_header = header(
                    Side::Right,
                    settings.right_name.as_ref(),
                    settings.right_marker,
                    settings.marker_count,
                );
                writeln!(f, "{}", apply_color(left_header, left_color, mode))?;
                writeln!(f, "{}", apply_color(right_header, right_color, mode))?;

                let mut line_num_a = 0;
                let mut line_num_b = 0;
                for line in diff {
                    let (sep, content, line_num_a_display, line_num_b_display, color) = match line {
                        diff::Result::Left(l) => {
                            line_num_a += 1;
                            ('-', l, Some(line_num_a), None, ColorSide::Left)
                        }
                        diff::Result::Both(l, _) => {
                            line_num_a += 1;
                            line_num_b += 1;
                            ('|', l, Some(line_num_a), Some(line_num_b), ColorSide::Both)
                        }
                        diff::Result::Right(r) => {
                            line_num_b += 1;
                            ('+', r, None, Some(line_num_b), ColorSide::Right)
                        }
                    };

                    let line_num_a_display = display_str(line_num_a_display, max_num_width);
                    let line_num_b_display = display_str(line_num_b_display, max_num_width);
                    let line = format!(
                        "{indent}{line_num_a_display}{indent}{line_num_b_display} {sep} {content}"
                    );
                    let line = match color {
                        ColorSide::Left => apply_color(line, left_color, mode).to_string(),
                        ColorSide::Right => apply_color(line, right_color, mode).to_string(),
                        ColorSide::Both => apply_dimmed(line, mode).to_string(),
                    };
                    writeln!(f, "{line}")?;
                }
            }
        }
        Ok(())
    }
}

pub fn char_diff_t<'a, T>(
    left: &'a Diffable<T>,
    right: &'a Diffable<T>,
    settings: &'a DiffSettings,
) -> Diff<'a, char> {
    char_diff(&left.repr, &right.repr, settings)
}

/// Char-by-char comparison of 'expected' to 'actual', where 'actual' is (probably) a modified version of 'expected'
pub fn char_diff<'a>(left: &'a str, right: &'a str, settings: &'a DiffSettings) -> Diff<'a, char> {
    let diff = diff::chars(left, right);
    let mut same = true;

    // TODO: we probs need to forcibly modify settings so diffs arent printed line by line

    for line in &diff {
        match line {
            diff::Result::Left(_) => {
                same = false;
                break;
            }
            diff::Result::Both(_, _) => {
                continue;
            }
            diff::Result::Right(_) => {
                same = false;
                break;
            }
        }
    }
    if same {
        Diff::Same
    } else {
        Diff::Diff { settings, diff }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Diffable<T> {
    thing: T,
    repr: String,
}

impl<T> Diffable<T>
where
    T: Display,
{
    pub fn new(thing: T) -> Self {
        let repr = thing.to_string();
        Self { thing, repr }
    }

    pub fn repr(&self) -> &str {
        &self.repr
    }
}

pub fn line_diff<'a>(
    left: &'a str,
    right: &'a str,
    settings: &'a DiffSettings,
) -> Diff<'a, &'a str> {
    let diff = diff::lines(left, right);
    let mut same = true;

    for line in &diff {
        match line {
            diff::Result::Left(_) => {
                same = false;
                break;
            }
            diff::Result::Both(_, _) => {
                continue;
            }
            diff::Result::Right(_) => {
                same = false;
                break;
            }
        }
    }
    if same {
        Diff::Same
    } else {
        Diff::Diff { settings, diff }
    }
}

/// Line-by-line comparison of 'expected' to 'actual', where 'actual' is (probably) a modified version of 'expected'
pub fn line_diff_t<'a, T>(
    left: &'a Diffable<T>,
    right: &'a Diffable<T>,
    settings: &'a DiffSettings,
) -> Diff<'a, &'a str>
where
    T: Display,
{
    line_diff(&left.repr, &right.repr, settings)
}

// TODO: settings for no line numbers, plain style, no header, etc
// TODO: tests

#[derive(Debug, Clone)]
pub enum IndentKind {
    Space,
    Tab,
}

#[derive(Debug, Clone)]
pub struct Indent {
    kind: IndentKind,
    size: usize,
}

impl Default for Indent {
    fn default() -> Self {
        Self {
            kind: IndentKind::Space,
            size: 4,
        }
    }
}

impl Display for Indent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = self.size;
        let indent = match self.kind {
            IndentKind::Space => " ".repeat(n),
            IndentKind::Tab => "\t".repeat(n),
        };
        write!(f, "{indent}")
    }
}

pub fn parse_indent(s: &str) -> Result<Indent> {
    todo!();
}

#[derive(Debug, Clone, clap::Parser)]
pub struct DiffSettings {
    #[clap(long)]
    left_name: Option<String>,

    #[clap(long)]
    right_name: Option<String>,

    #[clap(long, default_value_t = DEFAULT_LEFT_MARKER)]
    left_marker: char,

    #[clap(long, default_value_t = DEFAULT_RIGHT_MARKER)]
    right_marker: char,

    #[clap(long, default_value_t = DEFAULT_MARKER_COUNT)]
    marker_count: usize,

    #[clap(long, default_value_t = DEFAULT_INDENT_SPACES)]
    indent_spaces: usize,

    #[clap(short, long)]
    force_color: bool,

    #[clap(long, value_parser = parse_color)]
    left_color: Option<Color>,

    #[clap(long, value_parser = parse_color)]
    right_color: Option<Color>,

    #[clap(long)]
    no_color: bool,

    #[clap(skip)]
    max_line_number: Option<usize>,

    #[clap(skip)]
    indent: Indent,
}

impl DiffSettings {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolve the effective color mode.
    ///
    /// Priority (highest wins):
    /// 1. `force_color` → Always
    /// 2. `NO_COLOR` env var set to a non-empty value → Never
    /// 3. `no_color` flag → Never
    /// 4. Otherwise → Auto (colored's TTY detection)
    pub fn color_mode(&self) -> ColorMode {
        if self.force_color {
            return ColorMode::Always;
        }
        if std::env::var("NO_COLOR").map_or(false, |v| !v.is_empty()) {
            return ColorMode::Never;
        }
        if self.no_color {
            return ColorMode::Never;
        }
        ColorMode::Auto
    }

    // TODO full builder stuff
    pub fn names(mut self, left: String, right: String) -> Self {
        self.left_name = Some(left);
        self.right_name = Some(right);
        self
    }

    pub fn max_line_number(mut self, n: usize) -> Self {
        self.max_line_number = Some(n);
        self
    }

    pub fn indent(&self) -> &Indent {
        &self.indent
    }
}

impl Default for DiffSettings {
    fn default() -> Self {
        Self {
            left_name: None,
            right_name: None,
            left_marker: DEFAULT_LEFT_MARKER,
            right_marker: DEFAULT_RIGHT_MARKER,
            marker_count: DEFAULT_MARKER_COUNT,
            indent_spaces: DEFAULT_INDENT_SPACES,
            force_color: false,
            left_color: Some(DEFAULT_LEFT_COLOR),
            right_color: Some(DEFAULT_RIGHT_COLOR),
            no_color: false,
            max_line_number: None,
            indent: Indent::default(),
        }
    }
}
