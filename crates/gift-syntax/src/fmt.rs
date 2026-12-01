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

// --- Configuration & Error Types ---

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
        Self { max_width: 100, indent_width: 2 }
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
    NotIdempotent { first_pass: String, second_pass: String },
    /// Triple-Gate 3 failure: non-whitespace code token stream diverged.
    TokenStreamMismatch { index: usize, expected: String, actual: String },
    /// Triple-Gate 3 failure: comment stream diverged in count or content.
    CommentMismatch { expected_count: usize, actual_count: usize },
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NullByte { offset } => write!(f, "NUL byte at offset {offset}"),
            Self::BidiControl { offset, ch } => {
                write!(f, "E-LEX-BIDI: forbidden Bidi control U+{:04X} at offset {offset}", *ch as u32)
            }
            Self::CarriageReturn { offset } => write!(f, "E-LEX-CR: forbidden carriage return at offset {offset}"),
            Self::ForbiddenSemicolon { offset } => write!(f, "E-LEX-NO-SEMI: forbidden ';' at offset {offset}"),
            Self::ForbiddenAt { offset } => write!(f, "E-LEX-NO-AT: forbidden '@' at offset {offset}"),
            Self::ForbiddenBlockComment { offset } => write!(f, "E-LEX-NO-BLOCK-COMMENT: forbidden '/*' at offset {offset}"),
            Self::ForbiddenOptChain { offset } => write!(f, "E-LEX-NO-OPT-CHAIN: forbidden '?.' at offset {offset}"),
            Self::DoubleUnderscoreIdent { offset, text } => {
                write!(f, "E-LEX-DOUBLE-UNDERSCORE: forbidden identifier '{text}' at offset {offset}")
            }
            Self::UnterminatedString { offset } => write!(f, "unterminated string literal starting at offset {offset}"),
            Self::UnexpectedChar { offset, ch } => write!(f, "unexpected character '{ch}' at offset {offset}"),
            Self::UnbalancedDelimiter { offset, found } => write!(f, "unbalanced delimiter '{found}' at offset {offset}"),
            Self::NotIdempotent { .. } => write!(f, "ICE: formatter violated idempotence gate"),
            Self::TokenStreamMismatch { index, expected, actual } => {
                write!(f, "ICE: token stream mismatch at index {index}: expected '{expected}', got '{actual}'")
            }
            Self::CommentMismatch { expected_count, actual_count } => {
                write!(f, "ICE: comment conservation mismatch: expected {expected_count}, got {actual_count}")
            }
        }
    }
}

impl std::error::Error for FormatError {}

// --- Wadler-Lindig Doc IR & WillBreak Layout Engine ---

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
    /// Attempts Flat mode if `!will_break()` and it fits within `max_width`; else Break mode.
    Group(Box<Doc>),
    /// Sequential concatenation of sub-documents.
    Concat(Vec<Doc>),
}

impl Doc {
    /// Creates `Doc::Nil`.
    pub fn nil() -> Self { Self::Nil }
    /// Creates `Doc::Text`.
    pub fn text(s: impl Into<String>) -> Self { Self::Text(s.into()) }
    /// Creates `Doc::Line`.
    pub fn line() -> Self { Self::Line }
    /// Creates `Doc::SoftLine`.
    pub fn soft_line() -> Self { Self::SoftLine }
    /// Creates `Doc::HardLine`.
    pub fn hard_line() -> Self { Self::HardLine }
    /// Creates `Doc::Indent`.
    pub fn indent(delta: i32, inner: Self) -> Self { Self::Indent(delta, Box::new(inner)) }
    /// Creates `Doc::Group`.
    pub fn group(inner: Self) -> Self { Self::Group(Box::new(inner)) }
    /// Creates `Doc::Concat`.
    pub fn concat(items: Vec<Self>) -> Self { Self::Concat(items) }

    /// Returns `true` if this document MUST break (contains a `HardLine`, newline,
    /// or single-line comment `//`, `///`, `//!`).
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
enum LayoutMode { Flat, Break }

/// Renders a Wadler-Lindig `Doc` tree with `WillBreak` propagation and `max_width` fitting.
pub fn render_doc(doc: &Doc, cfg: &FormatConfig) -> String {
    let mut out = String::new();
    let mut col: usize = 0;
    let mut stack = vec![(0i32, LayoutMode::Break, doc)];

    while let Some((indent, mode, node)) = stack.pop() {
        match node {
            Doc::Nil => {}
            Doc::Text(s) => {
                out.push_str(s);
                col = match s.rfind('\n') {
                    Some(last_nl) => s[last_nl + 1..].chars().count(),
                    None => col + s.chars().count(),
                };
            }
            Doc::Line if mode == LayoutMode::Flat => { out.push(' '); col += 1; }
            Doc::SoftLine if mode == LayoutMode::Flat => {}
            Doc::Line | Doc::SoftLine | Doc::HardLine => {
                trim_trailing_horizontal_spaces(&mut out);
                out.push('\n');
                for _ in 0..indent.max(0) { out.push(' '); }
                col = indent.max(0) as usize;
            }
            Doc::Indent(delta, inner) => stack.push(((indent + *delta).max(0), mode, inner)),
            Doc::Group(inner) => {
                let remaining = (cfg.max_width as isize) - (col as isize);
                let next_mode = if !inner.will_break()
                    && fits(remaining, &stack, (indent, LayoutMode::Flat, inner))
                {
                    LayoutMode::Flat
                } else {
                    LayoutMode::Break
                };
                stack.push((indent, next_mode, inner));
            }
            Doc::Concat(items) => stack.extend(items.iter().rev().map(|item| (indent, mode, item))),
        }
    }

    trim_trailing_horizontal_spaces(&mut out);
    out
}

fn trim_trailing_horizontal_spaces(out: &mut String) {
    while out.ends_with([' ', '\t']) {
        out.pop();
    }
}

/// Lookahead width check for Wadler-Lindig `Group` flat-mode decision.
fn fits<'a>(
    mut remaining: isize,
    outer_stack: &[(i32, LayoutMode, &'a Doc)],
    candidate: (i32, LayoutMode, &'a Doc),
) -> bool {
    let mut work = Vec::with_capacity(16);
    work.push(candidate);
    let mut outer_idx = outer_stack.len();

    while remaining >= 0 {
        let (indent, mode, doc) = if let Some(item) = work.pop() {
            item
        } else if outer_idx > 0 {
            outer_idx -= 1;
            outer_stack[outer_idx]
        } else {
            return true;
        };

        match doc {
            Doc::Nil => {}
            Doc::Text(s) => {
                if s.starts_with("//") || s.contains('\n') {
                    return mode == LayoutMode::Break;
                }
                remaining -= s.chars().count() as isize;
            }
            Doc::Line if mode == LayoutMode::Flat => remaining -= 1,
            Doc::SoftLine if mode == LayoutMode::Flat => {}
            Doc::HardLine if mode == LayoutMode::Flat => return false,
            Doc::Line | Doc::SoftLine | Doc::HardLine => return true,
            Doc::Indent(delta, inner) => work.push(((indent + *delta).max(0), mode, inner)),
            Doc::Group(inner) => {
                if inner.will_break() {
                    if mode == LayoutMode::Flat { return false; }
                    work.push((indent, LayoutMode::Break, inner));
                } else {
                    work.push((indent, LayoutMode::Flat, inner));
                }
            }
            Doc::Concat(items) => work.extend(items.iter().rev().map(|item| (indent, mode, item))),
        }
    }
    false
}

// --- Self-Contained Gift Core v1.0 Lexer (21-Word Frozen Vocabulary) ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    InnerDocComment, LineComment, Newline,
    KwType, KwFn, KwBind, KwElse, KwBreak, KwTerm, KwBool, KwOther,
    UpperIdent, LowerIdent, Underscore, Literal,
    LParen, RParen, LBracket, RBracket, LBrace, RBrace,
    Comma, Colon, Dot, RangeOp, Hash, Question, UnaryOp,
    Eq, Arrow, PipeGt, QQuestion, OrOr, ContBinOp, BinOp,
    Lt, Gt, Shr, Minus, Pipe,
}

impl TokenKind {
    fn is_comment(self) -> bool { matches!(self, Self::InnerDocComment | Self::LineComment) }
    fn is_trivia(self) -> bool { self.is_comment() || self == Self::Newline }
    fn is_keyword(self) -> bool {
        matches!(
            self,
            Self::KwType | Self::KwFn | Self::KwBind | Self::KwElse
                | Self::KwBreak | Self::KwTerm | Self::KwBool | Self::KwOther
        )
    }
    fn is_asi_end(self) -> bool {
        matches!(
            self,
            Self::LowerIdent | Self::UpperIdent | Self::Underscore | Self::Literal
                | Self::KwBool | Self::KwBreak | Self::KwTerm
                | Self::RParen | Self::RBracket | Self::RBrace
                | Self::Question | Self::Gt | Self::Shr
        )
    }
    fn is_asi_cont(self, text: &str) -> bool {
        (self == Self::LowerIdent && text == "by")
            || matches!(
                self,
                Self::Dot | Self::PipeGt | Self::QQuestion | Self::KwElse
                    | Self::Arrow | Self::OrOr | Self::ContBinOp
            )
    }
    fn is_spaced_binary_op(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Arrow | Self::PipeGt | Self::QQuestion
                | Self::OrOr | Self::ContBinOp | Self::BinOp | Self::Shr
        )
    }
    fn is_breakable_cont_op(self) -> bool {
        matches!(self, Self::PipeGt | Self::QQuestion | Self::OrOr | Self::ContBinOp)
    }
    fn is_value_end(self) -> bool {
        matches!(
            self,
            Self::LowerIdent | Self::UpperIdent | Self::Underscore | Self::Literal
                | Self::KwBool | Self::RParen | Self::RBracket | Self::RBrace | Self::Question
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token { kind: TokenKind, text: String, offset: usize }

impl Token {
    fn new(kind: TokenKind, text: &str, offset: usize) -> Self {
        Self { kind, text: text.to_string(), offset }
    }
}

fn is_bidi_control(ch: char) -> bool {
    matches!(ch, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

const OTHER_KEYWORDS: &[&str] = &[
    "port", "unit", "always", "keep", "never", "when", "check", "match", "for", "within",
];

const MULTI_CHAR_OPS: &[(&str, TokenKind)] = &[
    ("<==>", TokenKind::ContBinOp), ("==>", TokenKind::ContBinOp),
    ("<<=", TokenKind::BinOp), (">>=", TokenKind::BinOp), ("..=", TokenKind::RangeOp),
    ("->", TokenKind::Arrow), ("|>", TokenKind::PipeGt), ("??", TokenKind::QQuestion),
    ("||", TokenKind::OrOr), ("&&", TokenKind::ContBinOp), ("==", TokenKind::BinOp),
    ("!=", TokenKind::BinOp), ("<=", TokenKind::BinOp), (">=", TokenKind::BinOp),
    ("..", TokenKind::RangeOp), ("<<", TokenKind::BinOp), (">>", TokenKind::Shr),
    ("+=", TokenKind::BinOp), ("-=", TokenKind::BinOp), ("*=", TokenKind::BinOp),
    ("/=", TokenKind::BinOp), ("%=", TokenKind::BinOp), ("&=", TokenKind::BinOp),
    ("|=", TokenKind::BinOp), ("^=", TokenKind::BinOp),
];

fn tokenize(src: &str) -> Result<Vec<Token>, FormatError> {
    for (offset, ch) in src.char_indices() {
        if ch == '\0' { return Err(FormatError::NullByte { offset }); }
        if ch == '\r' { return Err(FormatError::CarriageReturn { offset }); }
        if is_bidi_control(ch) { return Err(FormatError::BidiControl { offset, ch }); }
    }

    let bytes = src.as_bytes();
    let len = bytes.len();
    let (mut i, mut tokens, mut delim_stack) = (0usize, Vec::new(), Vec::new());

    while i < len {
        let start = i;
        match bytes[i] {
            b' ' | b'\t' => i += 1,
            b'\n' => { tokens.push(Token::new(TokenKind::Newline, "\n", i)); i += 1; }
            b';' => return Err(FormatError::ForbiddenSemicolon { offset: i }),
            b'@' => return Err(FormatError::ForbiddenAt { offset: i }),
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                return Err(FormatError::ForbiddenBlockComment { offset: i });
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                while i < len && bytes[i] != b'\n' { i += 1; }
                let trimmed = src[start..i].trim_end_matches([' ', '\t']);
                let kind = if trimmed.starts_with("//!") {
                    TokenKind::InnerDocComment
                } else {
                    TokenKind::LineComment
                };
                tokens.push(Token::new(kind, trimmed, start));
            }
            b'?' if i + 1 < len && bytes[i + 1] == b'.' => {
                return Err(FormatError::ForbiddenOptChain { offset: i });
            }
            b'"' => {
                i = scan_string(src, i)?;
                tokens.push(Token::new(TokenKind::Literal, &src[start..i], start));
            }
            b'0'..=b'9' => {
                i = scan_number_or_unit(src, i);
                tokens.push(Token::new(TokenKind::Literal, &src[start..i], start));
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') { i += 1; }
                let text = &src[start..i];
                if text.starts_with("__") {
                    return Err(FormatError::DoubleUnderscoreIdent { offset: start, text: text.to_string() });
                }
                tokens.push(Token::new(classify_ident_or_keyword(text), text, start));
            }
            _ => {
                let (kind, width) = match_operator_or_punct(&src[i..], start)?;
                match kind {
                    TokenKind::LParen => delim_stack.push(('(', start)),
                    TokenKind::LBracket => delim_stack.push(('[', start)),
                    TokenKind::LBrace => delim_stack.push(('{', start)),
                    TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                        let (expected, found) = match kind {
                            TokenKind::RParen => ('(', ')'),
                            TokenKind::RBracket => ('[', ']'),
                            _ => ('{', '}'),
                        };
                        if !matches!(delim_stack.pop(), Some((c, _)) if c == expected) {
                            return Err(FormatError::UnbalancedDelimiter { offset: start, found });
                        }
                    }
                    _ => {}
                }
                tokens.push(Token::new(kind, &src[start..start + width], start));
                i += width;
            }
        }
    }

    if let Some((found, offset)) = delim_stack.pop() {
        return Err(FormatError::UnbalancedDelimiter { offset, found });
    }
    Ok(tokens)
}

fn scan_string(src: &str, start: usize) -> Result<usize, FormatError> {
    let bytes = src.as_bytes();
    let (mut i, mut interp_depth) = (start + 1, 0usize);
    while i < bytes.len() {
        if interp_depth == 0 {
            match bytes[i] {
                b'\\' => {
                    if i + 1 >= bytes.len() { return Err(FormatError::UnterminatedString { offset: start }); }
                    i += 1 + src[i + 1..].chars().next().map_or(0, char::len_utf8);
                }
                b'{' => { interp_depth += 1; i += 1; }
                b'"' => return Ok(i + 1),
                _ => i += 1,
            }
        } else {
            match bytes[i] {
                b'{' => { interp_depth += 1; i += 1; }
                b'}' => { interp_depth -= 1; i += 1; }
                b'"' => i = scan_string(src, i)?,
                _ => i += 1,
            }
        }
    }
    Err(FormatError::UnterminatedString { offset: start })
}

fn scan_number_or_unit(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = start;
    if bytes[i] == b'0' && i + 1 < len {
        let radix = match bytes[i + 1] {
            b'x' | b'X' => Some(16),
            b'b' | b'B' => Some(2),
            b'o' | b'O' => Some(8),
            _ => None,
        };
        if let Some(r) = radix {
            i += 2;
            while i < len && (bytes[i] == b'_' || (bytes[i] as char).is_digit(r)) { i += 1; }
            return i;
        }
    }
    while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') { i += 1; }
    if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
        i += 1;
        while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') { i += 1; }
    }
    let mut is_float = false;
    if i < len
        && matches!(bytes[i], b'e' | b'E')
        && !bytes.get(i + 1).is_some_and(|&c| c.is_ascii_alphabetic() || c == b'_')
    {
        let mut j = i + 1;
        if j < len && matches!(bytes[j], b'+' | b'-') {
            j += 1;
        }
        let exp_start = j;
        while j < len && (bytes[j].is_ascii_digit() || bytes[j] == b'_') { j += 1; }
        if bytes[exp_start..j].iter().any(u8::is_ascii_digit) {
            i = j;
            is_float = true;
        }
    }
    if !is_float && i < len && bytes[i].is_ascii_lowercase() {
        while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') { i += 1; }
    }
    i
}

fn classify_ident_or_keyword(text: &str) -> TokenKind {
    match text {
        "_" => TokenKind::Underscore,
        "type" => TokenKind::KwType,
        "fn" => TokenKind::KwFn,
        "bind" => TokenKind::KwBind,
        "else" => TokenKind::KwElse,
        "break" => TokenKind::KwBreak,
        "continue" | "decide" => TokenKind::KwTerm,
        "true" | "false" => TokenKind::KwBool,
        _ if OTHER_KEYWORDS.contains(&text) => TokenKind::KwOther,
        _ => {
            let b = text.as_bytes();
            if b[0].is_ascii_uppercase() || (b[0] == b'_' && b.len() > 1 && b[1].is_ascii_uppercase()) {
                TokenKind::UpperIdent
            } else {
                TokenKind::LowerIdent
            }
        }
    }
}

fn match_operator_or_punct(rest: &str, offset: usize) -> Result<(TokenKind, usize), FormatError> {
    if let Some(&(op, kind)) = MULTI_CHAR_OPS.iter().find(|(op, _)| rest.starts_with(op)) {
        return Ok((kind, op.len()));
    }
    let ch = rest.chars().next().unwrap_or('\0');
    let kind = match ch {
        '(' => TokenKind::LParen, ')' => TokenKind::RParen,
        '[' => TokenKind::LBracket, ']' => TokenKind::RBracket,
        '{' => TokenKind::LBrace, '}' => TokenKind::RBrace,
        ',' => TokenKind::Comma, ':' => TokenKind::Colon, '.' => TokenKind::Dot,
        '#' => TokenKind::Hash, '?' => TokenKind::Question, '=' => TokenKind::Eq,
        '<' => TokenKind::Lt, '>' => TokenKind::Gt, '-' => TokenKind::Minus, '|' => TokenKind::Pipe,
        '!' | '~' => TokenKind::UnaryOp,
        '+' | '*' | '/' | '%' | '&' | '^' => TokenKind::BinOp,
        _ => return Err(FormatError::UnexpectedChar { offset, ch }),
    };
    Ok((kind, ch.len_utf8()))
}

// --- Structured Formatter (Tokens -> Wadler-Lindig Doc IR) ---

#[derive(Debug)]
struct FormattedItem<'a> {
    leading_comments: Vec<LeadingComment<'a>>,
    tokens: &'a [Token],
    is_bind: bool,
    is_inner_doc_only: bool,
    had_blank_line_before: bool,
}

#[derive(Debug)]
struct LeadingComment<'a> { token: &'a Token, had_blank_line_before: bool }

/// Formats Gift Core v1.0 source code canonically and deterministically.
///
/// Rejects `\r`, `;`, `@`, `/*`, `?.`, NUL, Unicode Bidi controls, double-underscore
/// identifiers, unterminated strings, and unbalanced delimiters.
pub fn format_source(src: &str, cfg: &FormatConfig) -> Result<String, FormatError> {
    let tokens = tokenize(src)?;
    if tokens.iter().all(|t| t.kind == TokenKind::Newline) {
        return Ok(String::new());
    }
    let mut rendered = render_doc(&Doc::concat(format_item_list(&tokens, true, cfg)), cfg);
    while rendered.ends_with('\n') { rendered.pop(); }
    if !rendered.is_empty() { rendered.push('\n'); }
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
    fn collect_comments(toks: &[Token]) -> Vec<&str> {
        toks.iter().filter(|t| t.kind.is_comment()).map(|t| t.text.as_str()).collect()
    }
    fn collect_code(toks: &[Token]) -> Vec<(TokenKind, &str)> {
        toks.iter().filter(|t| !t.kind.is_trivia()).map(|t| (t.kind, t.text.as_str())).collect()
    }

    let input_tokens = tokenize(src)?;
    let formatted = format_source(src, cfg)?;
    let output_tokens = tokenize(&formatted)?;

    let second_pass = format_source(&formatted, cfg)?;
    if second_pass != formatted {
        return Err(FormatError::NotIdempotent { first_pass: formatted, second_pass });
    }

    let (input_comments, output_comments) = (collect_comments(&input_tokens), collect_comments(&output_tokens));
    if input_comments != output_comments {
        return Err(FormatError::CommentMismatch {
            expected_count: input_comments.len(),
            actual_count: output_comments.len(),
        });
    }

    let (input_code, output_code) = (collect_code(&input_tokens), collect_code(&output_tokens));
    for idx in 0..input_code.len().max(output_code.len()) {
        let (a, b) = (input_code.get(idx), output_code.get(idx));
        if a != b {
            return Err(FormatError::TokenStreamMismatch {
                index: idx,
                expected: a.map_or("<EOF>", |(_, s)| *s).to_string(),
                actual: b.map_or("<EOF>", |(_, s)| *s).to_string(),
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

fn format_item_list(tokens: &[Token], is_top_level: bool, cfg: &FormatConfig) -> Vec<Doc> {
    let (items, dangling) = split_into_items(tokens, is_top_level);
    let mut parts = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            let needs_blank = if is_top_level {
                let prev = &items[idx - 1];
                if prev.is_inner_doc_only {
                    !item.is_inner_doc_only
                } else {
                    !(prev.is_bind && item.is_bind && item.leading_comments.is_empty())
                }
            } else {
                item.had_blank_line_before
            };
            push_breaks(&mut parts, needs_blank);
        }
        emit_leading_comments(&mut parts, &item.leading_comments, false);
        if !item.tokens.is_empty() {
            parts.push(format_item_tokens(item.tokens, cfg));
        }
    }
    if !dangling.is_empty() {
        if !parts.is_empty() { push_breaks(&mut parts, dangling[0].had_blank_line_before); }
        emit_leading_comments(&mut parts, &dangling, true);
    }
    parts
}

fn push_breaks(parts: &mut Vec<Doc>, blank_line: bool) {
    parts.push(Doc::hard_line());
    if blank_line { parts.push(Doc::hard_line()); }
}

fn emit_leading_comments(parts: &mut Vec<Doc>, comments: &[LeadingComment<'_>], is_dangling: bool) {
    for (idx, lc) in comments.iter().enumerate() {
        if idx > 0 { push_breaks(parts, lc.had_blank_line_before); }
        parts.push(Doc::text(lc.token.text.clone()));
    }
    if !is_dangling && !comments.is_empty() { parts.push(Doc::hard_line()); }
}

/// Splits tokens (file level or `{ ... }` block) into logical items using Gift ASI (spec §5).
fn split_into_items(
    tokens: &[Token],
    is_top_level: bool,
) -> (Vec<FormattedItem<'_>>, Vec<LeadingComment<'_>>) {
    let (mut items, mut pending_comments): (Vec<FormattedItem<'_>>, Vec<LeadingComment<'_>>) =
        (Vec::new(), Vec::new());
    let (mut blank_line_pending, mut i) = (false, 0usize);

    while i < tokens.len() {
        let mut nl_count = 0;
        while i < tokens.len() && tokens[i].kind == TokenKind::Newline {
            nl_count += 1;
            i += 1;
        }
        if nl_count >= 2 { blank_line_pending = true; }
        if i >= tokens.len() { break; }

        if tokens[i].kind.is_comment() {
            if is_top_level
                && tokens[i].kind == TokenKind::InnerDocComment
                && items.iter().all(|it| it.is_inner_doc_only)
                && pending_comments.is_empty()
            {
                items.push(FormattedItem {
                    leading_comments: Vec::new(),
                    tokens: &tokens[i..i + 1],
                    is_bind: false,
                    is_inner_doc_only: true,
                    had_blank_line_before: blank_line_pending,
                });
            } else {
                pending_comments.push(LeadingComment {
                    token: &tokens[i],
                    had_blank_line_before: blank_line_pending,
                });
            }
            blank_line_pending = false;
            i += 1;
            continue;
        }

        let (item_start, first_kind, had_blank) = (i, tokens[i].kind, blank_line_pending);
        blank_line_pending = false;
        let (mut depth, mut can_term) = (0usize, false);

        while i < tokens.len() {
            match delim_delta(tokens[i].kind) {
                1 => { depth += 1; can_term = false; }
                -1 => { depth = depth.saturating_sub(1); can_term = true; }
                _ => match tokens[i].kind {
                    TokenKind::Newline if depth == 0 && can_term => {
                        let continues = tokens[i + 1..]
                            .iter()
                            .find(|t| !t.kind.is_trivia())
                            .is_some_and(|nt| {
                                nt.kind.is_asi_cont(&nt.text)
                                    || (first_kind == TokenKind::KwType && nt.kind == TokenKind::Pipe)
                            });
                        if !continues { break; }
                    }
                    TokenKind::Newline => {}
                    k if k.is_comment() => {}
                    k => can_term = k.is_asi_end(),
                },
            }
            i += 1;
        }

        items.push(FormattedItem {
            leading_comments: std::mem::take(&mut pending_comments),
            tokens: trim_trailing_newlines(&tokens[item_start..i]),
            is_bind: first_kind == TokenKind::KwBind,
            is_inner_doc_only: false,
            had_blank_line_before: had_blank,
        });
    }

    (items, pending_comments)
}

fn format_item_tokens(tokens: &[Token], cfg: &FormatConfig) -> Doc {
    if tokens.len() == 1 && tokens[0].kind.is_comment() {
        return Doc::text(tokens[0].text.clone());
    }
    Doc::group(format_token_sequence(tokens, cfg, true))
}

fn format_token_sequence(tokens: &[Token], cfg: &FormatConfig, allow_cont_breaks: bool) -> Doc {
    let (mut parts, mut cont_parts) = (Vec::new(), Vec::new());
    let (mut cont_indent_active, mut in_lambda_params) = (false, false);
    let (mut prev_code, mut prev_prev_code): (Option<&Token>, Option<&Token>) = (None, None);
    let (mut generic_depth, mut i) = (0usize, 0usize);

    while i < tokens.len() {
        let tok = &tokens[i];
        if tok.kind == TokenKind::Newline { i += 1; continue; }

        if allow_cont_breaks
            && generic_depth == 0
            && tok.kind.is_breakable_cont_op()
            && (tok.kind != TokenKind::OrOr || prev_code.is_some_and(|p| p.kind.is_value_end()))
        {
            cont_indent_active = true;
            cont_parts.push(Doc::line());
            cont_parts.push(Doc::text(tok.text.clone()));
            prev_prev_code = prev_code;
            prev_code = Some(tok);
            i += 1;
            continue;
        }

        let target = if cont_indent_active { &mut cont_parts } else { &mut parts };

        if tok.kind.is_comment() {
            if i > 0 && tokens[i - 1].kind != TokenKind::Newline && prev_code.is_some() {
                target.push(Doc::text(" "));
            }
            target.push(Doc::text(tok.text.clone()));
            if tokens[i + 1..].iter().any(|t| t.kind != TokenKind::Newline) {
                target.push(Doc::hard_line());
            }
            i += 1;
            continue;
        }

        let spaced = move |lambda_ctx: bool| {
            needs_space_before(prev_code, prev_prev_code, tok, generic_depth, lambda_ctx)
        };
        let next_prev = match tok.kind {
            TokenKind::LParen | TokenKind::LBracket => {
                let (close_kind, open_s, close_s) = if tok.kind == TokenKind::LParen {
                    (TokenKind::RParen, "(", ")")
                } else {
                    (TokenKind::RBracket, "[", "]")
                };
                let close_idx = find_matching_delim(tokens, i, tok.kind, close_kind);
                if spaced(in_lambda_params) { target.push(Doc::text(" ")); }
                target.push(format_delimited_list(open_s, close_s, &tokens[i + 1..close_idx], cfg));
                i = close_idx + 1;
                &tokens[close_idx]
            }
            TokenKind::LBrace => {
                let close_idx = find_matching_delim(tokens, i, TokenKind::LBrace, TokenKind::RBrace);
                let is_import_braces = matches!(prev_code.map(|t| t.kind), Some(TokenKind::Dot));
                if !is_import_braces && spaced(in_lambda_params) { target.push(Doc::text(" ")); }
                target.push(format_brace_block(&tokens[i + 1..close_idx], is_import_braces, cfg));
                i = close_idx + 1;
                &tokens[close_idx]
            }
            TokenKind::Lt if is_generic_open(prev_code, prev_prev_code) => {
                target.push(Doc::text("<")); generic_depth += 1; i += 1; tok
            }
            TokenKind::Gt if generic_depth > 0 => {
                target.push(Doc::text(">")); generic_depth -= 1; i += 1; tok
            }
            TokenKind::Shr if generic_depth >= 2 => {
                target.push(Doc::text(">>")); generic_depth -= 2; i += 1; tok
            }
            TokenKind::Pipe if in_lambda_params => {
                target.push(Doc::text("|")); in_lambda_params = false; i += 1; tok
            }
            TokenKind::Pipe if is_lambda_open(tokens, i, prev_code) => {
                if spaced(false) { target.push(Doc::text(" ")); }
                target.push(Doc::text("|")); in_lambda_params = true; i += 1; tok
            }
            _ => {
                if !matches!(target.last(), Some(Doc::HardLine)) && spaced(in_lambda_params) {
                    target.push(Doc::text(" "));
                }
                target.push(Doc::text(tok.text.clone()));
                i += 1;
                tok
            }
        };

        prev_prev_code = prev_code;
        prev_code = Some(next_prev);
    }

    if cont_indent_active {
        parts.push(Doc::indent(cfg.indent_width as i32, Doc::concat(cont_parts)));
    }
    Doc::concat(parts)
}

fn wrap_delimited(open: &str, close: &str, pad: Doc, body: Vec<Doc>, indent_w: i32, grouped: bool) -> Doc {
    let inner = Doc::concat(vec![
        Doc::text(open),
        Doc::indent(indent_w, Doc::concat(vec![pad.clone(), Doc::concat(body)])),
        pad,
        Doc::text(close),
    ]);
    if grouped { Doc::group(inner) } else { inner }
}

fn format_comma_segments(inner: &[Token], cfg: &FormatConfig) -> Vec<Doc> {
    let mut body = Vec::new();
    for (idx, seg) in split_by_top_level_comma(inner).iter().enumerate() {
        if idx > 0 { body.push(Doc::line()); }
        if !seg.tokens.is_empty() { body.push(format_token_sequence(seg.tokens, cfg, true)); }
        if seg.has_comma { body.push(Doc::text(",")); }
        if let Some(c) = seg.trailing_comment {
            body.push(Doc::text(" "));
            body.push(Doc::text(c.text.clone()));
        }
    }
    body
}

fn format_delimited_list(open: &str, close: &str, inner: &[Token], cfg: &FormatConfig) -> Doc {
    if !inner.iter().any(|t| t.kind != TokenKind::Newline) {
        return Doc::text(format!("{open}{close}"));
    }
    wrap_delimited(open, close, Doc::soft_line(), format_comma_segments(inner, cfg), cfg.indent_width as i32, true)
}

fn format_brace_block(inner: &[Token], is_import_braces: bool, cfg: &FormatConfig) -> Doc {
    if !inner.iter().any(|t| t.kind != TokenKind::Newline) { return Doc::text("{}"); }
    if is_import_braces { return format_delimited_list("{", "}", inner, cfg); }
    let indent_w = cfg.indent_width as i32;
    if inner.iter().find(|t| !t.kind.is_trivia()).is_some_and(|t| t.kind == TokenKind::Pipe) {
        return format_sum_type_braces(inner, cfg);
    }
    if has_top_level_comma(inner) {
        return wrap_delimited("{", "}", Doc::line(), format_comma_segments(inner, cfg), indent_w, true);
    }
    wrap_delimited("{", "}", Doc::hard_line(), format_item_list(inner, false, cfg), indent_w, false)
}

fn format_sum_type_braces(inner: &[Token], cfg: &FormatConfig) -> Doc {
    let (mut variants, mut depth) = (Vec::new(), 0usize);
    let first_start = inner.iter().position(|t| t.kind != TokenKind::Newline).unwrap_or(inner.len());
    let mut cur_start = first_start;
    for i in first_start..inner.len() {
        match delim_delta(inner[i].kind) {
            1 => depth += 1,
            -1 => depth = depth.saturating_sub(1),
            _ if inner[i].kind == TokenKind::Pipe && depth == 0 && i > cur_start => {
                let seg = trim_trailing_newlines(&inner[cur_start..i]);
                if !seg.is_empty() { variants.push(seg); }
                cur_start = i;
            }
            _ => {}
        }
    }
    let tail = trim_trailing_newlines(&inner[cur_start..]);
    if !tail.is_empty() { variants.push(tail); }

    let mut body = Vec::new();
    for (idx, var_tokens) in variants.iter().enumerate() {
        if idx > 0 { body.push(Doc::line()); }
        body.push(format_token_sequence(var_tokens, cfg, false));
    }
    wrap_delimited("{", "}", Doc::line(), body, cfg.indent_width as i32, true)
}

// --- Spacing & Delimiter Helpers ---

fn delim_delta(kind: TokenKind) -> i32 {
    match kind {
        TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => 1,
        TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => -1,
        _ => 0,
    }
}

fn find_matching_delim(tokens: &[Token], open_idx: usize, open_kind: TokenKind, close_kind: TokenKind) -> usize {
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        if tok.kind == open_kind {
            depth += 1;
        } else if tok.kind == close_kind {
            depth -= 1;
            if depth == 0 { return idx; }
        }
    }
    tokens.len().saturating_sub(1)
}

fn has_top_level_comma(tokens: &[Token]) -> bool {
    let mut depth = 0usize;
    for tok in tokens {
        match delim_delta(tok.kind) {
            1 => depth += 1,
            -1 => depth = depth.saturating_sub(1),
            _ if tok.kind == TokenKind::Comma && depth == 0 => return true,
            _ => {}
        }
    }
    false
}

struct CommaSegment<'a> { tokens: &'a [Token], has_comma: bool, trailing_comment: Option<&'a Token> }

fn split_by_top_level_comma(tokens: &[Token]) -> Vec<CommaSegment<'_>> {
    let (mut result, mut depth, mut seg_start, mut idx) = (Vec::new(), 0usize, 0usize, 0usize);
    while idx < tokens.len() {
        match delim_delta(tokens[idx].kind) {
            1 => { depth += 1; idx += 1; }
            -1 => { depth = depth.saturating_sub(1); idx += 1; }
            _ if tokens[idx].kind == TokenKind::Comma && depth == 0 => {
                let seg_tokens = trim_newlines(&tokens[seg_start..idx]);
                let trailing_comment = if idx + 1 < tokens.len() && tokens[idx + 1].kind.is_comment() {
                    let c = &tokens[idx + 1];
                    idx += 2;
                    Some(c)
                } else {
                    idx += 1;
                    None
                };
                result.push(CommaSegment { tokens: seg_tokens, has_comma: true, trailing_comment });
                seg_start = idx;
            }
            _ => idx += 1,
        }
    }
    let tail = trim_newlines(&tokens[seg_start..]);
    if !tail.is_empty() || result.is_empty() {
        result.push(CommaSegment { tokens: tail, has_comma: false, trailing_comment: None });
    }
    result
}

fn trim_trailing_newlines(mut tokens: &[Token]) -> &[Token] {
    while let Some((last, rest)) = tokens.split_last() {
        if last.kind == TokenKind::Newline { tokens = rest; } else { break; }
    }
    tokens
}

fn trim_newlines(mut tokens: &[Token]) -> &[Token] {
    while let Some((first, rest)) = tokens.split_first() {
        if first.kind == TokenKind::Newline { tokens = rest; } else { break; }
    }
    trim_trailing_newlines(tokens)
}

fn is_generic_open(prev: Option<&Token>, prev_prev: Option<&Token>) -> bool {
    match prev.map(|p| p.kind) {
        Some(TokenKind::Dot | TokenKind::UpperIdent) => true,
        Some(TokenKind::LowerIdent) => matches!(prev_prev.map(|t| t.kind), Some(TokenKind::KwFn)),
        _ => false,
    }
}

fn is_lambda_open(tokens: &[Token], pipe_idx: usize, prev: Option<&Token>) -> bool {
    let can_start_expr = prev.is_none_or(|p| {
        matches!(
            p.kind,
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace | TokenKind::Comma
                | TokenKind::Colon | TokenKind::Eq | TokenKind::Arrow | TokenKind::PipeGt
                | TokenKind::QQuestion | TokenKind::KwBind | TokenKind::KwBreak
        )
    });
    if !can_start_expr { return false; }
    for tok in &tokens[pipe_idx + 1..] {
        match tok.kind {
            TokenKind::Pipe => return true,
            TokenKind::LowerIdent | TokenKind::UpperIdent | TokenKind::Underscore
            | TokenKind::Colon | TokenKind::Comma | TokenKind::Lt | TokenKind::Gt
            | TokenKind::Question => {}
            _ => return false,
        }
    }
    false
}

fn is_unary_minus(prev: Option<&Token>) -> bool {
    prev.is_none_or(|p| !p.kind.is_value_end())
}

fn needs_space_before(
    prev: Option<&Token>,
    prev_prev: Option<&Token>,
    curr: &Token,
    generic_depth: usize,
    in_lambda_params: bool,
) -> bool {
    let Some(p) = prev else { return false; };

    match p.kind {
        TokenKind::LParen | TokenKind::LBracket | TokenKind::Dot
        | TokenKind::RangeOp | TokenKind::Hash | TokenKind::UnaryOp => return false,
        TokenKind::Lt if generic_depth > 0 => return false,
        TokenKind::Pipe if in_lambda_params => return false,
        TokenKind::Minus if is_unary_minus(prev_prev) => return false,
        _ => {}
    }

    match curr.kind {
        TokenKind::RParen | TokenKind::RBracket | TokenKind::Comma | TokenKind::Colon
        | TokenKind::Dot | TokenKind::RangeOp | TokenKind::Question => return false,
        TokenKind::LParen => {
            return !matches!(
                p.kind,
                TokenKind::LowerIdent | TokenKind::UpperIdent | TokenKind::RParen
                    | TokenKind::RBracket | TokenKind::Gt | TokenKind::Shr
            );
        }
        TokenKind::LBracket => {
            return !matches!(
                p.kind,
                TokenKind::LowerIdent | TokenKind::UpperIdent | TokenKind::RParen
                    | TokenKind::RBracket | TokenKind::Question
            );
        }
        _ => {}
    }

    if p.kind.is_spaced_binary_op()
        || p.kind.is_keyword()
        || matches!(
            p.kind,
            TokenKind::Comma | TokenKind::Colon | TokenKind::Pipe
                | TokenKind::RBrace | TokenKind::Minus | TokenKind::Lt | TokenKind::Gt
        )
    {
        return true;
    }

    curr.kind.is_spaced_binary_op()
        || curr.kind.is_keyword()
        || matches!(
            curr.kind,
            TokenKind::LBrace | TokenKind::Pipe | TokenKind::Minus | TokenKind::Lt | TokenKind::Gt
                | TokenKind::LowerIdent | TokenKind::UpperIdent | TokenKind::Underscore
                | TokenKind::Literal | TokenKind::Hash | TokenKind::UnaryOp
        )
}

// --- Unit Tests ---

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg_w(max_width: usize) -> FormatConfig { FormatConfig { max_width, indent_width: 2 } }

    fn verify(src: &str, cfg: &FormatConfig) -> FormatVerification {
        let ver = verify_triple_gate(src, cfg)
            .unwrap_or_else(|e| panic!("triple gate failed at width {}: {e}", cfg.max_width));
        assert!(ver.valid_output && ver.idempotent && ver.token_stream_equivalent);
        ver
    }

    #[test]
    fn doc_ir_will_break_propagation() {
        let flat = Doc::group(Doc::concat(vec![Doc::text("a"), Doc::line(), Doc::text("b")]));
        assert!(!flat.will_break());
        assert_eq!(flat.render(&FormatConfig::default()), "a b");

        let with_comment = Doc::group(Doc::indent(2, Doc::group(Doc::concat(vec![
            Doc::text("a"), Doc::text(" // keep me safe"), Doc::hard_line(), Doc::text("b"),
        ]))));
        assert!(with_comment.will_break());
        assert_eq!(with_comment.render(&cfg_w(200)), "a // keep me safe\n  b");
    }

    #[test]
    fn doc_ir_wraps_at_max_width() {
        let doc = Doc::group(Doc::concat(vec![
            Doc::text("call("),
            Doc::indent(2, Doc::concat(vec![
                Doc::soft_line(), Doc::text("alpha,"), Doc::line(),
                Doc::text("beta,"), Doc::line(), Doc::text("gamma"),
            ])),
            Doc::soft_line(), Doc::text(")"),
        ]));
        assert_eq!(doc.render(&cfg_w(80)), "call(alpha, beta, gamma)");
        assert_eq!(doc.render(&cfg_w(15)), "call(\n  alpha,\n  beta,\n  gamma\n)");
    }

    #[test]
    fn formats_spec_example_canonically_and_passes_triple_gate() {
        let messy = concat!(
            "type   OrderState={|#1 Pending|#2 Paid(Decimal<2>)|#3 _}\n",
            "fn   settle( s:OrderState , cap : Ledger )->Outcome4   by  Ledger {\n",
            "    always chk:s!=OrderState.Pending\n",
            "  within GasBudget( 1000 ){cap.commit(s)}\n}\n",
        );
        let ver = verify(messy, &FormatConfig::default());
        assert_eq!(ver.comment_count, 0);
        assert_eq!(ver.formatted, concat!(
            "type OrderState = { | #1 Pending | #2 Paid(Decimal<2>) | #3 _ }\n\n",
            "fn settle(s: OrderState, cap: Ledger) -> Outcome4 by Ledger {\n",
            "  always chk: s != OrderState.Pending\n  within GasBudget(1000) {\n",
            "    cap.commit(s)\n  }\n}\n",
        ));
    }

    #[test]
    fn preserves_all_three_comment_kinds_and_prevents_swallowing() {
        let src = concat!(
            "//! Module doc for ledger settlement\n//! Second module doc line\n",
            "/// Settles an order cleanly\nfn settle(\n",
            "  s: OrderState, // trailing comment inside params\n  cap: Ledger\n",
            ") -> Outcome4 by Ledger {\n  // leading comment inside block\n",
            "  always chk: s != OrderState.Pending // inline invariant note\n",
            "  cap.commit(s)\n  // dangling comment at end of block\n}\n",
            "// dangling file comment\n",
        );
        let ver = verify(src, &cfg_w(120));
        assert_eq!(ver.comment_count, 8);
        assert!(ver.formatted.contains("s: OrderState, // trailing comment inside params\n"));
        assert!(ver.formatted.contains(
            "//! Module doc for ledger settlement\n//! Second module doc line\n\n/// Settles an order cleanly\n"
        ));
        assert!(ver.formatted.contains("// dangling comment at end of block\n}"));
        assert!(ver.formatted.ends_with("// dangling file comment\n"));
    }

    #[test]
    fn wraps_long_params_and_pipelines_at_max_width_idempotently() {
        let src = concat!(
            "bind std.ledger.{AccountId, Outcome4}\nbind std.math.Decimal\n",
            "fn transfer(from: AccountId, to: AccountId, amount: Decimal<2>, memo: String) -> Outcome4 by Ledger {\n",
            "  always positive: amount > 0\n",
            "  bind res = from |> validate_account |> debit(amount)? |> credit(to, amount)?\n  res\n}\n",
        );
        let ver = verify(src, &cfg_w(52));
        assert!(ver.formatted.contains("fn transfer(\n  from: AccountId,\n"));
        assert!(ver.formatted.contains("\n    |> validate_account\n"));
        assert!(ver.formatted.contains(
            "bind std.ledger.{AccountId, Outcome4}\nbind std.math.Decimal\n\nfn transfer"
        ));
    }

    #[test]
    fn rejects_forbidden_surface_debt_and_cr() {
        let cfg = FormatConfig::default();
        let cases: &[(&str, fn(&FormatError) -> bool)] = &[
            ("bind x = 1;\n", |e| matches!(e, FormatError::ForbiddenSemicolon { .. })),
            ("bind x = 1\r\n", |e| matches!(e, FormatError::CarriageReturn { .. })),
            ("@inline fn f() {}\n", |e| matches!(e, FormatError::ForbiddenAt { .. })),
            ("/* block */ fn f() {}\n", |e| matches!(e, FormatError::ForbiddenBlockComment { .. })),
            ("bind x = a?.b\n", |e| matches!(e, FormatError::ForbiddenOptChain { .. })),
            ("bind __secret = 1\n", |e| matches!(e, FormatError::DoubleUnderscoreIdent { .. })),
            ("bind x = \u{202E}1\n", |e| matches!(e, FormatError::BidiControl { .. })),
            ("fn f(x: Int {\n", |e| matches!(e, FormatError::UnbalancedDelimiter { .. })),
        ];
        for (src, pred) in cases {
            let err = format_source(src, &cfg).expect_err("forbidden syntax must fail");
            assert!(pred(&err), "unexpected error for {src:?}: {err}");
        }
    }

    #[test]
    fn handles_lambdas_unary_minus_ranges_units_and_strings() {
        let src = concat!(
            "fn demo(xs: [Int]) -> Int {\n  bind neg = -42\n  bind delay = 50ms\n",
            "  bind msg = \"total=\\{xs.len()}\"\n  bind r = 0..10 |> map(|x| x + 1)\n",
            "  bind z = run(|| -1)\n  when neg < 0 {\n    neg\n  } else {\n    0\n  }\n}\n",
        );
        let ver = verify(src, &FormatConfig::default());
        for needle in [
            "bind neg = -42", "bind delay = 50ms", "bind msg = \"total=\\{xs.len()}\"",
            "0..10 |> map(|x| x + 1)", "run(|| -1)", "} else {",
        ] {
            assert!(ver.formatted.contains(needle), "missing {needle:?}");
        }
    }

    #[test]
    fn empty_and_whitespace_only_inputs() {
        let cfg = FormatConfig::default();
        assert_eq!(format_source("", &cfg).unwrap(), "");
        assert_eq!(format_source("   \n\n  \t \n", &cfg).unwrap(), "");
        let ver = verify("  \n", &cfg);
        assert_eq!((ver.formatted.as_str(), ver.code_token_count, ver.comment_count), ("", 0, 0));
    }

    #[test]
    fn sum_type_wraps_on_width_and_comment_will_break() {
        let src = "type OrderState = { | #1 Pending | #2 Paid(Decimal<2>) | #3 _ }\n";
        assert_eq!(
            verify(src, &cfg_w(35)).formatted,
            "type OrderState = {\n  | #1 Pending\n  | #2 Paid(Decimal<2>)\n  | #3 _\n}\n"
        );
        let commented = "type OrderState = { | #1 Pending // initial\n | #2 Paid(Decimal<2>) }\n";
        assert!(
            verify(commented, &cfg_w(200))
                .formatted
                .contains("| #1 Pending // initial\n  | #2 Paid(Decimal<2>)")
        );
    }

    #[test]
    fn ports_units_matches_loops_and_nested_generics_idempotent_across_widths() {
        let src = concat!(
            "//! Core domain module\nbind std.io.{Read, Write}\n\n",
            "unit Usd = Decimal<2> by Eq, Ord\n\nport Ledger {\n",
            "  /// Commits a settled order\n",
            "  fn commit(order: Option<Option<OrderState>>) -> Outcome4\n}\n\n",
            "fn process(items: [Int], limit: Int) -> Int? {\n",
            "  keep bounded: limit >= 0\n  never negative: limit < 0\n",
            "  check sanity: limit >= 0 ==> true\n  for item in items {\n",
            "    when item > limit {\n      break item\n    } else {\n      continue\n    }\n  }\n}\n\n",
            "fn classify(x: Int) -> String {\n  match x {\n",
            "    0 -> \"zero\"\n    _ -> decide \"handle nonzero\"\n  }\n}\n",
        );
        for width in [28, 40, 60, 80, 100, 140] {
            assert!(verify(src, &cfg_w(width)).formatted.contains("Option<Option<OrderState>>"));
        }
    }

    #[test]
    fn formats_scientific_notation_and_v1_interpolated_multiline_strings() {
        let src = concat!(
            "fn demo(name: String) -> String {\n",
            "  bind a = 2.5e-3 + 1E+10 + 1e5\n",
            "  bind s = \"hello {name} and \\{literal}\"\n",
            "  bind m = \"line one\nline two\"\n",
            "  s\n",
            "}\n",
        );
        let formatted = format_source(src, &FormatConfig::default()).expect("should format cleanly");
        assert!(formatted.contains("2.5e-3 + 1E+10 + 1e5"), "got: {formatted}");
        assert!(formatted.contains("\"hello {name} and \\{literal}\""), "got: {formatted}");
        assert!(formatted.contains("\"line one\nline two\""), "got: {formatted}");
        assert_eq!(format_source(&formatted, &FormatConfig::default()).expect("idempotent"), formatted);
    }
}
