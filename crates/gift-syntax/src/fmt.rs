//! Canonical lossless source formatter for Gift Core v1.0.
//!
//! Implements the Wadler-Lindig `Doc` IR with `WillBreak` comment-swallowing
//! prevention (Clean Spec v1.0 §7.2) and the explicit Triple-Gate mechanical
//! verifier (Clean Spec v1.0 §7.3):
//! 1. Valid output (zero lexical/structural errors)
//! 2. Strict byte-for-byte idempotence (`format(format(src)) == format(src)`)
//! 3. Token-stream and comment-stream semantic equivalence.
//!
//! Pure Rust `std`, zero external crates, zero `unsafe`.

use std::fmt;

// ============================================================================
// Configuration & Error Types
// ============================================================================

/// Formatting configuration for the Wadler-Lindig layout engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatConfig {
    /// Maximum target line width in Unicode scalar values before breaking groups.
    pub max_width: usize,
    /// Number of spaces per indentation level.
    pub indent_width: usize,
}

impl Default for FormatConfig {
    fn default() -> Self {
        Self {
            max_width: 100,
            indent_width: 2,
        }
    }
}

/// Result of running the Triple-Gate mechanical verification on formatted output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatVerification {
    /// The canonically formatted Gift source text.
    pub formatted: String,
    /// Gate 1: Output lexes and validates with zero errors.
    pub valid_output: bool,
    /// Gate 2: `format_source(&formatted, cfg) == Ok(formatted)`.
    pub idempotent: bool,
    /// Gate 3: All non-whitespace tokens and comments are preserved in identical order.
    pub token_stream_equivalent: bool,
    /// Total number of preserved comment tokens (`//`, `///`, `//!`).
    pub comment_count: usize,
    /// Total number of preserved non-whitespace, non-comment tokens.
    pub code_token_count: usize,
}

/// Errors produced by lexing, formatting, or Triple-Gate verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// Source contains a NUL byte (`\0`).
    NullByte { offset: usize },
    /// Source contains a forbidden Unicode Bidi control character (`E-LEX-BIDI`).
    BidiControl { offset: usize, ch: char },
    /// Source contains a carriage return `\r` (`E-LEX-CR`).
    CarriageReturn { offset: usize },
    /// Source contains a forbidden explicit semicolon `;` (`E-LEX-NO-SEMI`).
    ForbiddenSemicolon { offset: usize },
    /// Source contains a forbidden `@` attribute prefix (`E-LEX-NO-AT`).
    ForbiddenAt { offset: usize },
    /// Source contains a forbidden block comment `/* ... */` (`E-LEX-NO-BLOCK-COMMENT`).
    ForbiddenBlockComment { offset: usize },
    /// Source contains a forbidden optional-chaining operator `?.` (`E-LEX-NO-OPT-CHAIN`).
    ForbiddenOptChain { offset: usize },
    /// Source contains a forbidden double-underscore identifier `__*` (`E-LEX-DOUBLE-UNDERSCORE`).
    DoubleUnderscoreIdent { offset: usize, text: String },
    /// Unterminated string literal.
    UnterminatedString { offset: usize },
    /// Unexpected or unrecognized character.
    UnexpectedChar { offset: usize, ch: char },
    /// Unbalanced delimiter `(`, `)`, `[`, `]`, `{`, `}`.
    UnbalancedDelimiter { offset: usize, found: char },
    /// Triple-Gate 2 failure: second formatting pass differed from first pass.
    NotIdempotent {
        first_pass: String,
        second_pass: String,
    },
    /// Triple-Gate 3 failure: non-whitespace code token stream diverged.
    TokenStreamMismatch {
        index: usize,
        expected: String,
        actual: String,
    },
    /// Triple-Gate 3 failure: comment stream diverged in count or content.
    CommentMismatch {
        expected_count: usize,
        actual_count: usize,
    },
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NullByte { offset } => write!(f, "NUL byte at offset {offset}"),
            Self::BidiControl { offset, ch } => {
                write!(
                    f,
                    "E-LEX-BIDI: forbidden Bidi control U+{:04X} at offset {offset}",
                    *ch as u32
                )
            }
            Self::CarriageReturn { offset } => {
                write!(f, "E-LEX-CR: forbidden carriage return at offset {offset}")
            }
            Self::ForbiddenSemicolon { offset } => {
                write!(f, "E-LEX-NO-SEMI: forbidden ';' at offset {offset}")
            }
            Self::ForbiddenAt { offset } => {
                write!(f, "E-LEX-NO-AT: forbidden '@' at offset {offset}")
            }
            Self::ForbiddenBlockComment { offset } => {
                write!(
                    f,
                    "E-LEX-NO-BLOCK-COMMENT: forbidden '/*' at offset {offset}"
                )
            }
            Self::ForbiddenOptChain { offset } => {
                write!(f, "E-LEX-NO-OPT-CHAIN: forbidden '?.' at offset {offset}")
            }
            Self::DoubleUnderscoreIdent { offset, text } => {
                write!(
                    f,
                    "E-LEX-DOUBLE-UNDERSCORE: forbidden identifier '{text}' at offset {offset}"
                )
            }
            Self::UnterminatedString { offset } => {
                write!(f, "unterminated string literal starting at offset {offset}")
            }
            Self::UnexpectedChar { offset, ch } => {
                write!(f, "unexpected character '{ch}' at offset {offset}")
            }
            Self::UnbalancedDelimiter { offset, found } => {
                write!(f, "unbalanced delimiter '{found}' at offset {offset}")
            }
            Self::NotIdempotent { .. } => {
                write!(f, "ICE: formatter violated idempotence gate")
            }
            Self::TokenStreamMismatch {
                index,
                expected,
                actual,
            } => write!(
                f,
                "ICE: token stream mismatch at index {index}: expected '{expected}', got '{actual}'"
            ),
            Self::CommentMismatch {
                expected_count,
                actual_count,
            } => write!(
                f,
                "ICE: comment conservation mismatch: expected {expected_count}, got {actual_count}"
            ),
        }
    }
}

impl std::error::Error for FormatError {}

// ============================================================================
// Wadler-Lindig Doc IR & WillBreak Layout Engine
// ============================================================================

/// Wadler-Lindig document intermediate representation with `WillBreak` propagation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Doc {
    /// Empty document.
    Nil,
    /// Literal text fragment (single-line comments `//...` carry `WillBreak = true`).
    Text(String),
    /// Soft break: renders as `" "` in Flat mode, or `\n` + indent in Break mode.
    Line,
    /// Zero-width soft break: renders as `""` in Flat mode, or `\n` + indent in Break mode.
    SoftLine,
    /// Mandatory line break: always renders `\n` + indent and propagates `WillBreak = true`.
    HardLine,
    /// Indents the inner document by a signed delta (in spaces, clamped at >= 0).
    Indent(i32, Box<Doc>),
    /// Attempts to render the inner document in Flat mode if `!will_break()` and it fits
    /// within `max_width`; otherwise renders in Break mode.
    Group(Box<Doc>),
    /// Sequential concatenation of sub-documents.
    Concat(Vec<Doc>),
}

impl Doc {
    /// Creates `Doc::Nil`.
    pub fn nil() -> Self {
        Self::Nil
    }

    /// Creates `Doc::Text`.
    pub fn text(s: impl Into<String>) -> Self {
        Self::Text(s.into())
    }

    /// Creates `Doc::Line`.
    pub fn line() -> Self {
        Self::Line
    }

    /// Creates `Doc::SoftLine`.
    pub fn soft_line() -> Self {
        Self::SoftLine
    }

    /// Creates `Doc::HardLine`.
    pub fn hard_line() -> Self {
        Self::HardLine
    }

    /// Creates `Doc::Indent`.
    pub fn indent(delta: i32, inner: Self) -> Self {
        Self::Indent(delta, Box::new(inner))
    }

    /// Creates `Doc::Group`.
    pub fn group(inner: Self) -> Self {
        Self::Group(Box::new(inner))
    }

    /// Creates `Doc::Concat`.
    pub fn concat(items: Vec<Self>) -> Self {
        Self::Concat(items)
    }

    /// Returns `true` if this document MUST break (contains a `HardLine`, newline,
    /// or single-line comment `//`, `///`, `//!`).
    ///
    /// Per Clean Spec v1.0 §7.2, `WillBreak` propagates upward through `Indent`,
    /// `Group`, and `Concat`, mathematically preventing any `Group` containing a
    /// line comment from flattening and swallowing trailing code.
    pub fn will_break(&self) -> bool {
        match self {
            Self::Nil | Self::Line | Self::SoftLine => false,
            Self::HardLine => true,
            Self::Text(s) => s.starts_with("//") || s.contains('\n'),
            Self::Indent(_, inner) | Self::Group(inner) => inner.will_break(),
            Self::Concat(items) => items.iter().any(Self::will_break),
        }
    }

    /// Renders this `Doc` tree using the Wadler-Lindig width-aware layout engine.
    pub fn render(&self, cfg: &FormatConfig) -> String {
        render_doc(self, cfg)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayoutMode {
    Flat,
    Break,
}

/// Renders a Wadler-Lindig `Doc` tree with `WillBreak` propagation and `max_width` fitting.
pub fn render_doc(doc: &Doc, cfg: &FormatConfig) -> String {
    let mut out = String::new();
    let mut col: usize = 0;
    let mut stack: Vec<(i32, LayoutMode, &Doc)> = vec![(0, LayoutMode::Break, doc)];

    while let Some((indent, mode, node)) = stack.pop() {
        match node {
            Doc::Nil => {}
            Doc::Text(s) => {
                out.push_str(s);
                if let Some(last_nl) = s.rfind('\n') {
                    col = s[last_nl + 1..].chars().count();
                } else {
                    col += s.chars().count();
                }
            }
            Doc::Line => match mode {
                LayoutMode::Flat => {
                    out.push(' ');
                    col += 1;
                }
                LayoutMode::Break => {
                    emit_newline_with_indent(&mut out, indent);
                    col = indent.max(0) as usize;
                }
            },
            Doc::SoftLine => match mode {
                LayoutMode::Flat => {}
                LayoutMode::Break => {
                    emit_newline_with_indent(&mut out, indent);
                    col = indent.max(0) as usize;
                }
            },
            Doc::HardLine => {
                emit_newline_with_indent(&mut out, indent);
                col = indent.max(0) as usize;
            }
            Doc::Indent(delta, inner) => {
                let next_indent = (indent + *delta).max(0);
                stack.push((next_indent, mode, inner));
            }
            Doc::Group(inner) => {
                if inner.will_break() {
                    stack.push((indent, LayoutMode::Break, inner));
                } else {
                    let remaining = (cfg.max_width as isize) - (col as isize);
                    if fits(remaining, &stack, (indent, LayoutMode::Flat, inner)) {
                        stack.push((indent, LayoutMode::Flat, inner));
                    } else {
                        stack.push((indent, LayoutMode::Break, inner));
                    }
                }
            }
            Doc::Concat(items) => {
                for item in items.iter().rev() {
                    stack.push((indent, mode, item));
                }
            }
        }
    }

    // Strip any trailing spaces on the final line if empty.
    trim_trailing_horizontal_spaces(&mut out);
    out
}

fn emit_newline_with_indent(out: &mut String, indent: i32) {
    trim_trailing_horizontal_spaces(out);
    out.push('\n');
    let spaces = indent.max(0) as usize;
    for _ in 0..spaces {
        out.push(' ');
    }
}

fn trim_trailing_horizontal_spaces(out: &mut String) {
    while out.ends_with(' ') || out.ends_with('\t') {
        out.pop();
    }
}

/// Lookahead width check for Wadler-Lindig `Group` flat-mode decision.
fn fits<'a>(
    mut remaining: isize,
    outer_stack: &[(i32, LayoutMode, &'a Doc)],
    candidate: (i32, LayoutMode, &'a Doc),
) -> bool {
    if remaining < 0 {
        return false;
    }

    let mut work: Vec<(i32, LayoutMode, &'a Doc)> = Vec::with_capacity(16);
    work.push(candidate);
    let mut outer_idx = outer_stack.len();

    loop {
        if remaining < 0 {
            return false;
        }
        let next = if let Some(item) = work.pop() {
            item
        } else if outer_idx > 0 {
            outer_idx -= 1;
            outer_stack[outer_idx]
        } else {
            return true;
        };

        let (indent, mode, doc) = next;
        match doc {
            Doc::Nil => {}
            Doc::Text(s) => {
                if s.starts_with("//") || s.contains('\n') {
                    return mode == LayoutMode::Break;
                }
                remaining -= s.chars().count() as isize;
            }
            Doc::Line => match mode {
                LayoutMode::Flat => remaining -= 1,
                LayoutMode::Break => return true,
            },
            Doc::SoftLine => match mode {
                LayoutMode::Flat => {}
                LayoutMode::Break => return true,
            },
            Doc::HardLine => match mode {
                LayoutMode::Flat => return false,
                LayoutMode::Break => return true,
            },
            Doc::Indent(delta, inner) => {
                work.push(((indent + *delta).max(0), mode, inner));
            }
            Doc::Group(inner) => {
                if inner.will_break() {
                    if mode == LayoutMode::Flat {
                        return false;
                    }
                    work.push((indent, LayoutMode::Break, inner));
                } else {
                    work.push((indent, LayoutMode::Flat, inner));
                }
            }
            Doc::Concat(items) => {
                for item in items.iter().rev() {
                    work.push((indent, mode, item));
                }
            }
        }
    }
}

// ============================================================================
// Self-Contained Gift Core v1.0 Lexer (21-Word Frozen Vocabulary)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    // Comments
    InnerDocComment,
    OuterDocComment,
    LineComment,

    // Line break (used internally for comment attachment & ASI)
    Newline,

    // Keywords (21-word frozen vocabulary: 17 global + 2 loop-only; `in`/`by` are contextual LowerIdent)
    KwType,
    KwFn,
    KwPort,
    KwUnit,
    KwBind,
    KwAlways,
    KwKeep,
    KwNever,
    KwWhen,
    KwElse,
    KwCheck,
    KwMatch,
    KwFor,
    KwDecide,
    KwTrue,
    KwFalse,
    KwWithin,
    KwBreak,
    KwContinue,

    // Identifiers & Wildcard
    UpperIdent,
    LowerIdent,
    Underscore,

    // Literals
    IntLit,
    DecLit,
    UnitLit,
    StringLit,

    // Delimiters
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,

    // Punctuation & Operators
    Comma,
    Colon,
    Dot,
    DotDot,
    DotDotEq,
    Hash,
    Question,
    Arrow,       // ->
    PipeGt,      // |>
    QQuestion,   // ??
    Iff,         // <==>
    Implies,     // ==>
    OrOr,        // ||
    AndAnd,      // &&
    EqEq,        // ==
    NotEq,       // !=
    LtEq,        // <=
    GtEq,        // >=
    Lt,          // <
    Gt,          // >
    Shl,         // <<
    Shr,         // >>
    Eq,          // =
    PlusEq,      // +=
    MinusEq,     // -=
    StarEq,      // *=
    SlashEq,     // /=
    PercentEq,   // %=
    AmpEq,       // &=
    PipeEq,      // |=
    CaretEq,     // ^=
    ShlEq,       // <<=
    ShrEq,       // >>=
    Plus,        // +
    Minus,       // -
    Star,        // *
    Slash,       // /
    Percent,     // %
    Bang,        // !
    Tilde,       // ~
    Amp,         // &
    Pipe,        // |
    Caret,       // ^
}

impl TokenKind {
    fn is_comment(self) -> bool {
        matches!(
            self,
            Self::InnerDocComment | Self::OuterDocComment | Self::LineComment
        )
    }

    fn is_trivia(self) -> bool {
        self.is_comment() || self == Self::Newline
    }

    fn is_keyword(self) -> bool {
        matches!(
            self,
            Self::KwType
                | Self::KwFn
                | Self::KwPort
                | Self::KwUnit
                | Self::KwBind
                | Self::KwAlways
                | Self::KwKeep
                | Self::KwNever
                | Self::KwWhen
                | Self::KwElse
                | Self::KwCheck
                | Self::KwMatch
                | Self::KwFor
                | Self::KwDecide
                | Self::KwTrue
                | Self::KwFalse
                | Self::KwWithin
                | Self::KwBreak
                | Self::KwContinue
        )
    }

    /// Whether this token is in `T_end` of the Gift ASI Mealy state machine (spec §5).
    fn is_asi_end(self) -> bool {
        matches!(
            self,
            Self::LowerIdent
                | Self::UpperIdent
                | Self::Underscore
                | Self::IntLit
                | Self::DecLit
                | Self::UnitLit
                | Self::StringLit
                | Self::KwTrue
                | Self::KwFalse
                | Self::KwBreak
                | Self::KwContinue
                | Self::KwDecide
                | Self::RParen
                | Self::RBracket
                | Self::RBrace
                | Self::Question
                | Self::Gt
                | Self::Shr
        )
    }

    /// Whether this token is in `T_cont` of the Gift ASI Mealy state machine (spec §5).
    fn is_asi_cont(self, text: &str) -> bool {
        if self == Self::LowerIdent && text == "by" {
            return true;
        }
        matches!(
            self,
            Self::Dot
                | Self::PipeGt
                | Self::QQuestion
                | Self::KwElse
                | Self::Arrow
                | Self::OrOr
                | Self::AndAnd
                | Self::Implies
                | Self::Iff
        )
    }

    /// Whether this token is a binary/assignment operator that gets spaces on both sides.
    fn is_spaced_binary_op(self) -> bool {
        matches!(
            self,
            Self::Eq
                | Self::PlusEq
                | Self::MinusEq
                | Self::StarEq
                | Self::SlashEq
                | Self::PercentEq
                | Self::AmpEq
                | Self::PipeEq
                | Self::CaretEq
                | Self::ShlEq
                | Self::ShrEq
                | Self::Arrow
                | Self::PipeGt
                | Self::QQuestion
                | Self::Iff
                | Self::Implies
                | Self::OrOr
                | Self::AndAnd
                | Self::EqEq
                | Self::NotEq
                | Self::LtEq
                | Self::GtEq
                | Self::Shl
                | Self::Shr
                | Self::Plus
                | Self::Star
                | Self::Slash
                | Self::Percent
                | Self::Amp
                | Self::Caret
        )
    }

    /// Whether this token is a continuation operator where breaking BEFORE it is ASI-safe.
    fn is_breakable_cont_op(self) -> bool {
        matches!(
            self,
            Self::PipeGt | Self::QQuestion | Self::OrOr | Self::AndAnd | Self::Implies | Self::Iff
        )
    }

    fn is_value_end(self) -> bool {
        matches!(
            self,
            Self::LowerIdent
                | Self::UpperIdent
                | Self::Underscore
                | Self::IntLit
                | Self::DecLit
                | Self::UnitLit
                | Self::StringLit
                | Self::KwTrue
                | Self::KwFalse
                | Self::RParen
                | Self::RBracket
                | Self::RBrace
                | Self::Question
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    kind: TokenKind,
    text: String,
    offset: usize,
}

fn is_bidi_control(ch: char) -> bool {
    matches!(ch, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn tokenize(src: &str) -> Result<Vec<Token>, FormatError> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut tokens = Vec::new();
    let mut delim_stack: Vec<(char, usize)> = Vec::new();

    // First pass: check for NUL, `\r`, and Bidi control characters across the source.
    for (idx, ch) in src.char_indices() {
        if ch == '\0' {
            return Err(FormatError::NullByte { offset: idx });
        }
        if ch == '\r' {
            return Err(FormatError::CarriageReturn { offset: idx });
        }
        if is_bidi_control(ch) {
            return Err(FormatError::BidiControl { offset: idx, ch });
        }
    }

    while i < len {
        let b = bytes[i];
        match b {
            b' ' | b'\t' => {
                i += 1;
            }
            b'\n' => {
                tokens.push(Token {
                    kind: TokenKind::Newline,
                    text: "\n".to_string(),
                    offset: i,
                });
                i += 1;
            }
            b';' => {
                return Err(FormatError::ForbiddenSemicolon { offset: i });
            }
            b'@' => {
                return Err(FormatError::ForbiddenAt { offset: i });
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                return Err(FormatError::ForbiddenBlockComment { offset: i });
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                let start = i;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                let raw = &src[start..i];
                let trimmed = raw.trim_end_matches([' ', '\t']);
                let kind = if trimmed.starts_with("//!") {
                    TokenKind::InnerDocComment
                } else if trimmed.starts_with("///") && !trimmed.starts_with("////") {
                    TokenKind::OuterDocComment
                } else {
                    TokenKind::LineComment
                };
                tokens.push(Token {
                    kind,
                    text: trimmed.to_string(),
                    offset: start,
                });
            }
            b'?' if i + 1 < len && bytes[i + 1] == b'.' => {
                return Err(FormatError::ForbiddenOptChain { offset: i });
            }
            b'"' => {
                let start = i;
                i = scan_string(src, i)?;
                tokens.push(Token {
                    kind: TokenKind::StringLit,
                    text: src[start..i].to_string(),
                    offset: start,
                });
            }
            b'0'..=b'9' => {
                let start = i;
                let (end, kind) = scan_number_or_unit(src, i);
                i = end;
                tokens.push(Token {
                    kind,
                    text: src[start..i].to_string(),
                    offset: start,
                });
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = i;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let text = &src[start..i];
                if text.starts_with("__") {
                    return Err(FormatError::DoubleUnderscoreIdent {
                        offset: start,
                        text: text.to_string(),
                    });
                }
                let kind = classify_ident_or_keyword(text);
                tokens.push(Token {
                    kind,
                    text: text.to_string(),
                    offset: start,
                });
            }
            _ => {
                let start = i;
                let (kind, width) = match_operator_or_punct(&src[i..], start)?;
                let tok_text = &src[start..start + width];
                match kind {
                    TokenKind::LParen => delim_stack.push(('(', start)),
                    TokenKind::LBracket => delim_stack.push(('[', start)),
                    TokenKind::LBrace => delim_stack.push(('{', start)),
                    TokenKind::RParen => match delim_stack.pop() {
                        Some(('(', _)) => {}
                        _ => {
                            return Err(FormatError::UnbalancedDelimiter {
                                offset: start,
                                found: ')',
                            });
                        }
                    },
                    TokenKind::RBracket => match delim_stack.pop() {
                        Some(('[', _)) => {}
                        _ => {
                            return Err(FormatError::UnbalancedDelimiter {
                                offset: start,
                                found: ']',
                            });
                        }
                    },
                    TokenKind::RBrace => match delim_stack.pop() {
                        Some(('{', _)) => {}
                        _ => {
                            return Err(FormatError::UnbalancedDelimiter {
                                offset: start,
                                found: '}',
                            });
                        }
                    },
                    _ => {}
                }
                tokens.push(Token {
                    kind,
                    text: tok_text.to_string(),
                    offset: start,
                });
                i += width;
            }
        }
    }

    if let Some((open_ch, offset)) = delim_stack.pop() {
        return Err(FormatError::UnbalancedDelimiter {
            offset,
            found: open_ch,
        });
    }

    Ok(tokens)
}

/// Scans a double-quoted Gift string literal supporting escapes and nested `\{...}` interpolation.
fn scan_string(src: &str, start: usize) -> Result<usize, FormatError> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = start + 1;
    let mut interp_depth: usize = 0;

    while i < len {
        let b = bytes[i];
        if interp_depth == 0 {
            match b {
                b'\\' => {
                    if i + 1 >= len {
                        return Err(FormatError::UnterminatedString { offset: start });
                    }
                    if bytes[i + 1] == b'{' {
                        interp_depth += 1;
                        i += 2;
                    } else {
                        i += 2;
                    }
                }
                b'"' => return Ok(i + 1),
                b'\n' => return Err(FormatError::UnterminatedString { offset: start }),
                _ => i += 1,
            }
        } else {
            match b {
                b'{' => {
                    interp_depth += 1;
                    i += 1;
                }
                b'}' => {
                    interp_depth -= 1;
                    i += 1;
                }
                b'"' => {
                    // Nested string inside interpolation.
                    i = scan_string(src, i)?;
                }
                _ => i += 1,
            }
        }
    }
    Err(FormatError::UnterminatedString { offset: start })
}

fn scan_number_or_unit(src: &str, start: usize) -> (usize, TokenKind) {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = start;
    let mut is_decimal = false;

    if bytes[i] == b'0' && i + 1 < len {
        match bytes[i + 1] {
            b'x' | b'X' => {
                i += 2;
                while i < len && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
                    i += 1;
                }
                return (i, TokenKind::IntLit);
            }
            b'b' | b'B' => {
                i += 2;
                while i < len && matches!(bytes[i], b'0' | b'1' | b'_') {
                    i += 1;
                }
                return (i, TokenKind::IntLit);
            }
            b'o' | b'O' => {
                i += 2;
                while i < len && matches!(bytes[i], b'0'..=b'7' | b'_') {
                    i += 1;
                }
                return (i, TokenKind::IntLit);
            }
            _ => {}
        }
    }

    while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
        i += 1;
    }

    // Longest-match disambiguation (spec §1.6): only consume `.` as decimal point
    // if followed by an ASCII digit (never `..` or `.method`).
    if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
        is_decimal = true;
        i += 1;
        while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
            i += 1;
        }
    }

    // Unit literal suffix: lowercase identifier immediately attached (e.g. `50ms`, `100usd`).
    if i < len && bytes[i].is_ascii_lowercase() {
        while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
            i += 1;
        }
        return (i, TokenKind::UnitLit);
    }

    if is_decimal {
        (i, TokenKind::DecLit)
    } else {
        (i, TokenKind::IntLit)
    }
}

fn classify_ident_or_keyword(text: &str) -> TokenKind {
    match text {
        "_" => TokenKind::Underscore,
        "type" => TokenKind::KwType,
        "fn" => TokenKind::KwFn,
        "port" => TokenKind::KwPort,
        "unit" => TokenKind::KwUnit,
        "bind" => TokenKind::KwBind,
        "always" => TokenKind::KwAlways,
        "keep" => TokenKind::KwKeep,
        "never" => TokenKind::KwNever,
        "when" => TokenKind::KwWhen,
        "else" => TokenKind::KwElse,
        "check" => TokenKind::KwCheck,
        "match" => TokenKind::KwMatch,
        "for" => TokenKind::KwFor,
        "decide" => TokenKind::KwDecide,
        "true" => TokenKind::KwTrue,
        "false" => TokenKind::KwFalse,
        "within" => TokenKind::KwWithin,
        "break" => TokenKind::KwBreak,
        "continue" => TokenKind::KwContinue,
        _ => {
            let bytes = text.as_bytes();
            let is_upper = bytes[0].is_ascii_uppercase()
                || (bytes[0] == b'_' && bytes.len() > 1 && bytes[1].is_ascii_uppercase());
            if is_upper {
                TokenKind::UpperIdent
            } else {
                TokenKind::LowerIdent
            }
        }
    }
}

fn match_operator_or_punct(rest: &str, offset: usize) -> Result<(TokenKind, usize), FormatError> {
    if rest.starts_with("<==>") {
        return Ok((TokenKind::Iff, 4));
    }
    if rest.starts_with("==>") {
        return Ok((TokenKind::Implies, 3));
    }
    if rest.starts_with("<<=") {
        return Ok((TokenKind::ShlEq, 3));
    }
    if rest.starts_with(">>=") {
        return Ok((TokenKind::ShrEq, 3));
    }
    if rest.starts_with("..=") {
        return Ok((TokenKind::DotDotEq, 3));
    }
    if rest.len() >= 2 {
        let two = &rest[..2];
        let kind = match two {
            "->" => Some(TokenKind::Arrow),
            "|>" => Some(TokenKind::PipeGt),
            "??" => Some(TokenKind::QQuestion),
            "||" => Some(TokenKind::OrOr),
            "&&" => Some(TokenKind::AndAnd),
            "==" => Some(TokenKind::EqEq),
            "!=" => Some(TokenKind::NotEq),
            "<=" => Some(TokenKind::LtEq),
            ">=" => Some(TokenKind::GtEq),
            ".." => Some(TokenKind::DotDot),
            "<<" => Some(TokenKind::Shl),
            ">>" => Some(TokenKind::Shr),
            "+=" => Some(TokenKind::PlusEq),
            "-=" => Some(TokenKind::MinusEq),
            "*=" => Some(TokenKind::StarEq),
            "/=" => Some(TokenKind::SlashEq),
            "%=" => Some(TokenKind::PercentEq),
            "&=" => Some(TokenKind::AmpEq),
            "|=" => Some(TokenKind::PipeEq),
            "^=" => Some(TokenKind::CaretEq),
            _ => None,
        };
        if let Some(k) = kind {
            return Ok((k, 2));
        }
    }

    let ch = rest.chars().next().unwrap_or('\0');
    let kind = match ch {
        '(' => TokenKind::LParen,
        ')' => TokenKind::RParen,
        '[' => TokenKind::LBracket,
        ']' => TokenKind::RBracket,
        '{' => TokenKind::LBrace,
        '}' => TokenKind::RBrace,
        ',' => TokenKind::Comma,
        ':' => TokenKind::Colon,
        '.' => TokenKind::Dot,
        '#' => TokenKind::Hash,
        '?' => TokenKind::Question,
        '=' => TokenKind::Eq,
        '<' => TokenKind::Lt,
        '>' => TokenKind::Gt,
        '+' => TokenKind::Plus,
        '-' => TokenKind::Minus,
        '*' => TokenKind::Star,
        '/' => TokenKind::Slash,
        '%' => TokenKind::Percent,
        '!' => TokenKind::Bang,
        '~' => TokenKind::Tilde,
        '&' => TokenKind::Amp,
        '|' => TokenKind::Pipe,
        '^' => TokenKind::Caret,
        _ => return Err(FormatError::UnexpectedChar { offset, ch }),
    };
    Ok((kind, ch.len_utf8()))
}

// ============================================================================
// Structured Formatter (Tokens -> Wadler-Lindig Doc IR)
// ============================================================================

/// A logical item (top-level declaration or block statement) with attached trivia.
#[derive(Debug)]
struct FormattedItem<'a> {
    /// Leading standalone comments attached before this item.
    leading_comments: Vec<LeadingComment<'a>>,
    /// The code tokens (and any embedded inline/trailing comments) belonging to this item.
    tokens: &'a [Token],
    /// Whether this item starts with `bind`.
    is_bind: bool,
    /// Whether this item is a module-level `//!` inner doc comment group.
    is_inner_doc_only: bool,
    /// Whether there was a blank line before this item in the source (used inside blocks).
    had_blank_line_before: bool,
}

#[derive(Debug)]
struct LeadingComment<'a> {
    token: &'a Token,
    had_blank_line_before: bool,
}

/// Formats Gift Core v1.0 source code canonically and deterministically.
///
/// Rejects `\r`, `;`, `@`, `/*`, `?.`, NUL, Unicode Bidi controls, double-underscore
/// identifiers, unterminated strings, and unbalanced delimiters.
pub fn format_source(src: &str, cfg: &FormatConfig) -> Result<String, FormatError> {
    let tokens = tokenize(src)?;
    if tokens.iter().all(|t| t.kind == TokenKind::Newline) {
        return Ok(String::new());
    }

    let doc = format_file_tokens(&tokens, cfg);
    let mut rendered = render_doc(&doc, cfg);
    // Ensure a canonical single trailing newline for non-empty files.
    while rendered.ends_with('\n') {
        rendered.pop();
    }
    if !rendered.is_empty() {
        rendered.push('\n');
    }
    Ok(rendered)
}

/// Verifies all three mechanical gates of `gift fmt` (Clean Spec v1.0 §7.3):
/// 1. Valid output (both input and formatted output lex/validate with zero errors)
/// 2. Strict byte-for-byte idempotence (`format(format(src)) == format(src)`)
/// 3. Token-stream and comment-stream semantic equivalence.
pub fn verify_triple_gate(
    src: &str,
    cfg: &FormatConfig,
) -> Result<FormatVerification, FormatError> {
    // Gate 1 (input + first pass)
    let input_tokens = tokenize(src)?;
    let formatted = format_source(src, cfg)?;

    // Gate 1 (output validity)
    let output_tokens = tokenize(&formatted)?;

    // Gate 2 (strict idempotence)
    let second_pass = format_source(&formatted, cfg)?;
    if second_pass != formatted {
        return Err(FormatError::NotIdempotent {
            first_pass: formatted,
            second_pass,
        });
    }

    // Gate 3 (comment conservation + code token stream equivalence)
    let input_comments: Vec<&str> = input_tokens
        .iter()
        .filter(|t| t.kind.is_comment())
        .map(|t| t.text.as_str())
        .collect();
    let output_comments: Vec<&str> = output_tokens
        .iter()
        .filter(|t| t.kind.is_comment())
        .map(|t| t.text.as_str())
        .collect();

    if input_comments != output_comments {
        return Err(FormatError::CommentMismatch {
            expected_count: input_comments.len(),
            actual_count: output_comments.len(),
        });
    }

    let input_code: Vec<(TokenKind, &str)> = input_tokens
        .iter()
        .filter(|t| !t.kind.is_trivia())
        .map(|t| (t.kind, t.text.as_str()))
        .collect();
    let output_code: Vec<(TokenKind, &str)> = output_tokens
        .iter()
        .filter(|t| !t.kind.is_trivia())
        .map(|t| (t.kind, t.text.as_str()))
        .collect();

    if input_code.len() != output_code.len() {
        let min_len = input_code.len().min(output_code.len());
        let mut mismatch_idx = min_len;
        for idx in 0..min_len {
            if input_code[idx] != output_code[idx] {
                mismatch_idx = idx;
                break;
            }
        }
        let expected = input_code
            .get(mismatch_idx)
            .map(|(_, s)| (*s).to_string())
            .unwrap_or_else(|| "<EOF>".to_string());
        let actual = output_code
            .get(mismatch_idx)
            .map(|(_, s)| (*s).to_string())
            .unwrap_or_else(|| "<EOF>".to_string());
        return Err(FormatError::TokenStreamMismatch {
            index: mismatch_idx,
            expected,
            actual,
        });
    }

    for (idx, (a, b)) in input_code.iter().zip(output_code.iter()).enumerate() {
        if a != b {
            return Err(FormatError::TokenStreamMismatch {
                index: idx,
                expected: a.1.to_string(),
                actual: b.1.to_string(),
            });
        }
    }

    Ok(FormatVerification {
        formatted,
        valid_output: true,
        idempotent: true,
        token_stream_equivalent: true,
        comment_count: output_comments.len(),
        code_token_count: output_code.len(),
    })
}

/// Formats the top-level token sequence of a Gift source file.
fn format_file_tokens(tokens: &[Token], cfg: &FormatConfig) -> Doc {
    let (items, dangling) = split_into_items(tokens, true);
    let mut parts: Vec<Doc> = Vec::new();

    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            let prev = &items[idx - 1];
            let needs_blank_line = if prev.is_inner_doc_only && item.is_inner_doc_only {
                false
            } else if prev.is_inner_doc_only {
                true
            } else { !(prev.is_bind && item.is_bind && item.leading_comments.is_empty()) };
            parts.push(Doc::hard_line());
            if needs_blank_line {
                parts.push(Doc::hard_line());
            }
        }

        emit_leading_comments(&mut parts, &item.leading_comments, false);
        if !item.tokens.is_empty() {
            parts.push(format_item_tokens(item.tokens, cfg));
        }
    }

    if !dangling.is_empty() {
        if !parts.is_empty() {
            parts.push(Doc::hard_line());
            if dangling[0].had_blank_line_before {
                parts.push(Doc::hard_line());
            }
        }
        emit_leading_comments(&mut parts, &dangling, true);
    }

    Doc::concat(parts)
}

fn emit_leading_comments(parts: &mut Vec<Doc>, comments: &[LeadingComment<'_>], is_dangling: bool) {
    for (idx, lc) in comments.iter().enumerate() {
        if idx > 0 {
            parts.push(Doc::hard_line());
            if lc.had_blank_line_before {
                parts.push(Doc::hard_line());
            }
        }
        parts.push(Doc::text(lc.token.text.clone()));
        if (!is_dangling || idx + 1 < comments.len())
            && !is_dangling && idx + 1 == comments.len() {
                parts.push(Doc::hard_line());
            }
    }
}

/// Splits a sequence of tokens (at file level or inside a `{ ... }` block) into
/// logical items using the Gift ASI Mealy state machine (spec §5), plus any
/// dangling comments at the end of the container.
fn split_into_items<'a>(
    tokens: &'a [Token],
    is_top_level: bool,
) -> (Vec<FormattedItem<'a>>, Vec<LeadingComment<'a>>) {
    let mut items = Vec::new();
    let mut i = 0;
    let len = tokens.len();

    let mut pending_comments: Vec<LeadingComment<'a>> = Vec::new();
    let mut blank_line_pending = false;

    while i < len {
        // Skip leading newlines, tracking whether a blank line occurred.
        let mut nl_count = 0;
        while i < len && tokens[i].kind == TokenKind::Newline {
            nl_count += 1;
            i += 1;
        }
        if nl_count >= 2 {
            blank_line_pending = true;
        }
        if i >= len {
            break;
        }

        // Collect standalone leading comments (and inner doc comments at file top).
        if tokens[i].kind.is_comment() {
            if is_top_level
                && tokens[i].kind == TokenKind::InnerDocComment
                && items.iter().all(|it: &FormattedItem<'_>| it.is_inner_doc_only)
                && pending_comments.is_empty()
            {
                let start = i;
                i += 1;
                items.push(FormattedItem {
                    leading_comments: Vec::new(),
                    tokens: &tokens[start..i],
                    is_bind: false,
                    is_inner_doc_only: true,
                    had_blank_line_before: blank_line_pending,
                });
                blank_line_pending = false;
                continue;
            }
            pending_comments.push(LeadingComment {
                token: &tokens[i],
                had_blank_line_before: blank_line_pending,
            });
            blank_line_pending = false;
            i += 1;
            continue;
        }

        // Start of an actual code item.
        let item_start = i;
        let first_kind = tokens[i].kind;
        let is_bind = first_kind == TokenKind::KwBind;
        let had_blank = blank_line_pending;
        blank_line_pending = false;

        let mut paren_depth: usize = 0;
        let mut bracket_depth: usize = 0;
        let mut brace_depth: usize = 0;
        let mut can_term = false;

        while i < len {
            let tok = &tokens[i];
            match tok.kind {
                TokenKind::LParen => {
                    paren_depth += 1;
                    can_term = false;
                    i += 1;
                }
                TokenKind::RParen => {
                    paren_depth = paren_depth.saturating_sub(1);
                    can_term = true;
                    i += 1;
                }
                TokenKind::LBracket => {
                    bracket_depth += 1;
                    can_term = false;
                    i += 1;
                }
                TokenKind::RBracket => {
                    bracket_depth = bracket_depth.saturating_sub(1);
                    can_term = true;
                    i += 1;
                }
                TokenKind::LBrace => {
                    brace_depth += 1;
                    can_term = false;
                    i += 1;
                }
                TokenKind::RBrace => {
                    brace_depth = brace_depth.saturating_sub(1);
                    can_term = true;
                    i += 1;
                }
                TokenKind::Newline => {
                    if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 && can_term {
                        // Look ahead to the next non-trivia token to check T_cont.
                        let next_code = next_non_trivia(tokens, i + 1);
                        let continues = match next_code {
                            Some(nt) => {
                                nt.kind.is_asi_cont(&nt.text)
                                    || (first_kind == TokenKind::KwType
                                        && nt.kind == TokenKind::Pipe)
                            }
                            None => false,
                        };
                        if !continues {
                            // End of item (do not include the terminating newline).
                            break;
                        }
                    }
                    i += 1;
                }
                k if k.is_comment() => {
                    // Trailing comment on the same line stays attached to this item.
                    // If it's after a newline (inside a multi-line expression), it also stays
                    // inside this item unless the item already terminated above.
                    i += 1;
                }
                k => {
                    // If at depth 0, a new top-level declaration keyword after a `}` or
                    // complete item on the same line (rare) stays governed by newlines,
                    // while `can_term` tracks T_end.
                    can_term = k.is_asi_end();
                    i += 1;
                }
            }
        }

        // Trim any trailing newlines from the item slice.
        let mut item_end = i;
        while item_end > item_start && tokens[item_end - 1].kind == TokenKind::Newline {
            item_end -= 1;
        }

        let leading = std::mem::take(&mut pending_comments);
        items.push(FormattedItem {
            leading_comments: leading,
            tokens: &tokens[item_start..item_end],
            is_bind,
            is_inner_doc_only: false,
            had_blank_line_before: had_blank,
        });
    }

    (items, pending_comments)
}

fn next_non_trivia(tokens: &[Token], mut idx: usize) -> Option<&Token> {
    while idx < tokens.len() {
        if !tokens[idx].kind.is_trivia() {
            return Some(&tokens[idx]);
        }
        idx += 1;
    }
    None
}

/// Formats a single logical item (top-level declaration or block statement) into a `Doc`.
fn format_item_tokens(tokens: &[Token], cfg: &FormatConfig) -> Doc {
    if tokens.len() == 1 && tokens[0].kind.is_comment() {
        return Doc::text(tokens[0].text.clone());
    }
    let body = format_token_sequence(tokens, cfg, true);
    Doc::group(body)
}

/// Formats a flat or nested token sequence into a `Doc`.
/// When `allow_cont_breaks` is true, continuation binary operators (`|>`, `&&`, `||`,
/// `??`, `==>`, `<==>`) at depth 0 get `Indent(indent_width, Line)` break points.
fn format_token_sequence(tokens: &[Token], cfg: &FormatConfig, allow_cont_breaks: bool) -> Doc {
    let mut parts: Vec<Doc> = Vec::new();
    let mut i = 0;
    let len = tokens.len();

    let mut prev_code: Option<&Token> = None;
    let mut prev_prev_code: Option<&Token> = None;
    let mut generic_depth: usize = 0;
    let mut in_lambda_params = false;
    let mut cont_indent_active = false;
    let mut cont_parts: Vec<Doc> = Vec::new();

    let indent_w = cfg.indent_width as i32;

    while i < len {
        let tok = &tokens[i];

        if tok.kind == TokenKind::Newline {
            i += 1;
            continue;
        }

        if tok.kind.is_comment() {
            // Check if this comment is trailing (same line as previous token) or standalone.
            let same_line_as_prev = i > 0 && tokens[i - 1].kind != TokenKind::Newline;
            let target = if cont_indent_active {
                &mut cont_parts
            } else {
                &mut parts
            };
            if same_line_as_prev && prev_code.is_some() {
                target.push(Doc::text(" "));
            }
            target.push(Doc::text(tok.text.clone()));
            // If more non-newline tokens follow in this sequence, emit HardLine so
            // the comment never swallows subsequent code (`WillBreak = true`).
            if has_more_non_newline(tokens, i + 1) {
                target.push(Doc::hard_line());
            }
            i += 1;
            continue;
        }

        // Handle delimited groups: `(...)`, `[...]`, `{...}`
        match tok.kind {
            TokenKind::LParen | TokenKind::LBracket => {
                let close_kind = if tok.kind == TokenKind::LParen {
                    TokenKind::RParen
                } else {
                    TokenKind::RBracket
                };
                let close_idx = find_matching_delim(tokens, i, tok.kind, close_kind);
                let target = if cont_indent_active {
                    &mut cont_parts
                } else {
                    &mut parts
                };
                if needs_space_before(
                    prev_code,
                    prev_prev_code,
                    tok,
                    generic_depth,
                    in_lambda_params,
                ) {
                    target.push(Doc::text(" "));
                }
                let inner = &tokens[i + 1..close_idx];
                let open_str = if tok.kind == TokenKind::LParen {
                    "("
                } else {
                    "["
                };
                let close_str = if tok.kind == TokenKind::LParen {
                    ")"
                } else {
                    "]"
                };
                target.push(format_delimited_list(open_str, close_str, inner, cfg));
                prev_prev_code = prev_code;
                prev_code = Some(&tokens[close_idx]);
                i = close_idx + 1;
                continue;
            }
            TokenKind::LBrace => {
                let close_idx =
                    find_matching_delim(tokens, i, TokenKind::LBrace, TokenKind::RBrace);
                let inner = &tokens[i + 1..close_idx];
                let is_import_braces = matches!(prev_code.map(|t| t.kind), Some(TokenKind::Dot));
                let target = if cont_indent_active {
                    &mut cont_parts
                } else {
                    &mut parts
                };
                if !is_import_braces
                    && needs_space_before(
                        prev_code,
                        prev_prev_code,
                        tok,
                        generic_depth,
                        in_lambda_params,
                    )
                {
                    target.push(Doc::text(" "));
                }
                target.push(format_brace_block(inner, is_import_braces, cfg));
                prev_prev_code = prev_code;
                prev_code = Some(&tokens[close_idx]);
                i = close_idx + 1;
                continue;
            }
            _ => {}
        }

        // Track generic `< ... >` depth.
        if tok.kind == TokenKind::Lt && is_generic_open(prev_code, prev_prev_code) {
            let target = if cont_indent_active {
                &mut cont_parts
            } else {
                &mut parts
            };
            // No space before `<` in generic position (`Decimal<2>`, `fn foo<T>`, `.<T>`).
            target.push(Doc::text("<"));
            generic_depth += 1;
            prev_prev_code = prev_code;
            prev_code = Some(tok);
            i += 1;
            continue;
        }
        if generic_depth > 0 && tok.kind == TokenKind::Gt {
            let target = if cont_indent_active {
                &mut cont_parts
            } else {
                &mut parts
            };
            target.push(Doc::text(">"));
            generic_depth -= 1;
            prev_prev_code = prev_code;
            prev_code = Some(tok);
            i += 1;
            continue;
        }
        if generic_depth >= 2 && tok.kind == TokenKind::Shr {
            let target = if cont_indent_active {
                &mut cont_parts
            } else {
                &mut parts
            };
            target.push(Doc::text(">>"));
            generic_depth -= 2;
            prev_prev_code = prev_code;
            prev_code = Some(tok);
            i += 1;
            continue;
        }

        // Track lambda `|params|` delimiters vs bitwise OR `a | b` vs sum-type `| Variant`.
        if tok.kind == TokenKind::Pipe {
            if in_lambda_params {
                let target = if cont_indent_active {
                    &mut cont_parts
                } else {
                    &mut parts
                };
                target.push(Doc::text("|"));
                in_lambda_params = false;
                prev_prev_code = prev_code;
                prev_code = Some(tok);
                i += 1;
                continue;
            } else if is_lambda_open(tokens, i, prev_code) {
                let target = if cont_indent_active {
                    &mut cont_parts
                } else {
                    &mut parts
                };
                if needs_space_before(prev_code, prev_prev_code, tok, generic_depth, false) {
                    target.push(Doc::text(" "));
                }
                target.push(Doc::text("|"));
                in_lambda_params = true;
                prev_prev_code = prev_code;
                prev_code = Some(tok);
                i += 1;
                continue;
            }
        }

        // Continuation break point before `|>`, `&&`, `||`, `??`, `==>`, `<==>`.
        if allow_cont_breaks
            && generic_depth == 0
            && tok.kind.is_breakable_cont_op()
            && (tok.kind != TokenKind::OrOr
                || prev_code.is_some_and(|p| p.kind.is_value_end()))
        {
            if !cont_indent_active {
                cont_indent_active = true;
            }
            cont_parts.push(Doc::line());
            cont_parts.push(Doc::text(tok.text.clone()));
            prev_prev_code = prev_code;
            prev_code = Some(tok);
            i += 1;
            continue;
        }

        // Standard token emission with canonical spacing.
        let target = if cont_indent_active {
            &mut cont_parts
        } else {
            &mut parts
        };

        // Don't emit leading space right after a HardLine (e.g. after an inline comment).
        let just_broke = matches!(target.last(), Some(Doc::HardLine));
        if !just_broke
            && needs_space_before(
                prev_code,
                prev_prev_code,
                tok,
                generic_depth,
                in_lambda_params,
            )
        {
            target.push(Doc::text(" "));
        }
        target.push(Doc::text(tok.text.clone()));

        prev_prev_code = prev_code;
        prev_code = Some(tok);
        i += 1;
    }

    if cont_indent_active {
        parts.push(Doc::indent(indent_w, Doc::concat(cont_parts)));
    }

    Doc::concat(parts)
}

/// Formats a `(...)` or `[...]` delimited list as a Wadler-Lindig `Group` that wraps
/// cleanly on commas when exceeding `max_width` (or when containing a `//` comment).
fn format_delimited_list(open: &str, close: &str, inner: &[Token], cfg: &FormatConfig) -> Doc {
    let has_content = inner.iter().any(|t| t.kind != TokenKind::Newline);
    if !has_content {
        return Doc::text(format!("{open}{close}"));
    }

    let indent_w = cfg.indent_width as i32;
    let segments = split_by_top_level_comma(inner);

    if segments.len() == 1 && !inner.iter().any(|t| t.kind.is_comment()) {
        // Single expression inside `(...)` or `[...]`: keep tight without extra inner breaks
        // unless it has a trailing comma.
        let seg = &segments[0];
        let mut inner_docs = vec![format_token_sequence(seg.tokens, cfg, true)];
        if seg.has_comma {
            inner_docs.push(Doc::text(","));
        }
        if let Some(c) = seg.trailing_comment {
            inner_docs.push(Doc::text(" "));
            inner_docs.push(Doc::text(c.text.clone()));
        }
        return Doc::group(Doc::concat(vec![
            Doc::text(open),
            Doc::indent(
                indent_w,
                Doc::concat(vec![Doc::soft_line(), Doc::concat(inner_docs)]),
            ),
            Doc::soft_line(),
            Doc::text(close),
        ]));
    }

    let mut body_parts: Vec<Doc> = Vec::new();
    for (idx, seg) in segments.iter().enumerate() {
        if idx > 0 {
            body_parts.push(Doc::line());
        }
        if !seg.tokens.is_empty() {
            body_parts.push(format_token_sequence(seg.tokens, cfg, true));
        }
        if seg.has_comma {
            body_parts.push(Doc::text(","));
        }
        if let Some(c) = seg.trailing_comment {
            body_parts.push(Doc::text(" "));
            body_parts.push(Doc::text(c.text.clone()));
        }
    }

    Doc::group(Doc::concat(vec![
        Doc::text(open),
        Doc::indent(
            indent_w,
            Doc::concat(vec![Doc::soft_line(), Doc::concat(body_parts)]),
        ),
        Doc::soft_line(),
        Doc::text(close),
    ]))
}

/// Formats a `{ ... }` block:
/// - Import brace lists (`bind std.{a, b}`): comma-separated `Group` (no inner spaces when flat).
/// - Sum type bodies (`{ | #1 A | #2 B }`): `Group` breaking before each `|`.
/// - Comma-separated struct/record literals (`{ x: 1, y: 2 }`): comma-separated `Group` (spaces when flat).
/// - Standard blocks / records / ports / match bodies: multi-line indented items.
fn format_brace_block(inner: &[Token], is_import_braces: bool, cfg: &FormatConfig) -> Doc {
    let has_content = inner.iter().any(|t| t.kind != TokenKind::Newline);
    if !has_content {
        return Doc::text("{}");
    }

    let indent_w = cfg.indent_width as i32;

    if is_import_braces {
        return format_delimited_list("{", "}", inner, cfg);
    }

    // Check if this is a sum type body starting with `|`.
    if let Some(first_code) = inner.iter().find(|t| !t.kind.is_trivia())
        && first_code.kind == TokenKind::Pipe
    {
        return format_sum_type_braces(inner, cfg);
    }

    // Check if this is a comma-separated inline brace list (e.g., struct literal `{ x: 1, y: 2 }`).
    if has_top_level_comma(inner) {
        let segments = split_by_top_level_comma(inner);
        let mut body_parts = Vec::new();
        for (idx, seg) in segments.iter().enumerate() {
            if idx > 0 {
                body_parts.push(Doc::line());
            }
            if !seg.tokens.is_empty() {
                body_parts.push(format_token_sequence(seg.tokens, cfg, true));
            }
            if seg.has_comma {
                body_parts.push(Doc::text(","));
            }
            if let Some(c) = seg.trailing_comment {
                body_parts.push(Doc::text(" "));
                body_parts.push(Doc::text(c.text.clone()));
            }
        }
        return Doc::group(Doc::concat(vec![
            Doc::text("{"),
            Doc::indent(
                indent_w,
                Doc::concat(vec![Doc::line(), Doc::concat(body_parts)]),
            ),
            Doc::line(),
            Doc::text("}"),
        ]));
    }

    // Standard multi-line block `{ stmt1 \n stmt2 }`.
    let (items, dangling) = split_into_items(inner, false);
    let mut block_parts: Vec<Doc> = Vec::new();

    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            block_parts.push(Doc::hard_line());
            if item.had_blank_line_before {
                block_parts.push(Doc::hard_line());
            }
        }
        emit_leading_comments(&mut block_parts, &item.leading_comments, false);
        if !item.tokens.is_empty() {
            block_parts.push(format_item_tokens(item.tokens, cfg));
        }
    }

    if !dangling.is_empty() {
        if !block_parts.is_empty() {
            block_parts.push(Doc::hard_line());
            if dangling[0].had_blank_line_before {
                block_parts.push(Doc::hard_line());
            }
        }
        emit_leading_comments(&mut block_parts, &dangling, true);
    }

    Doc::concat(vec![
        Doc::text("{"),
        Doc::indent(
            indent_w,
            Doc::concat(vec![Doc::hard_line(), Doc::concat(block_parts)]),
        ),
        Doc::hard_line(),
        Doc::text("}"),
    ])
}

/// Formats a sum type `{ | #1 Pending | #2 Paid(Decimal<2>) | #3 _ }` as a `Group`.
fn format_sum_type_braces(inner: &[Token], cfg: &FormatConfig) -> Doc {
    let indent_w = cfg.indent_width as i32;
    let mut variants: Vec<&[Token]> = Vec::new();
    let mut depth: usize = 0;
    let mut start = 0;

    // Skip leading newlines.
    while start < inner.len() && inner[start].kind == TokenKind::Newline {
        start += 1;
    }

    let mut cur_start = start;
    let mut i = start;
    while i < inner.len() {
        match inner[i].kind {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                depth = depth.saturating_sub(1);
            }
            TokenKind::Pipe if depth == 0 && i > cur_start => {
                let mut seg_end = i;
                while seg_end > cur_start && inner[seg_end - 1].kind == TokenKind::Newline {
                    seg_end -= 1;
                }
                if seg_end > cur_start {
                    variants.push(&inner[cur_start..seg_end]);
                }
                cur_start = i;
            }
            _ => {}
        }
        i += 1;
    }
    let mut seg_end = inner.len();
    while seg_end > cur_start && inner[seg_end - 1].kind == TokenKind::Newline {
        seg_end -= 1;
    }
    if seg_end > cur_start {
        variants.push(&inner[cur_start..seg_end]);
    }

    let mut body_parts = Vec::new();
    for (idx, var_tokens) in variants.iter().enumerate() {
        if idx > 0 {
            body_parts.push(Doc::line());
        }
        body_parts.push(format_token_sequence(var_tokens, cfg, false));
    }

    Doc::group(Doc::concat(vec![
        Doc::text("{"),
        Doc::indent(
            indent_w,
            Doc::concat(vec![Doc::line(), Doc::concat(body_parts)]),
        ),
        Doc::line(),
        Doc::text("}"),
    ]))
}

// ============================================================================
// Spacing & Delimiter Helpers
// ============================================================================

fn has_more_non_newline(tokens: &[Token], mut idx: usize) -> bool {
    while idx < tokens.len() {
        if tokens[idx].kind != TokenKind::Newline {
            return true;
        }
        idx += 1;
    }
    false
}

fn find_matching_delim(
    tokens: &[Token],
    open_idx: usize,
    open_kind: TokenKind,
    close_kind: TokenKind,
) -> usize {
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        if tok.kind == open_kind {
            depth += 1;
        } else if tok.kind == close_kind {
            depth -= 1;
            if depth == 0 {
                return idx;
            }
        }
    }
    tokens.len().saturating_sub(1)
}

fn has_top_level_comma(tokens: &[Token]) -> bool {
    let mut depth = 0usize;
    for tok in tokens {
        match tok.kind {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                depth = depth.saturating_sub(1);
            }
            TokenKind::Comma if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

struct CommaSegment<'a> {
    tokens: &'a [Token],
    has_comma: bool,
    trailing_comment: Option<&'a Token>,
}

fn split_by_top_level_comma<'a>(tokens: &'a [Token]) -> Vec<CommaSegment<'a>> {
    let mut result = Vec::new();
    let mut depth = 0usize;
    let mut seg_start = 0;
    let mut idx = 0;

    while idx < tokens.len() {
        match tokens[idx].kind {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                depth += 1;
                idx += 1;
            }
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                depth = depth.saturating_sub(1);
                idx += 1;
            }
            TokenKind::Comma if depth == 0 => {
                let seg_tokens = trim_newlines(&tokens[seg_start..idx]);
                // Spec §7.1: a comment on the same physical line immediately after `,`
                // is a trailing comment attached to this item, not leading on the next.
                let trailing_comment = if idx + 1 < tokens.len() && tokens[idx + 1].kind.is_comment()
                {
                    let c = &tokens[idx + 1];
                    idx += 2;
                    Some(c)
                } else {
                    idx += 1;
                    None
                };
                result.push(CommaSegment {
                    tokens: seg_tokens,
                    has_comma: true,
                    trailing_comment,
                });
                seg_start = idx;
            }
            _ => {
                idx += 1;
            }
        }
    }

    let tail = trim_newlines(&tokens[seg_start..]);
    if !tail.is_empty() || result.is_empty() {
        result.push(CommaSegment {
            tokens: tail,
            has_comma: false,
            trailing_comment: None,
        });
    }

    result
}

fn trim_newlines(tokens: &[Token]) -> &[Token] {
    let mut start = 0;
    let mut end = tokens.len();
    while start < end && tokens[start].kind == TokenKind::Newline {
        start += 1;
    }
    while end > start && tokens[end - 1].kind == TokenKind::Newline {
        end -= 1;
    }
    &tokens[start..end]
}

fn is_generic_open(prev: Option<&Token>, prev_prev: Option<&Token>) -> bool {
    let Some(p) = prev else {
        return false;
    };
    match p.kind {
        // Explicit call-site generic args: `.<T>`
        TokenKind::Dot => true,
        // Nominal type / port / unit generic: `Decimal<2>`, `Array<U8, 32>`, `type Foo<T>`
        TokenKind::UpperIdent => true,
        // Function declaration generic: `fn foo<T>(...)`
        TokenKind::LowerIdent => matches!(prev_prev.map(|t| t.kind), Some(TokenKind::KwFn)),
        _ => false,
    }
}

fn is_lambda_open(tokens: &[Token], pipe_idx: usize, prev: Option<&Token>) -> bool {
    // Only open a lambda if preceded by expression-start context (not a value or `type ... =`).
    let can_start_expr = match prev {
        None => true,
        Some(p) => matches!(
            p.kind,
            TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::Comma
                | TokenKind::Colon
                | TokenKind::Eq
                | TokenKind::Arrow
                | TokenKind::PipeGt
                | TokenKind::QQuestion
                | TokenKind::KwBind
                | TokenKind::KwBreak
        ),
    };
    if !can_start_expr {
        return false;
    }
    // Look ahead for a closing `|` on simple parameter tokens (identifiers, `:`, `,`, types).
    let mut i = pipe_idx + 1;
    while i < tokens.len() {
        match tokens[i].kind {
            TokenKind::Pipe => return true,
            TokenKind::LowerIdent
            | TokenKind::UpperIdent
            | TokenKind::Underscore
            | TokenKind::Colon
            | TokenKind::Comma
            | TokenKind::Lt
            | TokenKind::Gt
            | TokenKind::Question => i += 1,
            _ => return false,
        }
    }
    false
}

fn is_unary_minus(prev: Option<&Token>) -> bool {
    match prev {
        None => true,
        Some(p) => !p.kind.is_value_end(),
    }
}

fn needs_space_before(
    prev: Option<&Token>,
    prev_prev: Option<&Token>,
    curr: &Token,
    generic_depth: usize,
    in_lambda_params: bool,
) -> bool {
    let Some(p) = prev else {
        return false;
    };

    // Never put a space after opening delimiters, `.`, `..`, `..=`, `#`, unary `!`/`~`,
    // or opening `<` in generic lists, or opening `|` of lambda params.
    match p.kind {
        TokenKind::LParen
        | TokenKind::LBracket
        | TokenKind::Dot
        | TokenKind::DotDot
        | TokenKind::DotDotEq
        | TokenKind::Hash
        | TokenKind::Bang
        | TokenKind::Tilde => return false,
        TokenKind::Lt if generic_depth > 0 => return false,
        TokenKind::Pipe if in_lambda_params => return false,
        TokenKind::Minus if is_unary_minus(prev_prev) => return false,
        _ => {}
    }

    // Never put a space before closing delimiters, `,`, `:`, `.`, `..`, `..=`, `?`.
    match curr.kind {
        TokenKind::RParen
        | TokenKind::RBracket
        | TokenKind::Comma
        | TokenKind::Colon
        | TokenKind::Dot
        | TokenKind::DotDot
        | TokenKind::DotDotEq
        | TokenKind::Question => return false,
        TokenKind::LParen => {
            // No space before `(` for function calls, constructors, fn decls, generic calls.
            return !matches!(
                p.kind,
                TokenKind::LowerIdent
                    | TokenKind::UpperIdent
                    | TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::Gt
                    | TokenKind::Shr
            );
        }
        TokenKind::LBracket => {
            // No space before `[` for indexing `arr[i]`.
            return !matches!(
                p.kind,
                TokenKind::LowerIdent
                    | TokenKind::UpperIdent
                    | TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::Question
            );
        }
        _ => {}
    }

    // Space after `,`, `:`, binary operators, keywords, `|`, `}`, etc.
    if matches!(
        p.kind,
        TokenKind::Comma
            | TokenKind::Colon
            | TokenKind::Pipe
            | TokenKind::RBrace
            | TokenKind::Minus
            | TokenKind::Lt
            | TokenKind::Gt
    ) || p.kind.is_spaced_binary_op()
        || p.kind.is_keyword()
    {
        return true;
    }

    // Space before `{`, binary operators, `|`, `-`, `<`, `>`, keywords, identifiers, literals.
    if curr.kind == TokenKind::LBrace
        || curr.kind.is_spaced_binary_op()
        || matches!(
            curr.kind,
            TokenKind::Pipe | TokenKind::Minus | TokenKind::Lt | TokenKind::Gt
        )
        || curr.kind.is_keyword()
        || matches!(
            curr.kind,
            TokenKind::LowerIdent
                | TokenKind::UpperIdent
                | TokenKind::Underscore
                | TokenKind::IntLit
                | TokenKind::DecLit
                | TokenKind::UnitLit
                | TokenKind::StringLit
                | TokenKind::Hash
                | TokenKind::Bang
                | TokenKind::Tilde
        )
    {
        // Except: `fn foo` has space (handled above), `OrderState.Pending` had `.` (handled above).
        // `foo(x)` had `LParen` (handled above).
        return true;
    }

    false
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_ir_will_break_propagation() {
        let flat = Doc::group(Doc::concat(vec![
            Doc::text("a"),
            Doc::line(),
            Doc::text("b"),
        ]));
        assert!(!flat.will_break());
        assert_eq!(flat.render(&FormatConfig::default()), "a b");

        // Line comment forces WillBreak upward through nested Groups.
        let with_comment = Doc::group(Doc::indent(
            2,
            Doc::group(Doc::concat(vec![
                Doc::text("a"),
                Doc::text(" // keep me safe"),
                Doc::hard_line(),
                Doc::text("b"),
            ])),
        ));
        assert!(with_comment.will_break());
        let rendered = with_comment.render(&FormatConfig {
            max_width: 200,
            indent_width: 2,
        });
        assert_eq!(rendered, "a // keep me safe\n  b");
    }

    #[test]
    fn doc_ir_wraps_at_max_width() {
        let doc = Doc::group(Doc::concat(vec![
            Doc::text("call("),
            Doc::indent(
                2,
                Doc::concat(vec![
                    Doc::soft_line(),
                    Doc::text("alpha,"),
                    Doc::line(),
                    Doc::text("beta,"),
                    Doc::line(),
                    Doc::text("gamma"),
                ]),
            ),
            Doc::soft_line(),
            Doc::text(")"),
        ]));

        let wide = doc.render(&FormatConfig {
            max_width: 80,
            indent_width: 2,
        });
        assert_eq!(wide, "call(alpha, beta, gamma)");

        let narrow = doc.render(&FormatConfig {
            max_width: 15,
            indent_width: 2,
        });
        assert_eq!(narrow, "call(\n  alpha,\n  beta,\n  gamma\n)");
    }

    #[test]
    fn formats_spec_example_canonically_and_passes_triple_gate() {
        let messy = "\
type   OrderState={|#1 Pending|#2 Paid(Decimal<2>)|#3 _}
fn   settle( s:OrderState , cap : Ledger )->Outcome4   by  Ledger {
    always chk:s!=OrderState.Pending
  within GasBudget( 1000 ){cap.commit(s)}
}
";
        let cfg = FormatConfig::default();
        let ver = verify_triple_gate(messy, &cfg).expect("triple gate must pass");
        assert!(ver.valid_output);
        assert!(ver.idempotent);
        assert!(ver.token_stream_equivalent);
        assert_eq!(ver.comment_count, 0);

        let expected = "\
type OrderState = { | #1 Pending | #2 Paid(Decimal<2>) | #3 _ }

fn settle(s: OrderState, cap: Ledger) -> Outcome4 by Ledger {
  always chk: s != OrderState.Pending
  within GasBudget(1000) {
    cap.commit(s)
  }
}
";
        assert_eq!(ver.formatted, expected);
    }

    #[test]
    fn preserves_all_three_comment_kinds_and_prevents_swallowing() {
        let src = "\
//! Module doc for ledger settlement
//! Second module doc line
/// Settles an order cleanly
fn settle(
  s: OrderState, // trailing comment inside params
  cap: Ledger
) -> Outcome4 by Ledger {
  // leading comment inside block
  always chk: s != OrderState.Pending // inline invariant note
  cap.commit(s)
  // dangling comment at end of block
}
// dangling file comment
";
        let cfg = FormatConfig {
            max_width: 120,
            indent_width: 2,
        };
        let ver = verify_triple_gate(src, &cfg).expect("triple gate must pass with comments");
        assert_eq!(ver.comment_count, 8);

        // Parameter list MUST stay broken because of `// trailing comment inside params`
        // even though max_width is 120 (WillBreak invariant).
        assert!(ver.formatted.contains("s: OrderState, // trailing comment inside params\n"));
        assert!(ver.formatted.contains("//! Module doc for ledger settlement\n//! Second module doc line\n\n/// Settles an order cleanly\n"));
        assert!(ver.formatted.contains("// dangling comment at end of block\n}"));
        assert!(ver.formatted.ends_with("// dangling file comment\n"));
    }

    #[test]
    fn wraps_long_params_and_pipelines_at_max_width_idempotently() {
        let src = "\
bind std.ledger.{AccountId, Outcome4}
bind std.math.Decimal
fn transfer(from: AccountId, to: AccountId, amount: Decimal<2>, memo: String) -> Outcome4 by Ledger {
  always positive: amount > 0
  bind res = from |> validate_account |> debit(amount)? |> credit(to, amount)?
  res
}
";
        let narrow = FormatConfig {
            max_width: 52,
            indent_width: 2,
        };
        let ver = verify_triple_gate(src, &narrow).expect("narrow wrap must pass triple gate");
        assert!(ver.idempotent);
        assert!(ver.token_stream_equivalent);

        // Parameter list wraps across lines.
        assert!(ver.formatted.contains("fn transfer(\n  from: AccountId,\n"));
        // Pipeline wraps before `|>` (ASI-safe T_cont).
        assert!(ver.formatted.contains("\n    |> validate_account\n"));
        // Consecutive binds stay grouped, followed by blank line before fn.
        assert!(ver.formatted.contains("bind std.ledger.{AccountId, Outcome4}\nbind std.math.Decimal\n\nfn transfer"));
    }

    #[test]
    fn rejects_forbidden_surface_debt_and_cr() {
        let cfg = FormatConfig::default();

        assert!(matches!(
            format_source("bind x = 1;\n", &cfg),
            Err(FormatError::ForbiddenSemicolon { .. })
        ));
        assert!(matches!(
            format_source("bind x = 1\r\n", &cfg),
            Err(FormatError::CarriageReturn { .. })
        ));
        assert!(matches!(
            format_source("@inline fn f() {}\n", &cfg),
            Err(FormatError::ForbiddenAt { .. })
        ));
        assert!(matches!(
            format_source("/* block */ fn f() {}\n", &cfg),
            Err(FormatError::ForbiddenBlockComment { .. })
        ));
        assert!(matches!(
            format_source("bind x = a?.b\n", &cfg),
            Err(FormatError::ForbiddenOptChain { .. })
        ));
        assert!(matches!(
            format_source("bind __secret = 1\n", &cfg),
            Err(FormatError::DoubleUnderscoreIdent { .. })
        ));
        assert!(matches!(
            format_source("bind x = \u{202E}1\n", &cfg),
            Err(FormatError::BidiControl { .. })
        ));
        assert!(matches!(
            format_source("fn f(x: Int {\n", &cfg),
            Err(FormatError::UnbalancedDelimiter { .. })
        ));
    }

    #[test]
    fn handles_lambdas_unary_minus_ranges_units_and_strings() {
        let src = "\
fn demo(xs: [Int]) -> Int {
  bind neg = -42
  bind delay = 50ms
  bind msg = \"total=\\{xs.len()}\"
  bind r = 0..10 |> map(|x| x + 1)
  bind z = run(|| -1)
  when neg < 0 {
    neg
  } else {
    0
  }
}
";
        let cfg = FormatConfig::default();
        let ver = verify_triple_gate(src, &cfg).expect("complex syntax must pass triple gate");
        assert!(ver.formatted.contains("bind neg = -42"));
        assert!(ver.formatted.contains("bind delay = 50ms"));
        assert!(ver.formatted.contains("bind msg = \"total=\\{xs.len()}\""));
        assert!(ver.formatted.contains("0..10 |> map(|x| x + 1)"));
        assert!(ver.formatted.contains("run(|| -1)"));
        assert!(ver.formatted.contains("} else {"));
    }

    #[test]
    fn empty_and_whitespace_only_inputs() {
        let cfg = FormatConfig::default();
        assert_eq!(format_source("", &cfg).unwrap(), "");
        assert_eq!(format_source("   \n\n  \t \n", &cfg).unwrap(), "");
        let ver = verify_triple_gate("  \n", &cfg).unwrap();
        assert_eq!(ver.formatted, "");
        assert_eq!(ver.code_token_count, 0);
        assert_eq!(ver.comment_count, 0);
    }

    #[test]
    fn sum_type_wraps_on_width_and_comment_will_break() {
        let src = "type OrderState = { | #1 Pending | #2 Paid(Decimal<2>) | #3 _ }\n";
        let narrow = FormatConfig {
            max_width: 35,
            indent_width: 2,
        };
        let ver = verify_triple_gate(src, &narrow).expect("narrow sum type must pass");
        assert_eq!(
            ver.formatted,
            "type OrderState = {\n  | #1 Pending\n  | #2 Paid(Decimal<2>)\n  | #3 _\n}\n"
        );

        let commented = "type OrderState = { | #1 Pending // initial\n | #2 Paid(Decimal<2>) }\n";
        let wide = FormatConfig {
            max_width: 200,
            indent_width: 2,
        };
        let ver2 = verify_triple_gate(commented, &wide).expect("commented sum type must pass");
        assert!(ver2.formatted.contains("| #1 Pending // initial\n  | #2 Paid(Decimal<2>)"));
    }

    #[test]
    fn ports_units_matches_loops_and_nested_generics_idempotent_across_widths() {
        let src = "\
//! Core domain module
bind std.io.{Read, Write}

unit Usd = Decimal<2> by Eq, Ord

port Ledger {
  /// Commits a settled order
  fn commit(order: Option<Option<OrderState>>) -> Outcome4
}

fn process(items: [Int], limit: Int) -> Int? {
  keep bounded: limit >= 0
  never negative: limit < 0
  check sanity: limit >= 0 ==> true
  for item in items {
    when item > limit {
      break item
    } else {
      continue
    }
  }
}

fn classify(x: Int) -> String {
  match x {
    0 -> \"zero\"
    _ -> decide \"handle nonzero\"
  }
}
";
        for width in [28, 40, 60, 80, 100, 140] {
            let cfg = FormatConfig {
                max_width: width,
                indent_width: 2,
            };
            let ver = verify_triple_gate(src, &cfg)
                .unwrap_or_else(|e| panic!("triple gate failed at width {width}: {e}"));
            assert!(ver.valid_output);
            assert!(ver.idempotent);
            assert!(ver.token_stream_equivalent);
            assert!(ver.formatted.contains("Option<Option<OrderState>>"));
        }
    }
}
