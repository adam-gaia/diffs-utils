use annotate_snippets::{AnnotationKind, Level, Renderer, Snippet, renderer::DecorStyle};
use std::{fmt::Display, ops::Range};
use winnow::error::ContextError;

#[derive(Debug)]
pub struct ParseError {
    message: String,
    // Byte spans are tracked, rather than line and column.
    // This makes it easier to operate on programmatically
    // and doesn't limit us to one definition for column count
    // which can depend on the output medium and application.
    span: Range<usize>,
    input: String,
}

impl ParseError {
    pub fn from_parse(error: winnow::error::ParseError<&str, ContextError>) -> Self {
        // The default renderer for `ContextError` is still used but that can be
        // customized as well to better fit your needs.
        let message = error.inner().to_string();
        let input = (*error.input()).to_owned();
        // Assume the error span is only for the first `char`. TODO: fix this
        let span = error.char_span();
        Self {
            message,
            span,
            input,
        }
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let messages = &[annotate_snippets::Level::ERROR
            .primary_title(&self.message)
            .element(
                annotate_snippets::Snippet::source(&self.input)
                    .line_start(1)
                    .fold(true)
                    .annotation(AnnotationKind::Context.span(self.span.clone())),
            )];
        let renderer = annotate_snippets::Renderer::plain().anonymized_line_numbers(false);
        let rendered = renderer.render(messages);
        rendered.fmt(f)
    }
}

impl std::error::Error for ParseError {}
