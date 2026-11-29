// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
// @spec(ADR-072)
// @spec(ADR-073)
//! Canonical deterministic `gift fmt` formatter for Gift v1 source code.
//!
//! Guarantees:
//!
//!   Pure `std` only (zero external crates)
//!
//!   `#![forbid(unsafe_code)]`-clean
//!
//!   Strictly deterministic (`BTreeMap`, zero `HashMap`/`HashSet`)
//!
//!   Preserves `//` line comments and `///` doc comments via [`TriviaMap`]
//!
//!   Rejects `@` attribute syntax outside strings and comments (`E-SYN-NO-AT-ATTR`)
//!
//!   Strictly idempotent: `format(format(x)) == format(x)`

use std::collections::BTreeMap;
use std::fmt;

/// Canonical error code for forbidden `@` attribute syntax in Gift v1.
pub const ERR_SYN_NO_AT_ATTR: &str = "E-SYN-NO-AT-ATTR";

/// Classification of preserved non-code trivia items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TriviaKind {
    /// Standard single-line comment (`// ...`).
    LineComment,
    /// Documentation comment (`/// ...`).
    DocComment,
    /// Empty or whitespace-only line.
    BlankLine,
}

/// A single trivia item recorded at its 1-based source line number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriviaEntry {
    pub line: usize,
    pub kind: TriviaKind,
    pub text: String,
}

/// Deterministic sidecar map of source trivia keyed by 1-based line number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TriviaMap {
    entries: BTreeMap<usize, Vec<TriviaEntry>>,
}

impl TriviaMap {
    /// Creates an empty [`TriviaMap`].
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Inserts a trivia entry at its recorded 1-based line number.
    pub fn insert(&mut self, entry: TriviaEntry) {
        self.entries.entry(entry.line).or_default().push(entry);
    }

    /// Returns all trivia entries recorded on a specific 1-based line.
    pub fn get_line(&self, line: usize) -> &[TriviaEntry] {
        match self.entries.get(&line) {
            Some(list) => list.as_slice(),
            None => &[],
        }
    }

    /// Returns the total number of trivia entries recorded across all lines.
    pub fn total_count(&self) -> usize {
        self.entries.values().map(Vec::len).sum()
    }

    /// Returns `true` if no trivia entries have been recorded.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns an iterator over all trivia entries in ascending line order.
    pub fn iter(&self) -> impl Iterator<Item = &TriviaEntry> {
        self.entries.values().flat_map(|list| list.iter())
    }

    /// Returns the underlying deterministic map keyed by 1-based line number.
    pub fn entries_by_line(&self) -> &BTreeMap<usize, Vec<TriviaEntry>> {
        &self.entries
    }
}

/// Configuration for the canonical `gift fmt` formatter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatConfig {
    /// Number of ASCII spaces per brace indentation level.
    pub indent_width: usize,
    /// Whether to sort contiguous `use ...;` lines alphabetically.
    pub sort_imports: bool,
    /// Maximum number of consecutive blank lines allowed between non-blank lines.
    pub max_blank_lines: usize,
}

impl Default for FormatConfig {
    fn default() -> Self {
        Self {
            indent_width: 4,
            sort_imports: true,
            max_blank_lines: 1,
        }
    }
}

/// Deterministic error returned when formatting fails on invalid Gift v1 syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError {
    pub code: &'static str,
    pub message: String,
    pub line: usize,
    pub col: usize,
}

impl FormatError {
    /// Constructs an `E-SYN-NO-AT-ATTR` error at the given 1-based line and column.
    pub fn no_at_attr(line: usize, col: usize) -> Self {
        Self {
            code: ERR_SYN_NO_AT_ATTR,
            message: "forbidden '@' attribute syntax in Gift v1 source".to_string(),
            line,
            col,
        }
    }
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} (line {}, col {})",
            self.code, self.message, self.line, self.col
        )
    }
}

impl std::error::Error for FormatError {}

/// Result of running [`format_gift_source`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatOutput {
    /// Canonically formatted Gift v1 source text.
    pub formatted: String,
    /// `true` if `formatted` differs from the input `src`.
    pub changed: bool,
    /// Total number of trivia entries recorded in the sidecar [`TriviaMap`].
    pub trivia_count: usize,
    /// Deterministic line-level diff entries when `changed` is `true`.
    pub diff_lines: Vec<String>,
}

/// Internal classification of each parsed source line.
#[derive(Debug, Clone)]
enum LineRecord {
    Blank,
    CommentOnly {
        line_no: usize,
    },
    Code {
        line_no: usize,
        code: String,
        has_trailing_comment: bool,
    },
}

/// Internal representation of a formatted line prior to import-block sorting.
#[derive(Debug, Clone)]
struct EmittedLine {
    text: String,
    is_use_stmt: bool,
    indent_depth: usize,
}

/// Extracts all line comments, doc comments, and blank lines into a [`TriviaMap`]
/// while rejecting any `@` token outside string/char literals and comments.
pub fn extract_trivia(src: &str) -> Result<TriviaMap, FormatError> {
    let (trivia_map, _) = scan_source_lines(src)?;
    Ok(trivia_map)
}

/// Formats Gift v1 source code canonically and deterministically.
pub fn format_gift_source(src: &str, cfg: &FormatConfig) -> Result<FormatOutput, FormatError> {
    let (trivia_map, records) = scan_source_lines(src)?;
    let trivia_count = trivia_map.total_count();

    let mut emitted: Vec<EmittedLine> = Vec::with_capacity(records.len());
    let mut indent_depth: usize = 0;
    let mut consecutive_blanks: usize = 0;

    for record in records {
        match record {
            LineRecord::Blank => {
                // Skip leading blank lines before any non-blank content.
                if emitted.is_empty() {
                    continue;
                }
                if consecutive_blanks < cfg.max_blank_lines {
                    emitted.push(EmittedLine {
                        text: String::new(),
                        is_use_stmt: false,
                        indent_depth,
                    });
                    consecutive_blanks += 1;
                }
            }
            LineRecord::CommentOnly { line_no } => {
                consecutive_blanks = 0;
                if let Some(comment_text) = find_comment_text(&trivia_map, line_no) {
                    let indent = " ".repeat(indent_depth * cfg.indent_width);
                    emitted.push(EmittedLine {
                        text: format!("{indent}{comment_text}"),
                        is_use_stmt: false,
                        indent_depth,
                    });
                }
            }
            LineRecord::Code {
                line_no,
                code,
                has_trailing_comment,
            } => {
                consecutive_blanks = 0;
                let normalized_code = normalize_code_spacing(&code);
                let (leading_closes, total_opens, total_closes) =
                    count_braces_outside_literals(&normalized_code);

                let line_depth = indent_depth.saturating_sub(leading_closes);
                let indent = " ".repeat(line_depth * cfg.indent_width);

                let text = if has_trailing_comment {
                    if let Some(comment_text) = find_comment_text(&trivia_map, line_no) {
                        format!("{indent}{normalized_code} {comment_text}")
                    } else {
                        format!("{indent}{normalized_code}")
                    }
                } else {
                    format!("{indent}{normalized_code}")
                };

                let is_use_stmt = is_use_statement(&normalized_code);

                emitted.push(EmittedLine {
                    text,
                    is_use_stmt,
                    indent_depth: line_depth,
                });

                indent_depth = (indent_depth + total_opens).saturating_sub(total_closes);
            }
        }
    }

    // Trim trailing blank lines.
    while emitted.last().is_some_and(|line| line.text.is_empty()) {
        emitted.pop();
    }

    // Sort contiguous `use ...;` runs alphabetically at matching indentation depth.
    if cfg.sort_imports {
        sort_contiguous_use_blocks(&mut emitted);
    }

    let formatted = if emitted.is_empty() {
        String::new()
    } else {
        let mut out = String::new();
        for line in &emitted {
            out.push_str(&line.text);
            out.push('\n');
        }
        out
    };

    let changed = formatted != src;
    let diff_lines = if changed {
        compute_diff_lines(src, &formatted)
    } else {
        Vec::new()
    };

    Ok(FormatOutput {
        formatted,
        changed,
        trivia_count,
        diff_lines,
    })
}

/// Checks whether `src` is already canonically formatted under [`FormatConfig::default`].
pub fn check_formatted(src: &str) -> Result<bool, FormatError> {
    let output = format_gift_source(src, &FormatConfig::default())?;
    Ok(!output.changed)
}

/// Scans source lines, rejects `@` outside strings/comments, and populates [`TriviaMap`].
fn scan_source_lines(src: &str) -> Result<(TriviaMap, Vec<LineRecord>), FormatError> {
    let mut trivia_map = TriviaMap::new();
    let mut records = Vec::new();

    for (idx, raw_line) in src.split('\n').enumerate() {
        let line_no = idx + 1;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);

        if line.trim().is_empty() {
            trivia_map.insert(TriviaEntry {
                line: line_no,
                kind: TriviaKind::BlankLine,
                text: String::new(),
            });
            records.push(LineRecord::Blank);
            continue;
        }

        let (code_slice, comment_slice) = split_code_and_comment(line, line_no)?;
        let trimmed_code = code_slice.trim();

        if let Some(comment) = comment_slice {
            let trimmed_comment = comment.trim_end();
            let kind = if trimmed_comment.starts_with("///") {
                TriviaKind::DocComment
            } else {
                TriviaKind::LineComment
            };
            trivia_map.insert(TriviaEntry {
                line: line_no,
                kind,
                text: trimmed_comment.to_string(),
            });

            if trimmed_code.is_empty() {
                records.push(LineRecord::CommentOnly { line_no });
            } else {
                records.push(LineRecord::Code {
                    line_no,
                    code: trimmed_code.to_string(),
                    has_trailing_comment: true,
                });
            }
        } else {
            records.push(LineRecord::Code {
                line_no,
                code: trimmed_code.to_string(),
                has_trailing_comment: false,
            });
        }
    }

    Ok((trivia_map, records))
}

/// Splits a single line into `(code_part, Option<comment_part>)` while enforcing
/// `E-SYN-NO-AT-ATTR` outside string/char literals and comments.
fn split_code_and_comment(line: &str, line_no: usize) -> Result<(&str, Option<&str>), FormatError> {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let (byte_idx, ch) = chars[i];

        if ch == '"' {
            // Skip string literal with backslash escapes.
            i += 1;
            while i < len {
                let (_, sc) = chars[i];
                if sc == '\\' {
                    i += 2;
                    continue;
                }
                if sc == '"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        if ch == '\'' {
            // Skip char literal (`'x'` or `'\x'`), leaving non-char apostrophes untouched.
            if let Some(advance) = char_literal_len(&chars, i) {
                i += advance;
                continue;
            }
        }

        if ch == '/' && i + 1 < len && chars[i + 1].1 == '/' {
            return Ok((&line[..byte_idx], Some(&line[byte_idx..])));
        }

        if ch == '@' {
            return Err(FormatError::no_at_attr(line_no, i + 1));
        }

        i += 1;
    }

    Ok((line, None))
}

/// Returns the character count of a char literal starting at `chars[start] == '\''`,
/// or `None` if it is not a closed char literal.
fn char_literal_len(chars: &[(usize, char)], start: usize) -> Option<usize> {
    let len = chars.len();
    if start + 2 < len
        && chars[start + 1].1 != '\\'
        && chars[start + 1].1 != '\''
        && chars[start + 2].1 == '\''
    {
        return Some(3);
    }
    if start + 3 < len && chars[start + 1].1 == '\\' && chars[start + 3].1 == '\'' {
        return Some(4);
    }
    None
}

/// Retrieves the comment text for a 1-based line number from the sidecar [`TriviaMap`].
fn find_comment_text(trivia_map: &TriviaMap, line_no: usize) -> Option<&str> {
    trivia_map
        .get_line(line_no)
        .iter()
        .find_map(|entry| match entry.kind {
            TriviaKind::LineComment | TriviaKind::DocComment => Some(entry.text.as_str()),
            TriviaKind::BlankLine => None,
        })
}

/// Normalizes horizontal whitespace and operator spacing on a code-only line segment.
///
/// Operators normalized:
///
///   Binary/arrow/pipe operators (`==`, `!=`, `<=`, `>=`, `->`, `|>`, `=>`,
///   `+=`, `-=`, `*=`, `/=`, `%=`, `=`): single space on both sides (no trailing space at EOL).
///
///   Colon (`:`): no space before, single space after (while preserving `::` without spaces).
///
///   Inclusive range (`..=`): preserved intact without splitting `=`.
///
///   String and char literals: preserved verbatim.
fn normalize_code_spacing(code: &str) -> String {
    let chars: Vec<char> = code.trim().chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(code.len() + 8);
    let mut i = 0;

    while i < len {
        let ch = chars[i];

        // Preserve string literals verbatim.
        if ch == '"' {
            out.push(ch);
            i += 1;
            while i < len {
                let sc = chars[i];
                out.push(sc);
                if sc == '\\' && i + 1 < len {
                    i += 1;
                    out.push(chars[i]);
                    i += 1;
                    continue;
                }
                i += 1;
                if sc == '"' {
                    break;
                }
            }
            continue;
        }

        // Preserve char literals verbatim.
        if ch == '\''
            && let Some(advance) = char_literal_len_plain(&chars, i)
        {
            for &cc in &chars[i..i + advance] {
                out.push(cc);
            }
            i += advance;
            continue;
        }

        // Collapse horizontal whitespace to a single ASCII space.
        if ch == ' ' || ch == '\t' {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            i += 1;
            continue;
        }

        // Preserve inclusive range `..=` intact without splitting `=`.
        if ch == '.' && i + 2 < len && chars[i + 1] == '.' && chars[i + 2] == '=' {
            out.push_str("..=");
            i += 3;
            continue;
        }

        // Preserve path separator `::` without spaces around it.
        if ch == ':' && i + 1 < len && chars[i + 1] == ':' {
            trim_trailing_spaces(&mut out);
            out.push_str("::");
            i += 2;
            i = skip_horizontal_ws(&chars, i);
            continue;
        }

        // Normalize 2-character spaced operators.
        if i + 1 < len {
            let next = chars[i + 1];
            let is_two_char_spaced = matches!(
                (ch, next),
                ('=', '=')
                    | ('!', '=')
                    | ('<', '=')
                    | ('>', '=')
                    | ('-', '>')
                    | ('|', '>')
                    | ('=', '>')
                    | ('+', '=')
                    | ('-', '=')
                    | ('*', '=')
                    | ('/', '=')
                    | ('%', '=')
            );
            if is_two_char_spaced {
                trim_trailing_spaces(&mut out);
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push(ch);
                out.push(next);
                i = skip_horizontal_ws(&chars, i + 2);
                if i < len {
                    out.push(' ');
                }
                continue;
            }
        }

        // Normalize standalone `=` with single space on both sides.
        if ch == '=' {
            trim_trailing_spaces(&mut out);
            if !out.is_empty() {
                out.push(' ');
            }
            out.push('=');
            i = skip_horizontal_ws(&chars, i + 1);
            if i < len {
                out.push(' ');
            }
            continue;
        }

        // Normalize standalone `:` with no space before and single space after.
        if ch == ':' {
            trim_trailing_spaces(&mut out);
            out.push(':');
            i = skip_horizontal_ws(&chars, i + 1);
            if i < len {
                out.push(' ');
            }
            continue;
        }

        out.push(ch);
        i += 1;
    }

    trim_trailing_spaces(&mut out);
    out
}

/// Plain-slice version of [`char_literal_len`] for `normalize_code_spacing`.
fn char_literal_len_plain(chars: &[char], start: usize) -> Option<usize> {
    let len = chars.len();
    if start + 2 < len
        && chars[start + 1] != '\\'
        && chars[start + 1] != '\''
        && chars[start + 2] == '\''
    {
        return Some(3);
    }
    if start + 3 < len && chars[start + 1] == '\\' && chars[start + 3] == '\'' {
        return Some(4);
    }
    None
}

/// Removes trailing ASCII spaces from `buf`.
fn trim_trailing_spaces(buf: &mut String) {
    while buf.ends_with(' ') {
        buf.pop();
    }
}

/// Advances index past horizontal whitespace (`' '` and `'\t'`).
fn skip_horizontal_ws(chars: &[char], mut idx: usize) -> usize {
    while idx < chars.len() && (chars[idx] == ' ' || chars[idx] == '\t') {
        idx += 1;
    }
    idx
}

/// Counts `(leading_closing_braces, total_open_braces, total_close_braces)`
/// outside string and char literals on a code-only line.
fn count_braces_outside_literals(code: &str) -> (usize, usize, usize) {
    let chars: Vec<char> = code.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut in_prefix = true;
    let mut leading_closes = 0;
    let mut total_opens = 0;
    let mut total_closes = 0;

    while i < len {
        let ch = chars[i];

        if ch == '"' {
            in_prefix = false;
            i += 1;
            while i < len {
                let sc = chars[i];
                if sc == '\\' {
                    i += 2;
                    continue;
                }
                i += 1;
                if sc == '"' {
                    break;
                }
            }
            continue;
        }

        if ch == '\''
            && let Some(advance) = char_literal_len_plain(&chars, i)
        {
            in_prefix = false;
            i += advance;
            continue;
        }

        match ch {
            '{' => {
                in_prefix = false;
                total_opens += 1;
            }
            '}' => {
                total_closes += 1;
                if in_prefix {
                    leading_closes += 1;
                }
            }
            ' ' | '\t' => {}
            _ => {
                in_prefix = false;
            }
        }

        i += 1;
    }

    (leading_closes, total_opens, total_closes)
}

/// Returns `true` if a normalized code line is a `use ...;` import statement.
fn is_use_statement(normalized_code: &str) -> bool {
    normalized_code.starts_with("use ") && normalized_code.ends_with(';')
}

/// Sorts contiguous runs of `use ...;` lines alphabetically at identical indentation depth.
fn sort_contiguous_use_blocks(lines: &mut [EmittedLine]) {
    let len = lines.len();
    let mut i = 0;

    while i < len {
        if !lines[i].is_use_stmt {
            i += 1;
            continue;
        }

        let depth = lines[i].indent_depth;
        let start = i;
        while i < len && lines[i].is_use_stmt && lines[i].indent_depth == depth {
            i += 1;
        }

        if i - start > 1 {
            lines[start..i].sort_by(|a, b| a.text.cmp(&b.text));
        }
    }
}

/// Computes deterministic line-level diff entries between original and formatted text.
fn compute_diff_lines(original: &str, formatted: &str) -> Vec<String> {
    let orig_lines: Vec<&str> = original.lines().collect();
    let fmt_lines: Vec<&str> = formatted.lines().collect();
    let max_len = orig_lines.len().max(fmt_lines.len());
    let mut diff = Vec::new();

    for idx in 0..max_len {
        let old = orig_lines.get(idx).copied();
        let new = fmt_lines.get(idx).copied();
        if old != new {
            if let Some(old_line) = old {
                diff.push(format!("-{}: {}", idx + 1, old_line));
            }
            if let Some(new_line) = new {
                diff.push(format!("+{}: {}", idx + 1, new_line));
            }
        }
    }

    if diff.is_empty() && original != formatted {
        diff.push("+EOF: normalized trailing newline or line endings".to_string());
    }

    diff
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_values() {
        let cfg = FormatConfig::default();
        assert_eq!(cfg.indent_width, 4);
        assert!(cfg.sort_imports);
        assert_eq!(cfg.max_blank_lines, 1);
    }

    #[test]
    fn test_indentation_by_brace_depth() {
        let src = "\
fn transfer(a:Int, b:Int)->Int {
if a>=b {
let diff=a-b;
return diff;
} else {
return 0;
}
}
";
        let out = format_gift_source(src, &FormatConfig::default()).expect("format should succeed");
        let expected = "\
fn transfer(a: Int, b: Int) -> Int {
    if a >= b {
        let diff = a-b;
        return diff;
    } else {
        return 0;
    }
}
";
        assert_eq!(out.formatted, expected);
        assert!(out.changed);
        assert!(!out.diff_lines.is_empty());
    }

    #[test]
    fn test_import_sorting_contiguous_blocks() {
        let src = "\
use std.vault;
use std.decimal;
use std.collections;

// Separate import group
use std.time;
use std.auth;
";
        let out = format_gift_source(src, &FormatConfig::default()).expect("format should succeed");
        let expected = "\
use std.collections;
use std.decimal;
use std.vault;

// Separate import group
use std.auth;
use std.time;
";
        assert_eq!(out.formatted, expected);
        assert!(out.changed);
    }

    #[test]
    fn test_import_sorting_disabled() {
        let src = "use std.zeta;\nuse std.alpha;\n";
        let cfg = FormatConfig {
            indent_width: 4,
            sort_imports: false,
            max_blank_lines: 1,
        };
        let out = format_gift_source(src, &cfg).expect("format should succeed");
        assert_eq!(out.formatted, src);
        assert!(!out.changed);
    }

    #[test]
    fn test_comment_preservation_via_trivia_map() {
        let src = "\
/// Transfers funds between accounts.
fn move_funds(src:Int, dst:Int)->Int {
// Validate non-negative balance
let ok=src!=dst; // distinct accounts
return src;
}
";
        let trivia = extract_trivia(src).expect("trivia extraction should succeed");
        assert_eq!(trivia.get_line(1)[0].kind, TriviaKind::DocComment);
        assert_eq!(trivia.get_line(3)[0].kind, TriviaKind::LineComment);
        assert_eq!(trivia.get_line(4)[0].kind, TriviaKind::LineComment);

        let out = format_gift_source(src, &FormatConfig::default()).expect("format should succeed");
        let expected = "\
/// Transfers funds between accounts.
fn move_funds(src: Int, dst: Int) -> Int {
    // Validate non-negative balance
    let ok = src != dst; // distinct accounts
    return src;
}
";
        assert_eq!(out.formatted, expected);
        assert_eq!(out.trivia_count, trivia.total_count());
    }

    #[test]
    fn test_operator_spacing_and_string_protection() {
        let src = "\
fn pipe_demo(x:Int)->Int {
let label:Str=\"a=b->c|>d==e!=f<=g>=h:i @allowed\";
let res=x|>step1|>step2;
if res==10 && res!=0 && res<=20 && res>=5 {
return res;
}
return 0;
}
";
        let out = format_gift_source(src, &FormatConfig::default()).expect("format should succeed");
        let expected = "\
fn pipe_demo(x: Int) -> Int {
    let label: Str = \"a=b->c|>d==e!=f<=g>=h:i @allowed\";
    let res = x |> step1 |> step2;
    if res == 10 && res != 0 && res <= 20 && res >= 5 {
        return res;
    }
    return 0;
}
";
        assert_eq!(out.formatted, expected);
    }

    #[test]
    fn test_rejects_at_attribute_outside_strings_and_comments() {
        let src = "@derive(Debug)\nfn main() {\n}\n";
        let err = format_gift_source(src, &FormatConfig::default())
            .expect_err("must reject @ attribute syntax");
        assert_eq!(err.code, ERR_SYN_NO_AT_ATTR);
        assert_eq!(err.line, 1);
        assert_eq!(err.col, 1);
        assert!(
            err.to_string()
                .contains(crate::diagnostic_catalog_ssot::ERR_E_SYN_NO_AT_ATTR)
        );
    }

    #[test]
    fn test_allows_at_inside_strings_and_comments() {
        let src = "\
// Email contact: ops@gift.dev
/// Doc mention: @pure is not syntax in comments
fn contact() -> Str {
    let email: Str = \"user@example.com\";
    return email;
}
";
        let out = format_gift_source(src, &FormatConfig::default())
            .expect("@ inside strings and comments must be allowed");
        assert!(!out.changed);
        assert!(check_formatted(src).expect("check_formatted should succeed"));
    }

    #[test]
    fn test_blank_line_collapsing_and_single_trailing_newline() {
        let src = "\n\nuse std.io;\n\n\n\nfn main() {\n    let x = 1;\n}\n\n\n";
        let out = format_gift_source(src, &FormatConfig::default()).expect("format should succeed");
        let expected = "use std.io;\n\nfn main() {\n    let x = 1;\n}\n";
        assert_eq!(out.formatted, expected);
        assert!(out.formatted.ends_with('\n'));
        assert!(!out.formatted.ends_with("\n\n"));
    }

    #[test]
    fn test_strict_idempotency_and_check_formatted() {
        let messy = "\
\n
use std.vault;
use std.audit;
use std.auth;



/// Vault withdrawal entrypoint.
fn withdraw(amount:Int, limit:Int)->Int {
// Check bounds
if amount<=limit && amount!=0 {
let next=amount|>apply_fee; // inline note
return next;
} else {
return 0;
}
}


";
        let cfg = FormatConfig::default();
        assert!(!check_formatted(messy).expect("check should not error"));

        let first = format_gift_source(messy, &cfg).expect("first pass should succeed");
        assert!(first.changed);

        let second =
            format_gift_source(&first.formatted, &cfg).expect("second pass should succeed");
        assert_eq!(first.formatted, second.formatted);
        assert!(!second.changed);
        assert!(second.diff_lines.is_empty());
        assert!(check_formatted(&first.formatted).expect("formatted output must pass check"));
    }
}

/// Verifies that P-1 canonically formatted Gift source contains no code-region `;`,
/// no `@` attribute syntax, and no `/*` block comments outside string/char literals
/// and `//` line comments (`ADR-072` / `ADR-073`).
pub fn verify_p1_canonical_format(formatted: &str) -> Result<(), String> {
    for (line_idx, raw_line) in formatted.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let bytes = line.as_bytes();
        let mut i = 0;
        let mut in_string = false;
        let mut escape = false;

        while i < bytes.len() {
            let b = bytes[i];
            if in_string {
                if escape {
                    escape = false;
                } else if b == b'\\' {
                    escape = true;
                } else if b == b'"' {
                    in_string = false;
                }
                i += 1;
                continue;
            }

            if b == b'"' {
                in_string = true;
                i += 1;
                continue;
            }

            if b == b'\'' {
                if i + 3 < bytes.len() && bytes[i + 1] == b'\\' && bytes[i + 3] == b'\'' {
                    i += 4;
                    continue;
                }
                if i + 2 < bytes.len()
                    && bytes[i + 1] != b'\\'
                    && bytes[i + 1] != b'\''
                    && bytes[i + 2] == b'\''
                {
                    i += 3;
                    continue;
                }
            }

            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                break;
            }

            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                return Err(format!(
                    "P-1 canonical format violation at line {}, col {}: forbidden block comment '/*' (ADR-072/ADR-073)",
                    line_no,
                    i + 1
                ));
            }

            if b == b'@' {
                return Err(format!(
                    "P-1 canonical format violation at line {}, col {}: forbidden '@' attribute syntax ({})",
                    line_no,
                    i + 1,
                    ERR_SYN_NO_AT_ATTR
                ));
            }

            if b == b';' {
                return Err(format!(
                    "P-1 canonical format violation at line {}, col {}: forbidden code-region ';' (ADR-072/ADR-073)",
                    line_no,
                    i + 1
                ));
            }

            i += 1;
        }
    }

    Ok(())
}

#[cfg(test)]
mod p1_canonical_format_tests {
    use super::*;

    #[test]
    fn test_verify_p1_canonical_format_accepts_clean_source() {
        let src = "\
/// P-1 canonical module doc with @mention, ; and /* inside doc comment
use std.io

// Line comment with ; @attr and /* block marker
fn transfer(src: Int, dst: Int) -> Int {
    let msg: Str = \"semi; at@ block/* \\\"escaped\\\"\"
    let semi_ch = ';'
    let at_ch = '@'
    return src
}
";
        assert!(verify_p1_canonical_format(src).is_ok());
    }

    #[test]
    fn test_verify_p1_canonical_format_rejects_code_semicolon() {
        let src = "fn main() {
    let x = 1;
}
";
        let err = verify_p1_canonical_format(src).expect_err("must reject code-region semicolon");
        assert!(err.contains("line 2"));
        assert!(err.contains("';'"));
    }

    #[test]
    fn test_verify_p1_canonical_format_rejects_at_attribute() {
        let src = "@derive(Debug)
fn main() {
}
";
        let err = verify_p1_canonical_format(src).expect_err("must reject '@' attribute");
        assert!(err.contains("line 1"));
        assert!(err.contains(ERR_SYN_NO_AT_ATTR));
    }

    #[test]
    fn test_verify_p1_canonical_format_rejects_block_comment() {
        let src = "fn main() {
    /* forbidden block comment */
    return 0
}
";
        let err = verify_p1_canonical_format(src).expect_err("must reject '/*' block comment");
        assert!(err.contains("line 2"));
        assert!(err.contains("'/*'"));
    }
}
