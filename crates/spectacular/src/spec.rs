use anyhow::{Result, anyhow};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};
use winnow::{
    Parser,
    error::{AddContext, ContextError, StrContext, StrContextValue},
    stream::AsChar,
    token::{rest, take_while},
};
use winnow::{ascii::newline, combinator::seq};
use winnow::{
    combinator::{alt, fail, opt},
    token::take_till,
};
use winnow::{
    combinator::{delimited, repeat},
    token::take_until,
};

pub mod inputs;
pub mod outputs;

mod file_tree;
pub use file_tree::{FileTree, Files};

mod description;
pub use description::Description;

mod command;
pub use command::Command;

mod id;
pub use id::ID;

mod stream;
pub use stream::Stream;

mod error;
pub use error::ParseError;

use crate::spec::{
    inputs::{Args, EnvVars, Inputs, inputs},
    outputs::{ExitCode, Outputs, outputs},
};

pub fn workdir(s: &mut &str) -> winnow::Result<PathBuf> {
    inline_string("Workdir").parse_next(s)
}

pub fn extra_files(s: &mut &str) -> winnow::Result<Files> {
    yaml_field("Extra files").parse_next(s)
}

pub fn stream<'a>(name: &'static str) -> impl Parser<&'a str, Stream, ContextError> {
    move |input: &mut &'a str| multiline_field(name).parse_next(input)
}

pub fn stdout(s: &mut &str) -> winnow::Result<Stream> {
    stream("Stdout").parse_next(s)
}

pub fn stderr(s: &mut &str) -> winnow::Result<Stream> {
    stream("Stderr").parse_next(s)
}

pub fn env(s: &mut &str) -> winnow::Result<EnvVars> {
    yaml_field("Env").parse_next(s)
}

pub fn word(s: &mut &str) -> winnow::Result<String> {
    take_till(1.., |c: char| c.is_space() || c.is_newline())
        .context(StrContext::Label("command or argument"))
        .context(StrContext::Expected(StrContextValue::Description(
            "non-whitespace characters",
        )))
        .map(|s: &str| s.to_string())
        .parse_next(s)
}

fn emptyline(s: &mut &str) -> winnow::Result<()> {
    newline.map(|_| ()).parse_next(s)
}

pub fn optemptylines(s: &mut &str) -> winnow::Result<()> {
    repeat(0.., emptyline).parse_next(s)
}

fn spec_id(s: &mut &str) -> winnow::Result<ID> {
    let id_str = sub_header(rest_of_line).parse_next(s)?;
    ID::from_str(&id_str).map_err(|parse_error| {
        // Convert the ParseError back to ContextError
        // The ID parser already has good context, so we just need to create a basic error
        ContextError::new()
    })
}

fn spec_description(s: &mut &str) -> winnow::Result<Description> {
    // Parse freeform text until we hit a "###" section header
    // We'll consume text line by line until we find a line starting with "###"
    let start_pos = *s;
    let mut end_pos = *s;

    // Find the position right before "\n###" or at end of string
    while !end_pos.is_empty() {
        if end_pos.starts_with("\n###") || end_pos.starts_with("###") {
            break;
        }
        // Consume one character
        end_pos = &end_pos[1..];
    }

    let desc_text = &start_pos[..start_pos.len() - end_pos.len()];
    *s = end_pos;

    let trimmed = desc_text.trim_end_matches('\n').trim_end_matches(' ');
    Description::from_str(trimmed).map_err(|_| ContextError::new())
}

impl IsNumber for ExitCode {}
pub fn exit_code(s: &mut &str) -> winnow::Result<ExitCode> {
    inline_number("Exit code").parse_next(s)
}

fn spec(s: &mut &str) -> winnow::Result<Spec> {
    seq! {Spec{
        id: spec_id,
        _: optemptylines,
        description: opt(spec_description),
        _: optemptylines,
        inputs: inputs,
        _: optemptylines,
        outputs: opt(outputs).map(|outputs| match outputs {
            Some(outputs) => outputs,
            None => Outputs::default(),
        }),
        _: optemptylines,
    }}
    .parse_next(s)
}

impl FromStr for Spec {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        spec.parse(s).map_err(|e| anyhow!("{e}"))
    }
}

fn header<'a, T>(
    mut combinator: impl Parser<&'a str, T, ContextError>,
) -> impl Parser<&'a str, T, ContextError> {
    move |input: &mut &'a str| {
        let _ = "# "
            .context(StrContext::Label("file header"))
            .context(StrContext::Expected(StrContextValue::Description(
                "markdown header starting with '# '",
            )))
            .parse_next(input)?;
        let res = combinator.parse_next(input)?;
        let _ = newline
            .context(StrContext::Expected(StrContextValue::Description(
                "newline after header",
            )))
            .parse_next(input)?;
        Ok(res)
    }
}

fn sub_header<'a, T>(
    mut combinator: impl Parser<&'a str, T, ContextError>,
) -> impl Parser<&'a str, T, ContextError> {
    move |input: &mut &'a str| {
        let _ = "## "
            .context(StrContext::Label("spec header"))
            .context(StrContext::Expected(StrContextValue::Description(
                "spec ID starting with '## '",
            )))
            .parse_next(input)?;
        let res = combinator.parse_next(input)?;
        let _ = newline
            .context(StrContext::Expected(StrContextValue::Description(
                "newline after spec header",
            )))
            .parse_next(input)?;
        Ok(res)
    }
}

pub fn sub_sub_header<'a, T>(
    mut combinator: impl Parser<&'a str, T, ContextError>,
) -> impl Parser<&'a str, T, ContextError> {
    move |input: &mut &'a str| {
        let _ = "### "
            .context(StrContext::Label("section header"))
            .context(StrContext::Expected(StrContextValue::Description(
                "section name starting with '### '",
            )))
            .parse_next(input)?;
        let res = combinator.parse_next(input)?;
        let _ = newline
            .context(StrContext::Expected(StrContextValue::Description(
                "newline after section header",
            )))
            .parse_next(input)?;
        Ok(res)
    }
}

fn field_name<'a>(mut name: &'static str) -> impl Parser<&'a str, (), ContextError> {
    move |input: &mut &'a str| {
        let _ = "**"
            .context(StrContext::Expected(StrContextValue::Description(
                "field marker **",
            )))
            .parse_next(input)?;
        let _ = name
            .context(StrContext::Label("field name"))
            .context(StrContext::Expected(StrContextValue::Description(name)))
            .parse_next(input)?;
        let _ = ":**"
            .context(StrContext::Expected(StrContextValue::Description(
                "field marker :**",
            )))
            .parse_next(input)?;
        Ok(())
    }
}

fn inline_string<'a, T>(name: &'static str) -> impl Parser<&'a str, T, ContextError>
where
    T: FromStr,
{
    move |input: &mut &'a str| {
        let _ = field_name(name).parse_next(input)?;
        let _ = " "
            .context(StrContext::Expected(StrContextValue::Description(
                "space after field name",
            )))
            .parse_next(input)?;
        let output = inline_block
            .parse_to()
            .context(StrContext::Label(name))
            .context(StrContext::Expected(StrContextValue::Description(
                "inline value in backticks",
            )))
            .parse_next(input)?;
        let _ = newline
            .context(StrContext::Expected(StrContextValue::Description(
                "newline after field",
            )))
            .parse_next(input)?;
        Ok(output)
    }
}

trait IsNumber {}
impl IsNumber for u8 {}
impl IsNumber for u16 {}
impl IsNumber for u32 {}
impl IsNumber for u64 {}
impl IsNumber for u128 {}
impl IsNumber for usize {}
impl IsNumber for i8 {}
impl IsNumber for i16 {}
impl IsNumber for i32 {}
impl IsNumber for i64 {}
impl IsNumber for i128 {}
impl IsNumber for isize {}
impl IsNumber for f32 {}
impl IsNumber for f64 {}

fn inline_number<'a, T>(name: &'static str) -> impl Parser<&'a str, T, ContextError>
where
    T: FromStr,
    T: IsNumber,
{
    move |input: &mut &'a str| {
        let _ = field_name(name).parse_next(input)?;
        let _ = " "
            .context(StrContext::Expected(StrContextValue::Description(
                "space after field name",
            )))
            .parse_next(input)?;
        let output = take_until(1.., "\n")
            .parse_to()
            .context(StrContext::Label(name))
            .context(StrContext::Expected(StrContextValue::Description("number")))
            .parse_next(input)?;
        let _ = newline
            .context(StrContext::Expected(StrContextValue::Description(
                "newline after field",
            )))
            .parse_next(input)?;
        Ok(output)
    }
}

fn indent(s: &mut &str) -> winnow::Result<()> {
    "    ".map(|_| ()).parse_next(s)
}

fn backticks(s: &mut &str) -> winnow::Result<()> {
    "```".map(|_| ()).parse_next(s)
}

fn markdown_block<'a>(s: &mut &'a str) -> winnow::Result<&'a str> {
    backticks
        .context(StrContext::Expected(StrContextValue::Description(
            "opening ```",
        )))
        .parse_next(s)?;
    let _ = newline
        .context(StrContext::Expected(StrContextValue::Description(
            "newline after ```",
        )))
        .parse_next(s)?;
    let block = take_until(0.., "```")
        .context(StrContext::Label("code block content"))
        .map(|s: &str| match s.strip_suffix("\n") {
            Some(s) => s,
            None => s,
        })
        .parse_next(s)?;
    backticks
        .context(StrContext::Expected(StrContextValue::Description(
            "closing ```",
        )))
        .parse_next(s)?;
    let _ = newline
        .context(StrContext::Expected(StrContextValue::Description(
            "newline after ```",
        )))
        .parse_next(s)?;
    Ok(block)
}

fn inline_block<'a>(s: &mut &'a str) -> winnow::Result<&'a str> {
    let _ = "`"
        .context(StrContext::Expected(StrContextValue::CharLiteral('`')))
        .parse_next(s)?;
    let block = take_until(1.., "`")
        .context(StrContext::Label("inline code"))
        .context(StrContext::Expected(StrContextValue::Description(
            "text enclosed in backticks",
        )))
        .parse_next(s)?;
    let _ = "`"
        .context(StrContext::Expected(StrContextValue::CharLiteral('`')))
        .parse_next(s)?;
    Ok(block)
}

pub fn multiline_field<'a, T>(name: &'static str) -> impl Parser<&'a str, T, ContextError>
where
    T: FromStr,
{
    move |input: &mut &'a str| {
        let _ = field_name(name).parse_next(input)?;
        let _ = newline
            .context(StrContext::Expected(StrContextValue::Description(
                "newline after field name",
            )))
            .parse_next(input)?;
        let _ = opt(newline).parse_next(input)?;
        markdown_block
            .parse_to()
            .context(StrContext::Label(name))
            .context(StrContext::Expected(StrContextValue::Description(
                "markdown code block",
            )))
            .parse_next(input)
    }
}

fn yaml_field<'a, T>(name: &'static str) -> impl Parser<&'a str, T, ContextError>
where
    T: DeserializeOwned,
{
    move |input: &mut &'a str| {
        let _ = field_name(name).parse_next(input)?;
        let _ = newline
            .context(StrContext::Expected(StrContextValue::Description(
                "newline after field name",
            )))
            .parse_next(input)?;
        let yaml = markdown_block.parse_next(input)?;
        let output = serde_yaml_ng::from_str(&yaml).map_err(|_e| ContextError::new())?;
        Ok(output)
    }
}

fn rest_of_line(s: &mut &str) -> winnow::Result<String> {
    take_till(1.., |c: char| c == '\n')
        .map(|s: &str| s.to_string())
        .parse_next(s)
}
#[derive(Debug, Eq, PartialEq)]
pub struct Spec {
    pub id: ID,
    pub description: Option<Description>,
    pub inputs: Inputs,
    pub outputs: Outputs,
}

fn file_title(s: &mut &str) -> winnow::Result<String> {
    header(rest_of_line).parse_next(s)
}

fn file_description(s: &mut &str) -> winnow::Result<String> {
    // Try to find the pattern \n\n## (description followed by a spec)
    alt((
        // If we find \n\n##, consume up to it plus one newline
        (take_until(1.., "\n\n##"), newline).map(|(desc, _)| format!("{}\n", desc)),
        // Otherwise, consume everything (for descriptions at end of file or without specs)
        rest.map(|s: &str| s.trim_end_matches('\n').to_string()),
    ))
    .parse_next(s)
}

fn specs(s: &mut &str) -> winnow::Result<Vec<Spec>> {
    repeat(1.., spec).parse_next(s)
}

#[derive(Debug, Eq, PartialEq)]
pub struct FileHeader {
    title: String,
    description: Option<String>,
}

fn file_header(s: &mut &str) -> winnow::Result<FileHeader> {
    seq! {FileHeader{
        title: file_title,
        _: optemptylines,
        description: opt(file_description)
    }}
    .parse_next(s)
}

#[derive(Debug, Eq, PartialEq)]
pub struct SpecsFile {
    header: FileHeader,
    specs: Vec<Spec>,
}

fn specs_file(s: &mut &str) -> winnow::Result<SpecsFile> {
    seq! {SpecsFile{
        header: file_header,
        _: optemptylines,
        specs: specs,
    }}
    .parse_next(s)
}

impl SpecsFile {
    pub fn read(path: &Path) -> Result<Self> {
        let contents = fs::read_to_string(&path)?;
        specs_file.parse(&contents).map_err(|e| anyhow!("{e}"))
    }

    pub fn specs(self) -> impl Iterator<Item = Spec> {
        self.specs.into_iter()
    }
}

pub fn args(s: &mut &str) -> winnow::Result<Args> {
    multiline_field("Args").parse_next(s)
}

#[cfg(test)]
mod tests {
    use crate::spec::inputs::{command, stdin};

    use super::*;
    use indoc::indoc;
    use pretty_assertions::assert_eq;

    #[test]
    fn test_file_title() {
        let input = "# Title\n";
        let expected = Ok(String::from("Title"));
        let parsed = file_title.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_file_description() {
        let input = "Description";
        let expected = Ok(input.to_string());
        let parsed = file_description.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_file_header() {
        let input = indoc! {r#"
            # Title
            Description
        "#};
        let expected = Ok(FileHeader {
            title: String::from("Title"),
            description: Some(String::from("Description")),
        });
        let parsed = file_header.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_file_header_with_space() {
        let input = indoc! {r#"
            # Title

            Description
        "#};
        let expected = Ok(FileHeader {
            title: "Title".to_string(),
            description: Some("Description".to_string()),
        });
        let parsed = file_header.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_file_multi_line_header() {
        let input = indoc! {r#"
            # Title

            Description
            Description #2
        "#};
        let expected = Ok(FileHeader {
            title: "Title".to_string(),
            description: Some("Description\nDescription #2".to_string()),
        });
        let parsed = file_header.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_file_multi_line_header_with_indention() {
        let input = indoc! {r#"
            # Title

            Description
                Description #2
                Description #3
        "#};
        let expected = Ok(FileHeader {
            title: "Title".to_string(),
            description: Some("Description\n    Description #2\n    Description #3".to_string()),
        });
        let parsed = file_header.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_file_multi_line_header_with_middle_empty_line() {
        let input = indoc! {r#"
            # Title

            Description

            Description #2
        "#};
        let expected = Ok(FileHeader {
            title: "Title".to_string(),
            description: Some("Description\n\nDescription #2".to_string()),
        });
        let parsed = file_header.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_word() {
        let input = "foo";
        let expected = Ok(input.to_string());
        let parsed = word.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_word_stops_at_space() {
        let mut input = "foo ";
        let expected = Ok(String::from("foo"));
        let parsed = word.parse_next(&mut input);
        assert_eq!(parsed, expected);
        assert_eq!(input, " ");
    }

    #[test]
    fn test_word_stops_at_tab() {
        let mut input = "foo\t";
        let expected = Ok(String::from("foo"));
        let parsed = word.parse_next(&mut input);
        assert_eq!(parsed, expected);
        assert_eq!(input, "\t");
    }

    #[test]
    fn test_word_stops_at_newline() {
        let mut input = "foo\n";
        let expected = Ok(String::from("foo"));
        let parsed = word.parse_next(&mut input);
        assert_eq!(parsed, expected);
        assert_eq!(input, "\n");
    }

    #[test]
    fn test_parse_header() {
        let input = "# Foo\n";
        let expected = Ok("Foo".to_string());
        let parsed = header(word).parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_sub_header() {
        let input = "## Foo\n";
        let expected = Ok("Foo".to_string());
        let parsed = sub_header(word).parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_sub_sub_header() {
        let input = "### Foo\n";
        let expected = Ok("Foo".to_string());
        let parsed = sub_sub_header(word).parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_inline_number() {
        let input = "**Number:** 10\n";
        let expected = Ok(10);
        let parsed = inline_number("Number").parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_inline_block() {
        let input = "`foo bar`";
        let expected = Ok("foo bar");
        let parsed = inline_block.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_spec_id() {
        let input = "## SPEC-001\n";
        let expected = Ok(ID::from_str("SPEC-001").unwrap());
        let parsed = spec_id.parse(input);
        assert_eq!(parsed, expected);
    }

    #[derive(Debug, Eq, PartialEq)]
    struct Foo(String);
    impl FromStr for Foo {
        type Err = ();
        fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
            Ok(Self(s.to_string()))
        }
    }

    #[test]
    fn test_parse_inline_string() {
        let input = "**Foo:** `foo bar`\n";
        let expected = Ok(Foo("foo bar".to_string()));
        let parsed = inline_string("Foo").parse(input);
        assert_eq!(parsed, expected)
    }

    #[test]
    fn test_parse_exit_code() {
        let input = "**Exit code:** 0\n";
        let expected = Ok(ExitCode::SUCCESS);
        let parsed = exit_code.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_command() {
        let input = indoc! {r#"
            **Command:**
            ```
            foo bar baz
            ```
        "#};
        let expected = Ok(Command {
            exec: String::from("foo"),
            args: vec![String::from("bar"), String::from("baz")],
        });
        let parsed = command.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_command_with_extra_line() {
        let input = indoc! {r#"
            **Command:**

            ```
            foo bar baz
            ```
        "#};
        let expected = Ok(Command {
            exec: String::from("foo"),
            args: vec![String::from("bar"), String::from("baz")],
        });
        let parsed = command.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_command_with_relative_path() {
        let input = indoc! {r#"
            **Command:**
            ```
            ./target/debug/specs
            ```
        "#};
        let expected = Ok(Command {
            exec: String::from("./target/debug/specs"),
            args: vec![],
        });
        let parsed = command.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_command_with_absolute_path() {
        let input = indoc! {r#"
            **Command:**
            ```
            /usr/bin/specs
            ```
        "#};
        let expected = Ok(Command {
            exec: String::from("/usr/bin/specs"),
            args: vec![],
        });
        let parsed = command.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_command_with_dashes() {
        let input = indoc! {r#"
            **Command:**
            ```
            my-command --flag value
            ```
        "#};
        let expected = Ok(Command {
            exec: String::from("my-command"),
            args: vec![String::from("--flag"), String::from("value")],
        });
        let parsed = command.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_backticks() {
        let input = "```";
        let expected = Ok(());
        let parsed = backticks.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_markdown_block() {
        let input = indoc! {r#"
            ```
            foo bar
            ```
        "#};
        let expected = Ok("foo bar");
        let parsed = markdown_block.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_env_field() {
        let input = indoc! {r#"
            **Env:**
            ```
            FOO: "foo"
            BAR: "bar"
            BAZ: "baz"
            ```
        "#};

        let expected = Ok(EnvVars::from_tuples(&[
            ("FOO", "foo"),
            ("BAR", "bar"),
            ("BAZ", "baz"),
        ]));

        let parsed = env.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_description() {
        let input = indoc! {r#"
            Multi
            line
            description.
            It's very long.
        "#};
        let expected = Ok(Description::from_str(indoc! {r#"
            Multi
            line
            description.
            It's very long."#})
        .unwrap());
        let parsed = spec_description.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_stdin() {
        let input = indoc! {r#"
            **Stdin:**
            ```
            hello program
            please do these things
            - thing 1
            - thing 2
            - thing 3
            ```
        "#};
        let expected = Ok(Stream::from_str(indoc! {r#"
            hello program
            please do these things
            - thing 1
            - thing 2
            - thing 3"#})
        .unwrap());
        let parsed = stdin.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_stdout() {
        let input = indoc! {r#"
            **Stdout:**
            ```
            == stdout ==
            program did thing
            lots of text
            ```
        "#};
        let expected = Ok(Stream::from_str(indoc! {r#"
            == stdout ==
            program did thing
            lots of text"#})
        .unwrap());
        let parsed = stdout.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_stderr() {
        let input = indoc! {r#"
            **Stderr:**
            ```
            [info] did thing
            [warn] warning thing happened
            [error] bad bad bad
            ```
        "#};
        let expected = Ok(Stream::from_str(indoc! {r#"
            [info] did thing
            [warn] warning thing happened
            [error] bad bad bad"#})
        .unwrap());
        let parsed = stderr.parse(input);
        assert_eq!(parsed, expected);
    }

    fn foobar(s: &mut &str) -> winnow::Result<FooBar> {
        "foobar".map(|_| FooBar {}).parse_next(s)
    }

    #[derive(Debug, Eq, PartialEq)]
    struct FooBar {}
    impl FromStr for FooBar {
        type Err = ParseError;
        fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
            foobar.parse(s).map_err(|e| ParseError::from_parse(e))
        }
    }

    #[test]
    fn test_parse_multiline_field() {
        let input = indoc! {r#"
            **Name:**
            ```
            foobar
            ```
        "#};
        let expected = Ok(FooBar {});
        let parsed = multiline_field("Name").parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_multiline_field_with_empty_line() {
        let input = indoc! {r#"
            **Name:**

            ```
            foobar
            ```
        "#};
        let expected = Ok(FooBar {});
        let parsed = multiline_field("Name").parse(input);
        assert_eq!(parsed, expected);
    }

    fn empty_foobar(s: &mut &str) -> winnow::Result<EmptyFooBar> {
        "".map(|_| EmptyFooBar {}).parse_next(s)
    }

    #[test]
    fn test_parse_multi_line_markdown_block() {
        let input = indoc! {r#"
            ```
            foo
            bar
            ```
        "#};
        let expected = Ok("foo\nbar");
        let parsed = markdown_block.parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_empty_markdown_block() {
        let input = indoc! {r#"
            ```
            ```
        "#};
        let expected = Ok("");
        let parsed = markdown_block.parse(input);
        assert_eq!(parsed, expected);
    }

    #[derive(Debug, Eq, PartialEq)]
    struct EmptyFooBar {}
    impl FromStr for EmptyFooBar {
        type Err = ParseError;
        fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
            empty_foobar.parse(s).map_err(|e| ParseError::from_parse(e))
        }
    }

    #[test]
    fn test_parse_empty_multiline_field() {
        let input = indoc! {r#"
            **Name:**
            ```
            ```
        "#};
        let expected = Ok(EmptyFooBar {});
        let parsed = multiline_field("Name").parse(input);
        assert_eq!(parsed, expected);
    }

    #[test]
    fn test_parse_args() {
        let input = indoc! {r#"
            **Args:**
            ```
            --foo
            --bar
            xyz
            ```
        "#};
        let expected = Ok(Args::new(&["--foo", "--bar", "xyz"]));
        let parsed = args.parse(input);
        assert_eq!(parsed, expected);
    }

    // TODO: test this
    const FOOBAR_SPEC: &'static str = indoc! {r#"
        ## FOOBAR-001
    
        Given the inputs
        - arg `--foobar`
        - env `FOOBAR=foobar`
        - stdin `foobar`
        - regular file `foobar` with contents `foobar` in the current working directory
        the foo bar program should print 'foobar' to stdout and stderr and return code 123.
        The `foobar` file in the working dir will be removed.

        ### Inputs
        **Args:**
        ```
        --foobar
        ```

        **Stdin:**
        ```
        foobar
        ```

        **Env:**
        ```yaml
        FOOBAR: "foobar"
        ```

        **Workdir:** `/tmp/foobar`

        ### Outputs
        **Exit code:** 123

        **Stdout:**
        ```
        foobar
        ```

        **Stderr:**
        ```
        foobar
        ```

        **Workdir:** `/tmp/empty`

        **Extra Files**:
        ```
        ```
    "#};

    #[test]
    fn test_parse_spec() {
        let input = indoc! {r#"
                ## SPEC-001
                Description text goes here

                ### Inputs
                **Command:**
                ```
                foo
                ```

                **Stdin:**
                ```
                stdin
                ```
                **Env:**
                ```
                FOO: "foo"
                ```
                **Workdir:** `/tmp/test`

                **Extra files:**
                ```

                ```

                ### Outputs
                **Stdout:**
                ```
                stdout
                ```
                **Stderr:**
                ```
                stderr
                ```
                **Exit code:** 0

                **Workdir:** `/tmp/test`

                **Extra files:**
                ```

                ```
            "#};
        let expected = Ok(Spec {
            id: ID::from_str("SPEC-001").unwrap(),
            description: Some(Description::from_str("Description text goes here").unwrap()),
            inputs: Inputs {
                command: Command::from_str("foo").unwrap(),
                stdin: Some(Stream::from_str("stdin").unwrap()),
                env: Some(EnvVars::from_tuples(&[("FOO", "foo")])),
                cwd: Some(PathBuf::from("/tmp/test")),
                extra_files: Some(Files::empty()),
            },
            outputs: Outputs {
                stdout: Some(Stream::from_str("stdout").unwrap()),
                stderr: Some(Stream::from_str("stderr").unwrap()),
                code: ExitCode::SUCCESS,
                cwd: Some(PathBuf::from("/tmp/test")),
                extra_files: Some(Files::empty()),
            },
        });
        let parsed = spec.parse(input);
        assert_eq!(parsed, expected);
    }

    const HELLO_FULL_SPEC: &'static str = indoc! {r#"
        ## SPEC-001

        Test gnu hello world program

        ### Inputs
        
        **Command:**
        ```
        hello
        ```

        **Stdin:**
        ```
        ```

        **Env:**
        ```
        ```

        **Extra files:**
        ```
        ```

        ### Outputs
        **Exit code:** 0

        **Stdout:**
        ```
        hello
        ```

        **Stderr:**
        ```
        ```

        **Extra files:**
        ```
        ```
    "#};

    const HELLO_SMALL_SPEC: &'static str = indoc!(
        r#"
            ## SPEC-001
            Test gnu hello world program

            ### Inputs
            **Command:**
            ```
            hello
            ```

            ### Outputs
            **Stdout:**
            ```
            hello
            ```
        "#
    );

    #[test]
    fn test_full_spec() {
        let full = Spec::from_str(&HELLO_FULL_SPEC);
        assert!(full.is_ok())
    }

    #[test]
    fn test_partial_spec() {
        let partial = Spec::from_str(&HELLO_SMALL_SPEC);
        assert!(partial.is_ok());
    }

    #[test]
    fn test_parse_file() {
        let input = indoc! {r#"
            # Hello world spec

            Description
            goes
            here.

            Empty lines in the middle should be picked up, but the next empty line shouldn't get picked up.

            ## HELLO-001
            Description 1

            ### Inputs
            **Command:**
            ```
            hello
            ```

            ### Outputs
            **Stdout:**
            ```
            hello
            ```

            ## HELLO-002
            Description 2

            ### Inputs
            **Command:**
            ```
            hello
            ```

            ### Outputs
            **Stdout:**
            ```
            hello
            ```
        "#};
        let expected = Ok(SpecsFile {
            header: FileHeader {
                title: String::from("Hello world spec"),
                description: Some(String::from(
                    "Description\ngoes\nhere.\n\nEmpty lines in the middle should be picked up, but the next empty line shouldn't get picked up.\n",
                )),
            },
            specs: vec![
                Spec {
                    id: ID::from_str("HELLO-001").unwrap(),
                    description: Some(Description::from_str("Description 1").unwrap()),
                    inputs: Inputs {
                        command: Command::from_str("hello").unwrap(),
                        stdin: None,
                        env: None,
                        cwd: None,
                        extra_files: None,
                    },
                    outputs: Outputs {
                        stdout: Some(Stream::from_str("hello").unwrap()),
                        stderr: None,
                        code: ExitCode::SUCCESS,
                        cwd: None,
                        extra_files: None,
                    },
                },
                Spec {
                    id: ID::from_str("HELLO-002").unwrap(),
                    description: Some(Description::from_str("Description 2").unwrap()),
                    inputs: Inputs {
                        command: Command::from_str("hello").unwrap(),
                        stdin: None,
                        env: None,
                        cwd: None,
                        extra_files: None,
                    },
                    outputs: Outputs {
                        stdout: Some(Stream::from_str("hello").unwrap()),
                        stderr: None,
                        code: ExitCode::SUCCESS,
                        cwd: None,
                        extra_files: None,
                    },
                },
            ],
        });
        let parsed = specs_file.parse(input);
        assert_eq!(parsed, expected);
    }
}
