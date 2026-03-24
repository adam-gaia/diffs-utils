use std::path::Path;

/// One segment within a single expected line.
pub enum InlineSegment {
    Literal(String),
    RestOfLine,     // [[..]]
    Cwd,            // [[CWD]]
    EnvVar(String), // [[FOO]]
}

/// One line in the pattern.
pub enum PatternLine {
    /// `[[...]]` on its own line — skips any number of actual lines.
    MultiLineWildcard,
    /// A line containing zero or more inline segments.
    Inline(Vec<InlineSegment>),
}

pub struct Pattern {
    lines: Vec<PatternLine>,
}

pub struct PatternMatchResult {
    pub matched: bool,
    pub failure: Option<String>,
}

/// Returns `true` if `s` contains any pattern code tokens.
pub fn has_pattern_codes(s: &str) -> bool {
    let mut remaining = s;
    loop {
        match remaining.find("[[") {
            None => return false,
            Some(pos) => {
                let after = &remaining[pos + 2..];
                match after.find("]]") {
                    None => return false,
                    Some(close_pos) => {
                        let inner = &after[..close_pos];
                        if inner == "..." || classify_inner(inner).is_some() {
                            return true;
                        }
                        // Not a pattern code — advance past the closing ]]
                        remaining = &remaining[pos + 2 + close_pos + 2..];
                    }
                }
            }
        }
    }
}

fn classify_inner(inner: &str) -> Option<InlineSegment> {
    if inner == ".." {
        Some(InlineSegment::RestOfLine)
    } else if inner == "..." {
        // "..." only valid as a full-line token; inline context returns None so it
        // stays literal and parse_pattern handles it at the line level.
        None
    } else if inner == "CWD" {
        Some(InlineSegment::Cwd)
    } else if !inner.is_empty()
        && inner
            .chars()
            .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
    {
        Some(InlineSegment::EnvVar(inner.to_string()))
    } else {
        None
    }
}

fn parse_inline_segments(line: &str) -> Vec<InlineSegment> {
    let mut segments = Vec::new();
    let mut remaining = line;
    let mut current_literal = String::new();

    loop {
        match remaining.find("[[") {
            None => {
                current_literal.push_str(remaining);
                break;
            }
            Some(bracket_pos) => {
                let after = &remaining[bracket_pos + 2..];
                match after.find("]]") {
                    None => {
                        current_literal.push_str(remaining);
                        break;
                    }
                    Some(close_pos) => {
                        let inner = &after[..close_pos];
                        let token_len = bracket_pos + 2 + close_pos + 2;

                        if let Some(seg) = classify_inner(inner) {
                            // Flush accumulated literal before the `[[`
                            current_literal.push_str(&remaining[..bracket_pos]);
                            if !current_literal.is_empty() {
                                segments.push(InlineSegment::Literal(std::mem::take(
                                    &mut current_literal,
                                )));
                            }

                            let is_rest_of_line = matches!(seg, InlineSegment::RestOfLine);
                            segments.push(seg);

                            if is_rest_of_line {
                                return segments;
                            }

                            remaining = &remaining[token_len..];
                        } else {
                            // Not a valid code — treat the whole `[[inner]]` as literal text
                            current_literal.push_str(&remaining[..token_len]);
                            remaining = &remaining[token_len..];
                        }
                    }
                }
            }
        }
    }

    if !current_literal.is_empty() {
        segments.push(InlineSegment::Literal(current_literal));
    }

    segments
}

pub fn parse_pattern(s: &str) -> Pattern {
    let mut lines = Vec::new();

    for line in s.lines() {
        if line == "[[...]]" {
            lines.push(PatternLine::MultiLineWildcard);
        } else {
            lines.push(PatternLine::Inline(parse_inline_segments(line)));
        }
    }

    Pattern { lines }
}

/// Try to match `actual_line` against `segments`.
/// Returns `Ok(true)` on match, `Ok(false)` on non-match, `Err(msg)` on env-var error.
fn line_matches(actual_line: &str, segments: &[InlineSegment], cwd: &Path) -> Result<bool, String> {
    let mut remaining = actual_line;

    for segment in segments {
        match segment {
            InlineSegment::Literal(s) => match remaining.strip_prefix(s.as_str()) {
                Some(rest) => remaining = rest,
                None => return Ok(false),
            },
            InlineSegment::Cwd => {
                let cwd_str = cwd.to_string_lossy();
                match remaining.strip_prefix(cwd_str.as_ref()) {
                    Some(rest) => remaining = rest,
                    None => return Ok(false),
                }
            }
            InlineSegment::EnvVar(key) => match std::env::var(key) {
                Ok(val) => match remaining.strip_prefix(val.as_str()) {
                    Some(rest) => remaining = rest,
                    None => return Ok(false),
                },
                Err(_) => return Err(format!("env var '{key}' is not set")),
            },
            InlineSegment::RestOfLine => return Ok(true),
        }
    }

    // All segments consumed — actual_line must be fully consumed too
    Ok(remaining.is_empty())
}

fn format_segments(segments: &[InlineSegment]) -> String {
    segments
        .iter()
        .map(|s| match s {
            InlineSegment::Literal(s) => s.clone(),
            InlineSegment::RestOfLine => "[[..]]".to_string(),
            InlineSegment::Cwd => "[[CWD]]".to_string(),
            InlineSegment::EnvVar(k) => format!("[[{k}]]"),
        })
        .collect()
}

fn pattern_line_desc(line: &PatternLine) -> String {
    match line {
        PatternLine::MultiLineWildcard => "[[...]]".to_string(),
        PatternLine::Inline(segments) => format_segments(segments),
    }
}

pub fn match_pattern(actual: &str, pattern: &Pattern, cwd: &Path) -> PatternMatchResult {
    let actual_lines: Vec<&str> = actual.lines().collect();
    let mut i = 0; // index into pattern.lines
    let mut j = 0; // index into actual_lines

    while i < pattern.lines.len() {
        match &pattern.lines[i] {
            PatternLine::MultiLineWildcard => {
                i += 1;
                if i >= pattern.lines.len() {
                    // [[...]] at end — consume all remaining actual lines
                    return PatternMatchResult {
                        matched: true,
                        failure: None,
                    };
                }
                // Scan ahead in actual_lines to find a line matching pattern.lines[i]
                let next_pattern = &pattern.lines[i];
                loop {
                    if j >= actual_lines.len() {
                        let desc = pattern_line_desc(next_pattern);
                        return PatternMatchResult {
                            matched: false,
                            failure: Some(format!("after [[...]], could not find: {desc}")),
                        };
                    }
                    if let PatternLine::Inline(segments) = next_pattern {
                        match line_matches(actual_lines[j], segments, cwd) {
                            Ok(true) => break,
                            Ok(false) => j += 1,
                            Err(e) => {
                                return PatternMatchResult {
                                    matched: false,
                                    failure: Some(e),
                                };
                            }
                        }
                    } else {
                        // Nested MultiLineWildcard — just stop scanning
                        break;
                    }
                }
                // Don't increment i — fall through to re-match pattern.lines[i] normally
            }
            PatternLine::Inline(segments) => {
                if j >= actual_lines.len() {
                    return PatternMatchResult {
                        matched: false,
                        failure: Some(format!(
                            "expected line {} not present in actual output",
                            i + 1
                        )),
                    };
                }
                match line_matches(actual_lines[j], segments, cwd) {
                    Ok(true) => {
                        i += 1;
                        j += 1;
                    }
                    Ok(false) => {
                        let pat_desc = format_segments(segments);
                        return PatternMatchResult {
                            matched: false,
                            failure: Some(format!(
                                "line {} mismatch: expected pattern '{}', actual '{}'",
                                i + 1,
                                pat_desc,
                                actual_lines[j]
                            )),
                        };
                    }
                    Err(e) => {
                        return PatternMatchResult {
                            matched: false,
                            failure: Some(e),
                        };
                    }
                }
            }
        }
    }

    // Check for extra actual lines
    if j < actual_lines.len() {
        let n = actual_lines.len() - j;
        return PatternMatchResult {
            matched: false,
            failure: Some(format!("actual output has {n} extra line(s)")),
        };
    }

    PatternMatchResult {
        matched: true,
        failure: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn cwd() -> PathBuf {
        PathBuf::from("/tmp/testdir")
    }

    // ── has_pattern_codes ───────────────────────────────────────────────────

    #[test]
    fn test_has_pattern_codes_none() {
        assert!(!has_pattern_codes("hello world\nno codes here"));
    }

    #[test]
    fn test_has_pattern_codes_single_bracket_not_a_code() {
        // Old syntax is no longer recognised
        assert!(!has_pattern_codes("hello [..]"));
        assert!(!has_pattern_codes("[...]"));
        assert!(!has_pattern_codes("[CWD]"));
        assert!(!has_pattern_codes("[FOO]"));
    }

    #[test]
    fn test_has_pattern_codes_rest_of_line() {
        assert!(has_pattern_codes("hello [[..]]"));
    }

    #[test]
    fn test_has_pattern_codes_multi_line() {
        assert!(has_pattern_codes("[[...]]"));
    }

    #[test]
    fn test_has_pattern_codes_cwd() {
        assert!(has_pattern_codes("path: [[CWD]]/file"));
    }

    #[test]
    fn test_has_pattern_codes_env_var() {
        assert!(has_pattern_codes("[[FOO]] bar"));
    }

    #[test]
    fn test_has_pattern_codes_unknown_double_bracket_not_a_code() {
        // [[foo]] is lowercase — not a valid pattern code
        assert!(!has_pattern_codes("[[foo]] bar"));
        // [[...inner...]] with mixed chars — not valid
        assert!(!has_pattern_codes("[[FOO bar]]"));
    }

    // ── parse_pattern ───────────────────────────────────────────────────────

    #[test]
    fn test_parse_no_codes() {
        let p = parse_pattern("hello world");
        assert_eq!(p.lines.len(), 1);
        let PatternLine::Inline(segs) = &p.lines[0] else {
            panic!()
        };
        assert_eq!(segs.len(), 1);
        let InlineSegment::Literal(s) = &segs[0] else {
            panic!()
        };
        assert_eq!(s, "hello world");
    }

    #[test]
    fn test_parse_multi_line_wildcard() {
        let p = parse_pattern("[[...]]");
        assert_eq!(p.lines.len(), 1);
        assert!(matches!(p.lines[0], PatternLine::MultiLineWildcard));
    }

    #[test]
    fn test_parse_old_multi_line_wildcard_is_literal() {
        // "[...]" is no longer the wildcard token — treated as a literal line
        let p = parse_pattern("[...]");
        assert_eq!(p.lines.len(), 1);
        let PatternLine::Inline(segs) = &p.lines[0] else {
            panic!()
        };
        assert_eq!(segs.len(), 1);
        let InlineSegment::Literal(s) = &segs[0] else {
            panic!()
        };
        assert_eq!(s, "[...]");
    }

    #[test]
    fn test_parse_rest_of_line() {
        let p = parse_pattern("prefix [[..]]");
        let PatternLine::Inline(segs) = &p.lines[0] else {
            panic!()
        };
        assert_eq!(segs.len(), 2);
        let InlineSegment::Literal(s) = &segs[0] else {
            panic!()
        };
        assert_eq!(s, "prefix ");
        assert!(matches!(segs[1], InlineSegment::RestOfLine));
    }

    #[test]
    fn test_parse_cwd_inline() {
        let p = parse_pattern("path: [[CWD]]/file");
        let PatternLine::Inline(segs) = &p.lines[0] else {
            panic!()
        };
        assert_eq!(segs.len(), 3);
        let InlineSegment::Literal(s) = &segs[0] else {
            panic!()
        };
        assert_eq!(s, "path: ");
        assert!(matches!(segs[1], InlineSegment::Cwd));
        let InlineSegment::Literal(s) = &segs[2] else {
            panic!()
        };
        assert_eq!(s, "/file");
    }

    #[test]
    fn test_parse_env_var() {
        let p = parse_pattern("[[HOME]]/work");
        let PatternLine::Inline(segs) = &p.lines[0] else {
            panic!()
        };
        assert_eq!(segs.len(), 2);
        let InlineSegment::EnvVar(k) = &segs[0] else {
            panic!()
        };
        assert_eq!(k, "HOME");
        let InlineSegment::Literal(s) = &segs[1] else {
            panic!()
        };
        assert_eq!(s, "/work");
    }

    #[test]
    fn test_parse_unknown_double_bracket() {
        // [[foo]] is lowercase — treated as literal
        let p = parse_pattern("[[foo]] bar");
        let PatternLine::Inline(segs) = &p.lines[0] else {
            panic!()
        };
        assert_eq!(segs.len(), 1);
        let InlineSegment::Literal(s) = &segs[0] else {
            panic!()
        };
        assert_eq!(s, "[[foo]] bar");
    }

    #[test]
    fn test_parse_single_bracket_is_literal() {
        // Single-bracket forms are always literal text now
        let p = parse_pattern("[CWD] [FOO] [..]");
        let PatternLine::Inline(segs) = &p.lines[0] else {
            panic!()
        };
        assert_eq!(segs.len(), 1);
        let InlineSegment::Literal(s) = &segs[0] else {
            panic!()
        };
        assert_eq!(s, "[CWD] [FOO] [..]");
    }

    #[test]
    fn test_parse_dotdotdot_inline_is_literal() {
        // [[...]] on its own line is MultiLineWildcard, but inline it is literal
        let p = parse_pattern("prefix [[...]] suffix");
        let PatternLine::Inline(segs) = &p.lines[0] else {
            panic!()
        };
        assert_eq!(segs.len(), 1);
        let InlineSegment::Literal(s) = &segs[0] else {
            panic!()
        };
        assert_eq!(s, "prefix [[...]] suffix");
    }

    // ── match_pattern ───────────────────────────────────────────────────────

    #[test]
    fn test_match_exact_no_codes() {
        let p = parse_pattern("hello\nworld");
        let r = match_pattern("hello\nworld", &p, &cwd());
        assert!(r.matched);
    }

    #[test]
    fn test_match_exact_mismatch() {
        let p = parse_pattern("hello\nworld");
        let r = match_pattern("hello\nearth", &p, &cwd());
        assert!(!r.matched);
    }

    #[test]
    fn test_match_rest_of_line_match() {
        let p = parse_pattern("hello [[..]]");
        let r = match_pattern("hello world and more", &p, &cwd());
        assert!(r.matched);
    }

    #[test]
    fn test_match_rest_of_line_prefix_mismatch() {
        let p = parse_pattern("hello [[..]]");
        let r = match_pattern("goodbye world", &p, &cwd());
        assert!(!r.matched);
    }

    #[test]
    fn test_match_multi_line_wildcard_skips() {
        let p = parse_pattern("first\n[[...]]\nlast");
        let r = match_pattern("first\nmiddle1\nmiddle2\nlast", &p, &cwd());
        assert!(r.matched);
    }

    #[test]
    fn test_match_multi_line_wildcard_at_end() {
        let p = parse_pattern("start\n[[...]]");
        let r = match_pattern("start\nextra1\nextra2", &p, &cwd());
        assert!(r.matched);
    }

    #[test]
    fn test_match_multi_line_wildcard_not_found() {
        let p = parse_pattern("first\n[[...]]\nmissing");
        let r = match_pattern("first\nother\nlines", &p, &cwd());
        assert!(!r.matched);
        let msg = r.failure.unwrap();
        assert!(msg.contains("after [[...]]"), "unexpected message: {msg}");
    }

    #[test]
    fn test_match_cwd() {
        let c = PathBuf::from("/my/workdir");
        let p = parse_pattern("[[CWD]]");
        let r = match_pattern("/my/workdir", &p, &c);
        assert!(r.matched);
    }

    #[test]
    fn test_match_env_var_present() {
        // SAFETY: single-threaded test
        unsafe { std::env::set_var("_SPEC_TEST_VAR", "testvalue") };
        let p = parse_pattern("[[_SPEC_TEST_VAR]]");
        let r = match_pattern("testvalue", &p, &cwd());
        assert!(r.matched);
    }

    #[test]
    fn test_match_env_var_missing() {
        // SAFETY: single-threaded test
        unsafe { std::env::remove_var("_SPEC_MISSING_VAR") };
        let p = parse_pattern("[[_SPEC_MISSING_VAR]]");
        let r = match_pattern("anything", &p, &cwd());
        assert!(!r.matched);
        let msg = r.failure.unwrap();
        assert!(
            msg.contains("_SPEC_MISSING_VAR"),
            "unexpected message: {msg}"
        );
    }

    #[test]
    fn test_match_extra_actual_lines() {
        let p = parse_pattern("line1");
        let r = match_pattern("line1\nextra", &p, &cwd());
        assert!(!r.matched);
        let msg = r.failure.unwrap();
        assert!(msg.contains("extra line"), "unexpected message: {msg}");
    }

    #[test]
    fn test_match_extra_expected_lines() {
        let p = parse_pattern("line1\nline2");
        let r = match_pattern("line1", &p, &cwd());
        assert!(!r.matched);
        let msg = r.failure.unwrap();
        assert!(msg.contains("not present"), "unexpected message: {msg}");
    }

    #[test]
    fn test_match_old_syntax_is_literal_not_a_wildcard() {
        // Old single-bracket syntax no longer matches — treated as literal text.
        // "[..]" must appear literally in the actual output to match.
        let p = parse_pattern("hello [..]");
        let r = match_pattern("hello world", &p, &cwd());
        assert!(!r.matched, "old [..] syntax should not act as a wildcard");

        let r2 = match_pattern("hello [..]", &p, &cwd());
        assert!(r2.matched, "old [..] syntax matches as literal text");
    }
}
