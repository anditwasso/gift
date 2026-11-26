#![forbid(unsafe_code)]
// @spec(SPEC-M1)

//! **DEPRECATED / 遗留前端退役公告（ADR-072 / ADR-073）**：
//! 本模块属于遗留前端实现，已被基于 **P-1 22 关键字零重载规范** 的规范前端
//! `frontend::p1_canonical`（及 `v27_unified_*` 管线）替代；保留全部既有 `pub`
//! 符号仅用于源码级向后兼容与平滑迁移。新代码请统一迁移至 `frontend::p1_canonical`。
//!
//! Gift Ω Off-Side Layout Lexer (`GIFT-Ω-SPEC-02`).
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Single-pass deterministic O(N) preflight + lexing + off-side layout synthesis
//! - Rejects UTF-8 BOM (`E-LEX-UTF8-BOM`), NUL bytes (`E-LEX-NUL-BYTE`),
//!   bare CR (`E-LEX-BARE-CR`), all 12 Unicode Bidi control chars (`E-LEX-BIDI`),
//!   `@` outside strings/comments (`E-LEX-NO-AT`), tab indentation (`E-LEX-TAB-INDENT`),
//!   block comments (`E-LEX-NO-BLOCK-COMMENT`), checked arithmetic (`E-LEX-NO-CHECKED-OP`),
//!   day durations (`E-LEX-DURATION-NO-DAYS`), case stratification violations
//!   (`E-LEX-CASE-VIOLATION`), and banned legacy keywords with migration hints.
//! - Frozen 12 global keywords (`OmegaKeyword`).

use serde::{Deserialize, Serialize};
use std::fmt;

/// Canonical P-1 frontend module superseding this legacy frontend (`ADR-072`/`ADR-073`).
pub const LEGACY_FRONTEND_SUPERSEDED_BY: &str = "frontend::p1_canonical";

/// The exact frozen 12 global keywords of Gift Ω.
pub const FROZEN_OMEGA_KEYWORDS: [&str; 12] = [
    "always", "keep", "never", "when", "else", "match", "port", "bind", "unit", "decide", "true",
    "false",
];

/// Frozen 12 global keywords of Gift Ω.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum OmegaKeyword {
    Always,
    Keep,
    Never,
    When,
    Else,
    Match,
    Port,
    Bind,
    Unit,
    Decide,
    True,
    False,
}

impl OmegaKeyword {
    /// Recognizes one of the 12 frozen Gift Ω keywords.
    pub fn from_ident(s: &str) -> Option<Self> {
        match s {
            "always" => Some(Self::Always),
            "keep" => Some(Self::Keep),
            "never" => Some(Self::Never),
            "when" => Some(Self::When),
            "else" => Some(Self::Else),
            "match" => Some(Self::Match),
            "port" => Some(Self::Port),
            "bind" => Some(Self::Bind),
            "unit" => Some(Self::Unit),
            "decide" => Some(Self::Decide),
            "true" => Some(Self::True),
            "false" => Some(Self::False),
            _ => None,
        }
    }

    /// Returns the canonical lowercase spelling of this keyword.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Keep => "keep",
            Self::Never => "never",
            Self::When => "when",
            Self::Else => "else",
            Self::Match => "match",
            Self::Port => "port",
            Self::Bind => "bind",
            Self::Unit => "unit",
            Self::Decide => "decide",
            Self::True => "true",
            Self::False => "false",
        }
    }
}

/// Detects banned legacy noise keywords and returns `(error_code, migration_hint)`.
pub fn banned_legacy_keyword_hint(word: &str) -> Option<(&'static str, &'static str)> {
    match word {
        "let" => Some((
            "E-LEX-NO-BIND-KW",
            "remove `let`; bind directly with `x = expr`",
        )),
        "var" => Some((
            "E-LEX-NO-BIND-KW",
            "remove `var`; bind directly with `x = expr`",
        )),
        "mut" => Some((
            "E-LEX-NO-BIND-KW",
            "remove `mut`; SSA flow analysis tracks updates automatically",
        )),
        "fn" => Some((
            "E-LEX-NO-FN-KW",
            "remove `fn`; declare rules directly as `name(params) -> Ret:`",
        )),
        "type" => Some((
            "E-LEX-NO-TYPE-KW",
            "remove `type`; declare entities with `UpperIdent:` or aliases with `UpperIdent = Type`",
        )),
        "class" => Some((
            "E-LEX-NO-TYPE-KW",
            "replace `class` with an entity block `UpperIdent:`",
        )),
        "trait" => Some((
            "E-LEX-NO-TYPE-KW",
            "replace `trait` with a capability `port UpperIdent:`",
        )),
        "design" => Some((
            "E-LEX-NO-DESIGN-SPEC-KW",
            "remove `design`; declare entity state and laws inside `UpperIdent:`",
        )),
        "spec" => Some((
            "E-LEX-NO-DESIGN-SPEC-KW",
            "remove `spec`; place `always`/`keep`/`never` laws directly inside `UpperIdent:`",
        )),
        "effect" => Some(("E-LEX-NO-EFFECT-KW", "replace `effect` with `port`")),
        "handle" => Some(("E-LEX-NO-HANDLE-KW", "replace `handle` with `bind`")),
        "impl" => Some((
            "E-LEX-NO-IMPL-KW",
            "remove `impl`; place rules inside `UpperIdent:` or implement ports via `bind Port:`",
        )),
        "module" => Some((
            "E-LEX-NO-MODULE-KW",
            "remove `module`; namespaces are derived automatically from the directory tree",
        )),
        "use" => Some((
            "E-LEX-NO-MODULE-KW",
            "remove `use`; reference cross-module items directly via `UpperIdent.member`",
        )),
        "return" => Some((
            "E-LEX-NO-RETURN-KW",
            "remove `return`; blocks evaluate to their final expression",
        )),
        "async" => Some((
            "E-LEX-NO-ASYNC-KW",
            "remove `async`; async scheduling is managed transparently by `port` effects",
        )),
        "await" => Some((
            "E-LEX-NO-ASYNC-KW",
            "remove `await`; `port` calls suspend automatically without function coloring",
        )),
        "while" => Some((
            "E-LEX-NO-LOOP-KW",
            "replace unbounded `while` loop with a bounded pipeline `items |> fold(...)`",
        )),
        "loop" => Some((
            "E-LEX-NO-LOOP-KW",
            "replace unbounded `loop` with a bounded pipeline `items |> fold(...)`",
        )),
        "unsafe" => Some((
            "E-LEX-NO-UNSAFE-KW",
            "remove `unsafe`; isolate FFI/low-level boundaries behind an audited `port`",
        )),
        "null" => Some((
            "E-LEX-NO-NULL-KW",
            "replace `null` with `None` and optional types `T?` / `??`",
        )),
        "nil" => Some((
            "E-LEX-NO-NULL-KW",
            "replace `nil` with `None` and optional types `T?` / `??`",
        )),
        _ => None,
    }
}

/// Returns `true` if `ch` is one of the 12 forbidden Unicode Bidi control characters (UAX #9 `unicode-bidi::format_chars`).
pub const fn is_bidi_control(ch: char) -> bool {
    use unicode_bidi::format_chars;
    matches!(
        ch,
        format_chars::LRE
            | format_chars::RLE
            | format_chars::LRO
            | format_chars::RLO
            | format_chars::PDF
            | format_chars::LRI
            | format_chars::RLI
            | format_chars::FSI
            | format_chars::PDI
            | format_chars::LRM
            | format_chars::RLM
            | format_chars::ALM
    )
}

/// Token kinds emitted by the Gift Ω Off-Side Layout Lexer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OmegaTokKind {
    // Keywords & Identifiers
    Keyword(OmegaKeyword),
    UpperIdent(String),
    LowerIdent(String),
    Underscore,

    // Literals
    IntLit(i128),
    DecLit(String),
    StrLit(String),
    DurationLit(i64, String),

    // Off-side layout tokens
    Newline,
    Indent,
    Dedent,
    Eof,

    // Arithmetic & compound assignment operators
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    PlusEq,
    MinusEq,
    StarEq,

    // Comparison & logical operators
    EqEq,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    AmpAmp,
    PipePipe,
    Bang,

    // Punctuation & special operators
    Eq,
    Colon,
    Semicolon,
    Comma,
    Dot,
    DotDot,
    DotDotEq,
    Arrow,
    FatArrow,
    PipeGt,
    QuestionQuestion,
    Question,
    Pipe,

    // Delimiters
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
}

/// A lexed Gift Ω token with 1-based line/column and byte offsets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmegaToken {
    pub kind: OmegaTokKind,
    pub line: usize,
    pub col: usize,
    pub start: usize,
    pub end: usize,
}

/// Structured diagnostic returned by `lex_omega`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmegaLexError {
    pub code: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub fix_hint: String,
}

impl OmegaLexError {
    fn new(
        code: impl Into<String>,
        line: usize,
        col: usize,
        message: impl Into<String>,
        fix_hint: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            line,
            col,
            message: message.into(),
            fix_hint: fix_hint.into(),
        }
    }
}

impl fmt::Display for OmegaLexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} (line {}, col {}; hint: {})",
            self.code, self.message, self.line, self.col, self.fix_hint
        )
    }
}

impl std::error::Error for OmegaLexError {}

/// Stage 0 preflight: reject UTF-8 BOM, NUL bytes, bare `\r`, and all 12 Bidi control chars.
fn preflight_check(source: &str) -> Result<(), OmegaLexError> {
    if source.starts_with('\u{FEFF}') {
        return Err(OmegaLexError::new(
            "E-LEX-UTF8-BOM",
            1,
            1,
            "UTF-8 BOM (U+FEFF) is forbidden at the start of Gift Omega source",
            "remove the leading UTF-8 BOM bytes (EF BB BF)",
        ));
    }

    let mut line: usize = 1;
    let mut col: usize = 1;
    let mut chars = source.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\0' {
            return Err(OmegaLexError::new(
                "E-LEX-NUL-BYTE",
                line,
                col,
                "NUL byte (U+0000) is forbidden in Gift Omega source",
                "remove the NUL byte from the source file",
            ));
        }
        if ch == '\r' {
            if chars.peek() != Some(&'\n') {
                return Err(OmegaLexError::new(
                    "E-LEX-BARE-CR",
                    line,
                    col,
                    "bare carriage return (`\\r`) is forbidden",
                    "normalize line endings to LF (`\\n`)",
                ));
            }
            continue;
        }
        if is_bidi_control(ch) {
            return Err(OmegaLexError::new(
                "E-LEX-BIDI",
                line,
                col,
                format!(
                    "Unicode bidirectional control character U+{:04X} is forbidden (Trojan Source defense)",
                    ch as u32
                ),
                format!(
                    "remove U+{:04X} or escape it as `\\u{{{:04X}}}` inside a string literal",
                    ch as u32, ch as u32
                ),
            ));
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }

    Ok(())
}

/// Lexes Gift Ω source into a deterministic off-side layout token stream.
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn lex_omega(source: &str) -> Result<Vec<OmegaToken>, OmegaLexError> {
    preflight_check(source)?;

    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line: usize = 1;
    let mut col: usize = 1;

    let mut tokens: Vec<OmegaToken> = Vec::new();
    let mut indent_stack: Vec<usize> = vec![0];
    let mut delimiter_depth: usize = 0;
    let mut at_line_start: bool = true;
    let mut line_has_tokens: bool = false;

    while i < len {
        // Handle leading indentation on each physical line.
        if at_line_start {
            let mut indent: usize = 0;
            while i < len {
                match bytes[i] {
                    b' ' => {
                        indent += 1;
                        i += 1;
                        col += 1;
                    }
                    b'\t' => {
                        if delimiter_depth > 0 {
                            indent += 1;
                            i += 1;
                            col += 1;
                        } else {
                            return Err(OmegaLexError::new(
                                "E-LEX-TAB-INDENT",
                                line,
                                col,
                                "tab character (`\\t`) is forbidden in indentation",
                                "replace leading tabs with 2 spaces per indentation level",
                            ));
                        }
                    }
                    _ => break,
                }
            }

            // Skip blank lines.
            if i >= len {
                break;
            }
            if bytes[i] == b'\r' && i + 1 < len && bytes[i + 1] == b'\n' {
                i += 2;
                line += 1;
                col = 1;
                continue;
            }
            if bytes[i] == b'\n' {
                i += 1;
                line += 1;
                col = 1;
                continue;
            }

            // Skip comment-only lines without emitting Newline or changing indent_stack.
            if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                i += 2;
                col += 2;
                while i < len && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    let ch = source[i..].chars().next().unwrap_or('\n');
                    i += ch.len_utf8();
                    col += 1;
                }
                if i < len && bytes[i] == b'\r' && i + 1 < len && bytes[i + 1] == b'\n' {
                    i += 2;
                    line += 1;
                    col = 1;
                } else if i < len && bytes[i] == b'\n' {
                    i += 1;
                    line += 1;
                    col = 1;
                }
                continue;
            }

            at_line_start = false;

            // Off-side indentation settlement only outside (...), [...], {...}.
            if delimiter_depth == 0 {
                let top = *indent_stack.last().unwrap_or(&0);
                let is_continuation_op = (bytes[i] == b'|'
                    && i + 1 < len
                    && (bytes[i + 1] == b'>' || bytes[i + 1] == b'|'))
                    || (bytes[i] == b'&' && i + 1 < len && bytes[i + 1] == b'&');

                if is_continuation_op && indent > top {
                    // Explicit multi-line pipeline/logical continuation: drop pending Newline.
                    if matches!(tokens.last().map(|t| &t.kind), Some(OmegaTokKind::Newline)) {
                        tokens.pop();
                    }
                } else if indent > top {
                    indent_stack.push(indent);
                    tokens.push(OmegaToken {
                        kind: OmegaTokKind::Indent,
                        line,
                        col,
                        start: i,
                        end: i,
                    });
                } else if indent < top {
                    while let Some(&cur) = indent_stack.last() {
                        if cur > indent {
                            indent_stack.pop();
                            tokens.push(OmegaToken {
                                kind: OmegaTokKind::Dedent,
                                line,
                                col,
                                start: i,
                                end: i,
                            });
                        } else {
                            break;
                        }
                    }
                    let aligned = *indent_stack.last().unwrap_or(&0);
                    if aligned != indent {
                        return Err(OmegaLexError::new(
                            "E-LEX-BAD-DEDENT",
                            line,
                            col,
                            format!(
                                "inconsistent dedent to column {indent}; expected alignment with column {aligned}"
                            ),
                            format!("align this line to {aligned} leading spaces"),
                        ));
                    }
                }
            }
        }

        let ch = bytes[i];

        // Intra-line whitespace (spaces/tabs after line start).
        if ch == b' ' || ch == b'\t' {
            i += 1;
            col += 1;
            continue;
        }

        // Line endings (CRLF or LF).
        if (ch == b'\r' && i + 1 < len && bytes[i + 1] == b'\n') || ch == b'\n' {
            let nl_start = i;
            let nl_line = line;
            let nl_col = col;
            if ch == b'\r' {
                i += 2;
            } else {
                i += 1;
            }
            line += 1;
            col = 1;
            at_line_start = true;

            if delimiter_depth == 0 && line_has_tokens {
                tokens.push(OmegaToken {
                    kind: OmegaTokKind::Newline,
                    line: nl_line,
                    col: nl_col,
                    start: nl_start,
                    end: i,
                });
            }
            line_has_tokens = false;
            continue;
        }

        // Line comment: // ...
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            col += 2;
            while i < len && bytes[i] != b'\n' && bytes[i] != b'\r' {
                let c = source[i..].chars().next().unwrap_or('\n');
                i += c.len_utf8();
                col += 1;
            }
            continue;
        }

        // Forbidden block comment: /* ... */
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            return Err(OmegaLexError::new(
                "E-LEX-NO-BLOCK-COMMENT",
                line,
                col,
                "block comments (`/* ... */`) are forbidden in Gift Omega",
                "replace block comments with `//` line comments",
            ));
        }

        // Forbidden `@` attribute prefix anywhere outside strings and comments.
        if ch == b'@' {
            return Err(OmegaLexError::new(
                "E-LEX-NO-AT",
                line,
                col,
                "at-sign attributes (`@`) are forbidden in Gift Omega",
                "replace `@` attributes with `always`/`keep`/`never` laws or explicit `port` declarations",
            ));
        }

        let start = i;
        let start_line = line;
        let start_col = col;

        // String literal
        if ch == b'"' {
            i += 1;
            col += 1;
            let mut out = String::new();
            let mut closed = false;

            while i < len {
                let c = bytes[i];
                if c == b'"' {
                    i += 1;
                    col += 1;
                    closed = true;
                    break;
                }
                if c == b'\\' {
                    let esc_line = line;
                    let esc_col = col;
                    i += 1;
                    col += 1;
                    if i >= len {
                        break;
                    }
                    match bytes[i] {
                        b'"' => {
                            out.push('"');
                            i += 1;
                            col += 1;
                        }
                        b'\\' => {
                            out.push('\\');
                            i += 1;
                            col += 1;
                        }
                        b'n' => {
                            out.push('\n');
                            i += 1;
                            col += 1;
                        }
                        b'r' => {
                            out.push('\r');
                            i += 1;
                            col += 1;
                        }
                        b't' => {
                            out.push('\t');
                            i += 1;
                            col += 1;
                        }
                        b'{' => {
                            out.push('{');
                            i += 1;
                            col += 1;
                        }
                        b'}' => {
                            out.push('}');
                            i += 1;
                            col += 1;
                        }
                        b'u' => {
                            i += 1;
                            col += 1;
                            if i >= len || bytes[i] != b'{' {
                                return Err(OmegaLexError::new(
                                    "E-LEX-INVALID-ESCAPE",
                                    esc_line,
                                    esc_col,
                                    "expected `{` after `\\u` in Unicode escape",
                                    "use `\\u{XXXX}` with 1 to 6 hexadecimal digits",
                                ));
                            }
                            i += 1;
                            col += 1;
                            let hex_start = i;
                            while i < len && bytes[i] != b'}' {
                                if !bytes[i].is_ascii_hexdigit() {
                                    return Err(OmegaLexError::new(
                                        "E-LEX-INVALID-ESCAPE",
                                        esc_line,
                                        esc_col,
                                        "invalid hexadecimal digit in `\\u{...}` escape",
                                        "use only 0-9, a-f, A-F inside `\\u{...}`",
                                    ));
                                }
                                i += 1;
                                col += 1;
                            }
                            if i >= len || bytes[i] != b'}' {
                                return Err(OmegaLexError::new(
                                    "E-LEX-INVALID-ESCAPE",
                                    esc_line,
                                    esc_col,
                                    "unterminated `\\u{...}` escape sequence",
                                    "close the Unicode escape with `}`",
                                ));
                            }
                            let hex_str = &source[hex_start..i];
                            i += 1;
                            col += 1;
                            if hex_str.is_empty() || hex_str.len() > 6 {
                                return Err(OmegaLexError::new(
                                    "E-LEX-INVALID-ESCAPE",
                                    esc_line,
                                    esc_col,
                                    "Unicode escape `\\u{...}` must contain 1 to 6 hex digits",
                                    "provide a valid Unicode scalar value such as `\\u{00E9}`",
                                ));
                            }
                            let codepoint = u32::from_str_radix(hex_str, 16)
                                .ok()
                                .and_then(char::from_u32)
                                .ok_or_else(|| {
                                    OmegaLexError::new(
                                        "E-LEX-INVALID-ESCAPE",
                                        esc_line,
                                        esc_col,
                                        format!("`\\u{{{hex_str}}}` is not a valid Unicode scalar value"),
                                        "use a valid scalar value in 0x0000..=0x10FFFF (excluding surrogates)",
                                    )
                                })?;
                            out.push(codepoint);
                        }
                        other => {
                            return Err(OmegaLexError::new(
                                "E-LEX-INVALID-ESCAPE",
                                esc_line,
                                esc_col,
                                format!("invalid escape sequence `\\{}`", other as char),
                                "use one of `\\n`, `\\r`, `\\t`, `\\\\`, `\\\"`, `\\{`, `\\}`, or `\\u{XXXX}`",
                            ));
                        }
                    }
                    continue;
                }
                if c == b'\r' && i + 1 < len && bytes[i + 1] == b'\n' {
                    out.push('\n');
                    i += 2;
                    line += 1;
                    col = 1;
                } else if c == b'\n' {
                    out.push('\n');
                    i += 1;
                    line += 1;
                    col = 1;
                } else {
                    let Some(unicode_ch) = source[i..].chars().next() else {
                        break;
                    };
                    out.push(unicode_ch);
                    i += unicode_ch.len_utf8();
                    col += 1;
                }
            }

            if !closed {
                return Err(OmegaLexError::new(
                    "E-LEX-UNTERMINATED-STRING",
                    start_line,
                    start_col,
                    "unterminated string literal",
                    "close the string literal with a matching `\"`",
                ));
            }

            tokens.push(OmegaToken {
                kind: OmegaTokKind::StrLit(out),
                line: start_line,
                col: start_col,
                start,
                end: i,
            });
            line_has_tokens = true;
            continue;
        }

        // Numeric literal: IntLit, DecLit, or DurationLit
        if ch.is_ascii_digit() {
            let mut int_digits = String::new();
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                if bytes[i] != b'_' {
                    int_digits.push(bytes[i] as char);
                }
                i += 1;
                col += 1;
            }

            // Decimal literal: digits `.` digits (preserve `..` range and `.method()` calls).
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                col += 1;
                let mut frac_digits = String::new();
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    if bytes[i] != b'_' {
                        frac_digits.push(bytes[i] as char);
                    }
                    i += 1;
                    col += 1;
                }
                let dec_text = format!("{int_digits}.{frac_digits}");
                tokens.push(OmegaToken {
                    kind: OmegaTokKind::DecLit(dec_text),
                    line: start_line,
                    col: start_col,
                    start,
                    end: i,
                });
                line_has_tokens = true;
                continue;
            }

            // Duration literal: integer immediately followed by lowercase ASCII unit suffix.
            if i < len && bytes[i].is_ascii_lowercase() {
                let unit_start = i;
                while i < len && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                    col += 1;
                }
                let unit = &source[unit_start..i];
                if unit == "d" {
                    return Err(OmegaLexError::new(
                        "E-LEX-DURATION-NO-DAYS",
                        start_line,
                        start_col,
                        format!("day duration literal `{}` is forbidden", &source[start..i]),
                        "days are not a fixed SI duration; use explicit hours such as `24h`",
                    ));
                }
                if !matches!(unit, "ns" | "us" | "ms" | "s" | "m" | "h") {
                    return Err(OmegaLexError::new(
                        "E-LEX-INVALID-DURATION",
                        start_line,
                        start_col,
                        format!("unknown duration suffix `{unit}` in `{}`", &source[start..i]),
                        "use one of the SI duration units: `ns`, `us`, `ms`, `s`, `m`, or `h`",
                    ));
                }
                let val = int_digits.parse::<i64>().map_err(|_| {
                    OmegaLexError::new(
                        "E-LEX-INT-OVERFLOW",
                        start_line,
                        start_col,
                        format!("duration literal `{}` overflows i64", &source[start..i]),
                        "use a smaller duration magnitude or a larger SI unit",
                    )
                })?;
                tokens.push(OmegaToken {
                    kind: OmegaTokKind::DurationLit(val, unit.to_string()),
                    line: start_line,
                    col: start_col,
                    start,
                    end: i,
                });
                line_has_tokens = true;
                continue;
            }

            let val = int_digits.parse::<i128>().map_err(|_| {
                OmegaLexError::new(
                    "E-LEX-INT-OVERFLOW",
                    start_line,
                    start_col,
                    format!("integer literal `{}` overflows i128", &source[start..i]),
                    "use an integer within the i128 range",
                )
            })?;
            tokens.push(OmegaToken {
                kind: OmegaTokKind::IntLit(val),
                line: start_line,
                col: start_col,
                start,
                end: i,
            });
            line_has_tokens = true;
            continue;
        }

        // Identifiers, Underscore, Frozen Keywords, and Banned Legacy Keywords
        if ch.is_ascii_alphabetic() || ch == b'_' {
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            let text = &source[start..i];

            if text == "_" {
                tokens.push(OmegaToken {
                    kind: OmegaTokKind::Underscore,
                    line: start_line,
                    col: start_col,
                    start,
                    end: i,
                });
                line_has_tokens = true;
                continue;
            }

            if ch.is_ascii_uppercase() {
                if text.contains('_') {
                    let suggested = to_pascal_case(text);
                    return Err(OmegaLexError::new(
                        "E-LEX-CASE-VIOLATION",
                        start_line,
                        start_col,
                        format!("UpperIdent `{text}` must not contain `_`"),
                        format!("rename `{text}` to PascalCase `{suggested}`"),
                    ));
                }
                tokens.push(OmegaToken {
                    kind: OmegaTokKind::UpperIdent(text.to_string()),
                    line: start_line,
                    col: start_col,
                    start,
                    end: i,
                });
                line_has_tokens = true;
                continue;
            }

            // LowerIdent (`[a-z][a-z0-9_]*` or `_[a-z0-9_]+`): reject embedded uppercase.
            if text.bytes().any(|b| b.is_ascii_uppercase()) {
                let suggested = to_snake_case(text);
                return Err(OmegaLexError::new(
                    "E-LEX-CASE-VIOLATION",
                    start_line,
                    start_col,
                    format!("LowerIdent `{text}` must be snake_case without uppercase letters"),
                    format!("rename `{text}` to `{suggested}`"),
                ));
            }

            if let Some(kw) = OmegaKeyword::from_ident(text) {
                tokens.push(OmegaToken {
                    kind: OmegaTokKind::Keyword(kw),
                    line: start_line,
                    col: start_col,
                    start,
                    end: i,
                });
                line_has_tokens = true;
                continue;
            }

            if let Some((code, hint)) = banned_legacy_keyword_hint(text) {
                return Err(OmegaLexError::new(
                    code,
                    start_line,
                    start_col,
                    format!("legacy keyword `{text}` is forbidden in Gift Omega"),
                    hint,
                ));
            }

            tokens.push(OmegaToken {
                kind: OmegaTokKind::LowerIdent(text.to_string()),
                line: start_line,
                col: start_col,
                start,
                end: i,
            });
            line_has_tokens = true;
            continue;
        }

        // Three-character operator: `..=`
        if ch == b'.' && i + 2 < len && bytes[i + 1] == b'.' && bytes[i + 2] == b'=' {
            i += 3;
            col += 3;
            tokens.push(OmegaToken {
                kind: OmegaTokKind::DotDotEq,
                line: start_line,
                col: start_col,
                start,
                end: i,
            });
            line_has_tokens = true;
            continue;
        }

        // Two-character operators (maximal munch)
        if i + 1 < len {
            let next = bytes[i + 1];

            // Banned legacy checked arithmetic operators: `+?`, `-?`, `*?`, `/?`, `%?`
            if next == b'?' && matches!(ch, b'+' | b'-' | b'*' | b'/' | b'%') {
                let op = ch as char;
                return Err(OmegaLexError::new(
                    "E-LEX-NO-CHECKED-OP",
                    start_line,
                    start_col,
                    format!("legacy checked operator `{op}?` is forbidden in Gift Omega"),
                    format!(
                        "replace `{op}?` with `{op}`; Flow-SMT proves overflow/div-by-zero safety statically"
                    ),
                ));
            }

            let two_kind = match (ch, next) {
                (b'+', b'=') => Some(OmegaTokKind::PlusEq),
                (b'-', b'=') => Some(OmegaTokKind::MinusEq),
                (b'*', b'=') => Some(OmegaTokKind::StarEq),
                (b'=', b'=') => Some(OmegaTokKind::EqEq),
                (b'!', b'=') => Some(OmegaTokKind::BangEq),
                (b'<', b'=') => Some(OmegaTokKind::Le),
                (b'>', b'=') => Some(OmegaTokKind::Ge),
                (b'&', b'&') => Some(OmegaTokKind::AmpAmp),
                (b'|', b'|') => Some(OmegaTokKind::PipePipe),
                (b'.', b'.') => Some(OmegaTokKind::DotDot),
                (b'-', b'>') => Some(OmegaTokKind::Arrow),
                (b'=', b'>') => Some(OmegaTokKind::FatArrow),
                (b'|', b'>') => Some(OmegaTokKind::PipeGt),
                (b'?', b'?') => Some(OmegaTokKind::QuestionQuestion),
                _ => None,
            };

            if let Some(kind) = two_kind {
                i += 2;
                col += 2;
                tokens.push(OmegaToken {
                    kind,
                    line: start_line,
                    col: start_col,
                    start,
                    end: i,
                });
                line_has_tokens = true;
                continue;
            }
        }

        // Single-character operators & delimiters
        let one_kind = match ch {
            b'+' => Some(OmegaTokKind::Plus),
            b'-' => Some(OmegaTokKind::Minus),
            b'*' => Some(OmegaTokKind::Star),
            b'/' => Some(OmegaTokKind::Slash),
            b'%' => Some(OmegaTokKind::Percent),
            b'^' => Some(OmegaTokKind::Caret),
            b'<' => Some(OmegaTokKind::Lt),
            b'>' => Some(OmegaTokKind::Gt),
            b'!' => Some(OmegaTokKind::Bang),
            b'=' => Some(OmegaTokKind::Eq),
            b':' => Some(OmegaTokKind::Colon),
            b';' => Some(OmegaTokKind::Semicolon),
            b',' => Some(OmegaTokKind::Comma),
            b'.' => Some(OmegaTokKind::Dot),
            b'|' => Some(OmegaTokKind::Pipe),
            b'?' => Some(OmegaTokKind::Question),
            b'(' => {
                delimiter_depth += 1;
                Some(OmegaTokKind::LParen)
            }
            b')' => {
                delimiter_depth = delimiter_depth.saturating_sub(1);
                Some(OmegaTokKind::RParen)
            }
            b'[' => {
                delimiter_depth += 1;
                Some(OmegaTokKind::LBracket)
            }
            b']' => {
                delimiter_depth = delimiter_depth.saturating_sub(1);
                Some(OmegaTokKind::RBracket)
            }
            b'{' => {
                delimiter_depth += 1;
                Some(OmegaTokKind::LBrace)
            }
            b'}' => {
                delimiter_depth = delimiter_depth.saturating_sub(1);
                Some(OmegaTokKind::RBrace)
            }
            _ => None,
        };

        if let Some(kind) = one_kind {
            i += 1;
            col += 1;
            tokens.push(OmegaToken {
                kind,
                line: start_line,
                col: start_col,
                start,
                end: i,
            });
            line_has_tokens = true;
            continue;
        }

        let bad_char = source[i..].chars().next().unwrap_or('?');
        return Err(OmegaLexError::new(
            "E-LEX-UNEXPECTED-CHAR",
            start_line,
            start_col,
            format!("unexpected character `{bad_char}`"),
            "remove or replace the invalid character",
        ));
    }

    // EOF flush: emit trailing Newline if the last line had tokens, then unwind all open indents.
    if delimiter_depth == 0 && line_has_tokens {
        tokens.push(OmegaToken {
            kind: OmegaTokKind::Newline,
            line,
            col,
            start: len,
            end: len,
        });
    }

    while indent_stack.len() > 1 {
        indent_stack.pop();
        tokens.push(OmegaToken {
            kind: OmegaTokKind::Dedent,
            line,
            col,
            start: len,
            end: len,
        });
    }

    tokens.push(OmegaToken {
        kind: OmegaTokKind::Eof,
        line,
        col,
        start: len,
        end: len,
    });

    Ok(tokens)
}

fn to_pascal_case(ident: &str) -> String {
    let mut out = String::with_capacity(ident.len());
    for part in ident.split('_').filter(|p| !p.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            for rest in chars {
                out.push(rest.to_ascii_lowercase());
            }
        }
    }
    if out.is_empty() {
        "Entity".to_string()
    } else {
        out
    }
}

fn to_snake_case(ident: &str) -> String {
    let mut out = String::with_capacity(ident.len() + 4);
    for (idx, ch) in ident.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<OmegaTokKind> {
        lex_omega(src)
            .expect("expected valid Gift Omega source")
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn test_frozen_12_keywords() {
        let src = "always keep never when else match port bind unit decide true false";
        assert_eq!(
            kinds(src),
            vec![
                OmegaTokKind::Keyword(OmegaKeyword::Always),
                OmegaTokKind::Keyword(OmegaKeyword::Keep),
                OmegaTokKind::Keyword(OmegaKeyword::Never),
                OmegaTokKind::Keyword(OmegaKeyword::When),
                OmegaTokKind::Keyword(OmegaKeyword::Else),
                OmegaTokKind::Keyword(OmegaKeyword::Match),
                OmegaTokKind::Keyword(OmegaKeyword::Port),
                OmegaTokKind::Keyword(OmegaKeyword::Bind),
                OmegaTokKind::Keyword(OmegaKeyword::Unit),
                OmegaTokKind::Keyword(OmegaKeyword::Decide),
                OmegaTokKind::Keyword(OmegaKeyword::True),
                OmegaTokKind::Keyword(OmegaKeyword::False),
                OmegaTokKind::Newline,
                OmegaTokKind::Eof,
            ]
        );
        assert_eq!(FROZEN_OMEGA_KEYWORDS.len(), 12);
        for kw_str in FROZEN_OMEGA_KEYWORDS {
            let kw = OmegaKeyword::from_ident(kw_str).expect("frozen keyword must resolve");
            assert_eq!(kw.as_str(), kw_str);
        }
    }

    #[test]
    fn test_nested_indent_dedent_and_comments() {
        let src = "\
Account:
  balance: Int

  // comment inside block
// comment at col 0 does not dedent
  when balance > 0:
    active = true
other = 1
";
        assert_eq!(
            kinds(src),
            vec![
                OmegaTokKind::UpperIdent("Account".into()),
                OmegaTokKind::Colon,
                OmegaTokKind::Newline,
                OmegaTokKind::Indent,
                OmegaTokKind::LowerIdent("balance".into()),
                OmegaTokKind::Colon,
                OmegaTokKind::UpperIdent("Int".into()),
                OmegaTokKind::Newline,
                OmegaTokKind::Keyword(OmegaKeyword::When),
                OmegaTokKind::LowerIdent("balance".into()),
                OmegaTokKind::Gt,
                OmegaTokKind::IntLit(0),
                OmegaTokKind::Colon,
                OmegaTokKind::Newline,
                OmegaTokKind::Indent,
                OmegaTokKind::LowerIdent("active".into()),
                OmegaTokKind::Eq,
                OmegaTokKind::Keyword(OmegaKeyword::True),
                OmegaTokKind::Newline,
                OmegaTokKind::Dedent,
                OmegaTokKind::Dedent,
                OmegaTokKind::LowerIdent("other".into()),
                OmegaTokKind::Eq,
                OmegaTokKind::IntLit(1),
                OmegaTokKind::Newline,
                OmegaTokKind::Eof,
            ]
        );
    }

    #[test]
    fn test_delimiter_suppresses_layout_tokens() {
        let src = "\
res = calc(
  1,
    [2,
      3],
  { a: 4 }
)
";
        let ks = kinds(src);
        assert!(!ks.contains(&OmegaTokKind::Indent));
        assert!(!ks.contains(&OmegaTokKind::Dedent));
        assert_eq!(
            ks.iter().filter(|k| **k == OmegaTokKind::Newline).count(),
            1
        );
    }

    #[test]
    fn test_reject_at_outside_strings_and_comments() {
        let err = lex_omega("@invariant(x > 0)").unwrap_err();
        assert_eq!(err.code, "E-LEX-NO-AT");
        assert_eq!(err.line, 1);
        assert_eq!(err.col, 1);

        // `@` inside strings and line comments is allowed.
        let ok = kinds("email = \"ops@example.com\" // @note\n");
        assert_eq!(
            ok,
            vec![
                OmegaTokKind::LowerIdent("email".into()),
                OmegaTokKind::Eq,
                OmegaTokKind::StrLit("ops@example.com".into()),
                OmegaTokKind::Newline,
                OmegaTokKind::Eof,
            ]
        );
    }

    #[test]
    fn test_preflight_rejects_bom_nul_bare_cr() {
        let bom_err = lex_omega("\u{FEFF}x = 1").unwrap_err();
        assert_eq!(bom_err.code, "E-LEX-UTF8-BOM");

        let nul_err = lex_omega("x = 1\0").unwrap_err();
        assert_eq!(nul_err.code, "E-LEX-NUL-BYTE");

        let cr_err = lex_omega("x = 1\ry = 2").unwrap_err();
        assert_eq!(cr_err.code, "E-LEX-BARE-CR");

        // CRLF is accepted cleanly.
        assert_eq!(
            kinds("x = 1\r\ny = 2\r\n"),
            vec![
                OmegaTokKind::LowerIdent("x".into()),
                OmegaTokKind::Eq,
                OmegaTokKind::IntLit(1),
                OmegaTokKind::Newline,
                OmegaTokKind::LowerIdent("y".into()),
                OmegaTokKind::Eq,
                OmegaTokKind::IntLit(2),
                OmegaTokKind::Newline,
                OmegaTokKind::Eof,
            ]
        );
    }

    #[test]
    fn test_preflight_rejects_all_12_bidi_chars() {
        let bidi_chars: [char; 12] = [
            '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}',
            '\u{2068}', '\u{2069}', '\u{200E}', '\u{200F}', '\u{061C}',
        ];
        for ch in bidi_chars {
            let src = format!("msg = \"safe{ch}text\"");
            let err = lex_omega(&src).unwrap_err();
            assert_eq!(
                err.code,
                "E-LEX-BIDI",
                "expected E-LEX-BIDI for U+{:04X}",
                ch as u32
            );
        }
    }

    #[test]
    fn test_durations_and_1d_rejection() {
        let ks = kinds("a = 10ns\nb = 20us\nc = 30ms\nd = 40s\ne = 5m\nf = 6h\n");
        assert!(ks.contains(&OmegaTokKind::DurationLit(10, "ns".into())));
        assert!(ks.contains(&OmegaTokKind::DurationLit(20, "us".into())));
        assert!(ks.contains(&OmegaTokKind::DurationLit(30, "ms".into())));
        assert!(ks.contains(&OmegaTokKind::DurationLit(40, "s".into())));
        assert!(ks.contains(&OmegaTokKind::DurationLit(5, "m".into())));
        assert!(ks.contains(&OmegaTokKind::DurationLit(6, "h".into())));

        let err = lex_omega("ttl = 1d").unwrap_err();
        assert_eq!(err.code, "E-LEX-DURATION-NO-DAYS");
    }

    #[test]
    fn test_chained_comparison_and_operators() {
        let ks = kinds("always 0 < amt <= buyer && !frozen || fallback ?? 0");
        assert_eq!(
            ks,
            vec![
                OmegaTokKind::Keyword(OmegaKeyword::Always),
                OmegaTokKind::IntLit(0),
                OmegaTokKind::Lt,
                OmegaTokKind::LowerIdent("amt".into()),
                OmegaTokKind::Le,
                OmegaTokKind::LowerIdent("buyer".into()),
                OmegaTokKind::AmpAmp,
                OmegaTokKind::Bang,
                OmegaTokKind::LowerIdent("frozen".into()),
                OmegaTokKind::PipePipe,
                OmegaTokKind::LowerIdent("fallback".into()),
                OmegaTokKind::QuestionQuestion,
                OmegaTokKind::IntLit(0),
                OmegaTokKind::Newline,
                OmegaTokKind::Eof,
            ]
        );
    }

    #[test]
    fn test_case_stratification_and_underscore() {
        let ks = kinds("Account _ _tmp user_id");
        assert_eq!(
            ks,
            vec![
                OmegaTokKind::UpperIdent("Account".into()),
                OmegaTokKind::Underscore,
                OmegaTokKind::LowerIdent("_tmp".into()),
                OmegaTokKind::LowerIdent("user_id".into()),
                OmegaTokKind::Newline,
                OmegaTokKind::Eof,
            ]
        );

        let upper_err = lex_omega("User_Id").unwrap_err();
        assert_eq!(upper_err.code, "E-LEX-CASE-VIOLATION");

        let lower_err = lex_omega("userId").unwrap_err();
        assert_eq!(lower_err.code, "E-LEX-CASE-VIOLATION");
    }

    #[test]
    fn test_all_banned_legacy_keywords_and_hints() {
        let banned = [
            "let", "var", "mut", "fn", "type", "design", "spec", "effect", "handle", "module",
            "use", "return", "async", "await", "while", "loop", "unsafe", "class", "trait", "impl",
            "null", "nil",
        ];
        for kw in banned {
            let (code, hint) = banned_legacy_keyword_hint(kw)
                .unwrap_or_else(|| panic!("expected legacy hint for `{kw}`"));
            assert!(code.starts_with("E-LEX-NO-"));
            assert!(!hint.is_empty());

            let err = lex_omega(kw).unwrap_err();
            assert_eq!(err.code, code);
            assert_eq!(err.fix_hint, hint);
        }
        assert_eq!(banned_legacy_keyword_hint("always"), None);
        assert_eq!(banned_legacy_keyword_hint("balance"), None);
    }

    #[test]
    fn test_tab_indent_and_bad_dedent_rejected() {
        let tab_err = lex_omega("when ok:\n\tx = 1").unwrap_err();
        assert_eq!(tab_err.code, "E-LEX-TAB-INDENT");

        let dedent_err = lex_omega("when ok:\n    a = 1\n  b = 2").unwrap_err();
        assert_eq!(dedent_err.code, "E-LEX-BAD-DEDENT");
    }

    #[test]
    fn test_all_punctuation_compound_assign_and_decimals() {
        let src = "x += 1\nx -= 2\nx *= 3\ny = 3.14\nr = 0..10\nf = a => a |> g -> b | c\n";
        let ks = kinds(src);
        assert!(ks.contains(&OmegaTokKind::PlusEq));
        assert!(ks.contains(&OmegaTokKind::MinusEq));
        assert!(ks.contains(&OmegaTokKind::StarEq));
        assert!(ks.contains(&OmegaTokKind::DecLit("3.14".into())));
        assert!(ks.contains(&OmegaTokKind::DotDot));
        assert!(ks.contains(&OmegaTokKind::FatArrow));
        assert!(ks.contains(&OmegaTokKind::PipeGt));
        assert!(ks.contains(&OmegaTokKind::Arrow));
        assert!(ks.contains(&OmegaTokKind::Pipe));
    }

    #[test]
    fn test_brace_explicit_single_line_zero_indentation_dependence() {
        let src = "Vault { buyer = 100; seller = 0; always buyer >= 0; pay(amt) when 0 < amt <= buyer { buyer -= amt; seller += amt } }";
        let ks = kinds(src);
        assert!(!ks.contains(&OmegaTokKind::Indent));
        assert!(!ks.contains(&OmegaTokKind::Dedent));
        assert!(ks.contains(&OmegaTokKind::LBrace));
        assert!(ks.contains(&OmegaTokKind::RBrace));
        assert!(ks.contains(&OmegaTokKind::Semicolon));
    }

    #[test]
    fn test_brace_explicit_arbitrary_jagged_indent_and_tabs_inside_braces() {
        let src = "Vault {
buyer = 100
      seller = 0
	always buyer >= 0
  pay(amt) when 0 < amt <= buyer {
buyer -= amt
        seller += amt
  }
}
";
        let ks = kinds(src);
        assert!(!ks.contains(&OmegaTokKind::Indent));
        assert!(!ks.contains(&OmegaTokKind::Dedent));
        assert_eq!(ks.iter().filter(|k| **k == OmegaTokKind::LBrace).count(), 2);
        assert_eq!(ks.iter().filter(|k| **k == OmegaTokKind::RBrace).count(), 2);
    }

    #[test]
    fn test_brace_match_when_and_decide_lex_cleanly() {
        let src = "f(s) = { match s { Pending => decide, Settled => when true { 1 } else { 0 } } }";
        let ks = kinds(src);
        assert!(ks.contains(&OmegaTokKind::Keyword(OmegaKeyword::Match)));
        assert!(ks.contains(&OmegaTokKind::Keyword(OmegaKeyword::Decide)));
        assert!(ks.contains(&OmegaTokKind::Keyword(OmegaKeyword::When)));
        assert!(ks.contains(&OmegaTokKind::Keyword(OmegaKeyword::Else)));
        assert!(ks.contains(&OmegaTokKind::FatArrow));
        assert!(!ks.contains(&OmegaTokKind::Indent));
        assert!(!ks.contains(&OmegaTokKind::Dedent));
    }
}
