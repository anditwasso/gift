#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! **DEPRECATED / 遗留前端退役公告（ADR-072 / ADR-073）**：
//! 本模块属于遗留前端实现，已被基于 **P-1 22 关键字零重载规范** 的规范前端
//! `frontend::p1_canonical`（及 `v27_unified_*` 管线）替代；保留全部既有 `pub`
//! 符号仅用于源码级向后兼容与平滑迁移。新代码请统一迁移至 `frontend::p1_canonical`。
//!
//! Lossless, canonical, strictly deterministic **Gift Ω Formatter**.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` only (compiles standalone and inside `gift-v1-frontend`)
//! - Rust 2024 compliant (zero `gen` identifiers, zero warnings under `-D warnings`)
//! - Supports [`OmegaBlockStyle::ExplicitBraces`] (default canonical `{ ... }` layout)
//!   and [`OmegaBlockStyle::IndentLayout`] (off-side `:` layout)
//! - Preserves `#` line comments (both standalone and trailing inline) losslessly
//! - Normalizes operator spacing, collapses excessive blank lines, enforces 2-space
//!   indentation inside blocks and a single trailing `\n`
//! - Rejects forbidden `@` outside string literals and comments with a clear diagnostic
//! - Strictly idempotent: `format(format(src)) == format(src)` for all valid Gift Ω programs

/// Canonical P-1 frontend module superseding this legacy frontend (`ADR-072`/`ADR-073`).
pub const LEGACY_FRONTEND_SUPERSEDED_BY: &str = "frontend::p1_canonical";

/// Canonical error code for forbidden `@` syntax outside strings and comments.
pub const ERR_OMEGA_NO_AT: &str = "E-LEX-NO-AT";

/// Canonical block layout style emitted by the Gift Ω formatter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum OmegaBlockStyle {
    /// Canonical explicit `{ ... }` blocks with zero indentation fragility (default).
    #[default]
    ExplicitBraces,
    /// Off-side `:` / `=` indentation-based blocks.
    IndentLayout,
}

/// Configuration for [`format_omega_source`] and [`check_omega_formatted`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmegaFmtConfig {
    /// Target block layout style (default: [`OmegaBlockStyle::ExplicitBraces`]).
    pub block_style: OmegaBlockStyle,
    /// Number of ASCII spaces per block indentation level (default: `2`).
    pub indent_width: usize,
    /// Maximum number of consecutive blank lines preserved (default: `1`).
    pub max_blank_lines: usize,
}

impl Default for OmegaFmtConfig {
    fn default() -> Self {
        Self {
            block_style: OmegaBlockStyle::ExplicitBraces,
            indent_width: 2,
            max_blank_lines: 1,
        }
    }
}

/// Result returned by [`format_omega_source`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmegaFmtOutput {
    /// Canonically formatted Gift Ω source text.
    pub formatted: String,
    /// `true` if `formatted` differs from the input `source`.
    pub changed: bool,
    /// Total number of lines in `formatted`.
    pub lines_formatted: usize,
    /// Number of `#` comments (standalone and inline) preserved losslessly.
    pub comments_preserved: usize,
    /// The block layout style used for formatting.
    pub block_style: OmegaBlockStyle,
}

/// Formats Gift Ω source code into its canonical, lossless, idempotent representation.
///
/// Returns `Err(String)` with a clear diagnostic if the input contains forbidden `@`
/// outside strings/comments, forbidden control characters (UTF-8 BOM, NUL, Bidi),
/// unclosed string literals, or unmatched `{` / `}` delimiters.
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn format_omega_source(source: &str, config: &OmegaFmtConfig) -> Result<OmegaFmtOutput, String> {
    preflight_validate(source)?;

    let indent_width = config.indent_width.max(1);
    let logical_lines = extract_logical_lines(source, indent_width)?;
    let tree = parse_block_tree(&logical_lines, config.max_blank_lines)?;

    let mut rendered = String::with_capacity(source.len().saturating_add(64));
    let mut comments_preserved = 0usize;
    render_nodes(
        &tree,
        0,
        indent_width,
        config.block_style,
        &mut rendered,
        &mut comments_preserved,
    );

    // Strip any accidental trailing blank lines and enforce single trailing '\n'
    // for non-empty output.
    while rendered.ends_with("\n\n") {
        rendered.pop();
    }
    if !rendered.is_empty() && !rendered.ends_with('\n') {
        rendered.push('\n');
    }

    let lines_formatted = if rendered.is_empty() {
        0
    } else {
        rendered.lines().count()
    };
    let changed = rendered != source;

    Ok(OmegaFmtOutput {
        formatted: rendered,
        changed,
        lines_formatted,
        comments_preserved,
        block_style: config.block_style,
    })
}

/// Returns `Ok(true)` if `source` is already canonically formatted under `config`,
/// `Ok(false)` if formatting would change it, or `Err(String)` on invalid syntax.
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn check_omega_formatted(source: &str, config: &OmegaFmtConfig) -> Result<bool, String> {
    let output = format_omega_source(source, config)?;
    Ok(!output.changed)
}

// ============================================================================
// Preflight Hygiene & Validation
// ============================================================================

const fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{061C}'
    )
}

fn preflight_validate(source: &str) -> Result<(), String> {
    if source.starts_with('\u{FEFF}') {
        return Err("E-LEX-UTF8-BOM: line 1, col 1: forbidden UTF-8 BOM at start of file".to_string());
    }

    let mut line = 1usize;
    let mut col = 1usize;
    for ch in source.chars() {
        if ch == '\0' {
            return Err(format!(
                "E-LEX-NUL-BYTE: line {line}, col {col}: forbidden NUL byte in source"
            ));
        }
        if is_bidi_control(ch) {
            return Err(format!(
                "E-LEX-BIDI: line {line}, col {col}: forbidden Unicode Bidi control character U+{:04X}",
                ch as u32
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

// ============================================================================
// Logical Line Extraction (Strings, Comments, Forbidden `@`, Inline Braces)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum LogicalLine {
    Blank,
    Comment {
        indent: usize,
        text: String,
    },
    CloseBrace {
        line_no: usize,
        indent: usize,
    },
    Code {
        line_no: usize,
        indent: usize,
        code: String,
        opens_brace: bool,
        trailing_comment: Option<String>,
    },
}

fn compute_indent(raw_line: &str, indent_width: usize) -> usize {
    let mut indent = 0usize;
    for ch in raw_line.chars() {
        match ch {
            ' ' => indent += 1,
            '\t' => indent += indent_width,
            _ => break,
        }
    }
    indent
}

/// Splits a raw physical line into `(code_part, optional_comment_part)` while respecting
/// string literals and rejecting unclosed strings or forbidden `@` outside strings/comments.
fn split_code_and_comment(
    raw_line: &str,
    line_no: usize,
) -> Result<(String, Option<String>), String> {
    let chars: Vec<char> = raw_line.chars().collect();
    let mut idx = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut comment_start: Option<usize> = None;

    while idx < chars.len() {
        let ch = chars[idx];
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else {
            match ch {
                '"' => in_string = true,
                '#' => {
                    comment_start = Some(idx);
                    break;
                }
                '@' => {
                    return Err(format!(
                        "{ERR_OMEGA_NO_AT}: line {line_no}, col {}: forbidden '@' syntax outside string literal or comment",
                        idx + 1
                    ));
                }
                _ => {}
            }
        }
        idx += 1;
    }

    if in_string {
        return Err(format!(
            "E-LEX-UNCLOSED-STR: line {line_no}: unclosed string literal"
        ));
    }

    match comment_start {
        Some(pos) => {
            let code: String = chars[..pos].iter().collect();
            let comment: String = chars[pos..].iter().collect::<String>().trim_end().to_string();
            Ok((code, Some(comment)))
        }
        None => Ok((raw_line.to_string(), None)),
    }
}

/// Splits a code segment on `{` and `}` outside string literals so single-line blocks
/// like `Vault { buyer = 100 }` or `} else {` expand cleanly into logical lines.
fn split_inline_braces(code: &str) -> Vec<(String, bool, bool)> {
    // Returns tuples of `(segment_text, ends_with_lbrace, is_standalone_rbrace)`.
    let mut result = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;

    for ch in code.chars() {
        if in_string {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }

        match ch {
            '"' => {
                in_string = true;
                current.push(ch);
            }
            '{' => {
                let trimmed = current.trim().to_string();
                current.clear();
                result.push((trimmed, true, false));
            }
            '}' => {
                let trimmed = current.trim().to_string();
                current.clear();
                if !trimmed.is_empty() {
                    result.push((trimmed, false, false));
                }
                result.push((String::new(), false, true));
            }
            _ => current.push(ch),
        }
    }

    let tail = current.trim().to_string();
    if !tail.is_empty() {
        result.push((tail, false, false));
    }

    result
}

fn extract_logical_lines(source: &str, indent_width: usize) -> Result<Vec<LogicalLine>, String> {
    let mut out = Vec::new();
    let normalized = source.replace("\r\n", "\n");

    for (zero_idx, raw_line) in normalized.split('\n').enumerate() {
        let line_no = zero_idx + 1;
        if raw_line.trim().is_empty() {
            out.push(LogicalLine::Blank);
            continue;
        }

        let indent = compute_indent(raw_line, indent_width);
        let (code_part, comment_part) = split_code_and_comment(raw_line, line_no)?;
        let trimmed_code = code_part.trim();

        if trimmed_code.is_empty() {
            if let Some(comment) = comment_part {
                out.push(LogicalLine::Comment {
                    indent,
                    text: comment,
                });
            } else {
                out.push(LogicalLine::Blank);
            }
            continue;
        }

        let pieces = split_inline_braces(trimmed_code);
        let piece_count = pieces.len();
        let mut comment_remaining = comment_part;

        for (p_idx, (seg, opens_brace, is_rbrace)) in pieces.into_iter().enumerate() {
            let is_last = p_idx + 1 == piece_count;
            if is_rbrace {
                out.push(LogicalLine::CloseBrace { line_no, indent });
                if is_last {
                    if let Some(comment) = comment_remaining.take() {
                        out.push(LogicalLine::Comment {
                            indent,
                            text: comment,
                        });
                    }
                }
            } else {
                let normalized_code = normalize_code_spacing(&seg)?;
                let trailing_comment = if is_last {
                    comment_remaining.take()
                } else {
                    None
                };
                out.push(LogicalLine::Code {
                    line_no,
                    indent,
                    code: normalized_code,
                    opens_brace,
                    trailing_comment,
                });
            }
        }
    }

    Ok(out)
}

// ============================================================================
// Tokenization & Canonical Operator Spacing
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum FmtTok {
    Keyword(String),
    Word(String),
    BinaryOp(String),
    UnaryOp(String),
    RangeOp(String),
    Comma,
    Colon,
    Dot,
    Question,
    LParen,
    RParen,
    LBracket,
    RBracket,
}

fn is_clause_keyword(word: &str) -> bool {
    matches!(
        word,
        "always"
            | "keep"
            | "never"
            | "when"
            | "else"
            | "match"
            | "port"
            | "bind"
            | "unit"
            | "decide"
    )
}

fn prev_allows_unary(prev: Option<&FmtTok>) -> bool {
    matches!(
        prev,
        None | Some(FmtTok::Keyword(_))
            | Some(FmtTok::BinaryOp(_))
            | Some(FmtTok::UnaryOp(_))
            | Some(FmtTok::RangeOp(_))
            | Some(FmtTok::Comma)
            | Some(FmtTok::Colon)
            | Some(FmtTok::LParen)
            | Some(FmtTok::LBracket)
    )
}

fn tokenize_line(code: &str) -> Result<Vec<FmtTok>, String> {
    let chars: Vec<char> = code.chars().collect();
    let len = chars.len();
    let mut i = 0usize;
    let mut tokens: Vec<FmtTok> = Vec::new();

    while i < len {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }

        // String literal (preserved verbatim).
        if ch == '"' {
            let start = i;
            i += 1;
            let mut escaped = false;
            while i < len {
                let c = chars[i];
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let lit: String = chars[start..i].iter().collect();
            tokens.push(FmtTok::Word(lit));
            continue;
        }

        // Identifier or keyword.
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            i += 1;
            while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if is_clause_keyword(&word) {
                tokens.push(FmtTok::Keyword(word));
            } else {
                tokens.push(FmtTok::Word(word));
            }
            continue;
        }

        // Numeric literal (int, decimal, or duration suffix).
        if ch.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len && (chars[i].is_ascii_digit() || chars[i] == '_') {
                i += 1;
            }
            // Decimal point only if followed by an ASCII digit (avoid consuming `..`).
            if i + 1 < len && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < len && (chars[i].is_ascii_digit() || chars[i] == '_') {
                    i += 1;
                }
            }
            // Optional unit/decimal suffix (e.g., `d`, `ms`, `s`, `m`, `h`).
            while i < len && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let num: String = chars[start..i].iter().collect();
            tokens.push(FmtTok::Word(num));
            continue;
        }

        // 3-char operator: `..=`
        if i + 2 < len && chars[i] == '.' && chars[i + 1] == '.' && chars[i + 2] == '=' {
            tokens.push(FmtTok::RangeOp("..=".to_string()));
            i += 3;
            continue;
        }

        // 2-char operators
        if i + 1 < len {
            let two = (chars[i], chars[i + 1]);
            match two {
                ('.', '.') => {
                    tokens.push(FmtTok::RangeOp("..".to_string()));
                    i += 2;
                    continue;
                }
                ('=', '=') => {
                    tokens.push(FmtTok::BinaryOp("==".to_string()));
                    i += 2;
                    continue;
                }
                ('!', '=') => {
                    tokens.push(FmtTok::BinaryOp("!=".to_string()));
                    i += 2;
                    continue;
                }
                ('<', '=') => {
                    tokens.push(FmtTok::BinaryOp("<=".to_string()));
                    i += 2;
                    continue;
                }
                ('>', '=') => {
                    tokens.push(FmtTok::BinaryOp(">=".to_string()));
                    i += 2;
                    continue;
                }
                ('&', '&') => {
                    tokens.push(FmtTok::BinaryOp("&&".to_string()));
                    i += 2;
                    continue;
                }
                ('|', '|') => {
                    tokens.push(FmtTok::BinaryOp("||".to_string()));
                    i += 2;
                    continue;
                }
                ('+', '=') => {
                    tokens.push(FmtTok::BinaryOp("+=".to_string()));
                    i += 2;
                    continue;
                }
                ('-', '=') => {
                    tokens.push(FmtTok::BinaryOp("-=".to_string()));
                    i += 2;
                    continue;
                }
                ('*', '=') => {
                    tokens.push(FmtTok::BinaryOp("*=".to_string()));
                    i += 2;
                    continue;
                }
                ('=', '>') => {
                    tokens.push(FmtTok::BinaryOp("=>".to_string()));
                    i += 2;
                    continue;
                }
                ('-', '>') => {
                    tokens.push(FmtTok::BinaryOp("->".to_string()));
                    i += 2;
                    continue;
                }
                ('|', '>') => {
                    tokens.push(FmtTok::BinaryOp("|>".to_string()));
                    i += 2;
                    continue;
                }
                ('?', '?') => {
                    tokens.push(FmtTok::BinaryOp("??".to_string()));
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }

        // 1-char tokens
        match ch {
            '+' | '-' => {
                if prev_allows_unary(tokens.last()) {
                    tokens.push(FmtTok::UnaryOp(ch.to_string()));
                } else {
                    tokens.push(FmtTok::BinaryOp(ch.to_string()));
                }
            }
            '!' => tokens.push(FmtTok::UnaryOp("!".to_string())),
            '*' | '/' | '%' | '^' | '<' | '>' | '=' | '|' => {
                tokens.push(FmtTok::BinaryOp(ch.to_string()));
            }
            ',' => tokens.push(FmtTok::Comma),
            ':' => tokens.push(FmtTok::Colon),
            '.' => tokens.push(FmtTok::Dot),
            '?' => tokens.push(FmtTok::Question),
            '(' => tokens.push(FmtTok::LParen),
            ')' => tokens.push(FmtTok::RParen),
            '[' => tokens.push(FmtTok::LBracket),
            ']' => tokens.push(FmtTok::RBracket),
            other => {
                tokens.push(FmtTok::Word(other.to_string()));
            }
        }
        i += 1;
    }

    Ok(tokens)
}

fn needs_space_between(prev: &FmtTok, curr: &FmtTok) -> bool {
    match (prev, curr) {
        // Never space before tight punctuation or closing delimiters.
        (_, FmtTok::Comma | FmtTok::Colon | FmtTok::Dot | FmtTok::Question | FmtTok::RParen | FmtTok::RBracket) => {
            false
        }
        // Never space after opening delimiters, dot, unary ops, or range ops.
        (FmtTok::LParen | FmtTok::LBracket | FmtTok::Dot | FmtTok::UnaryOp(_) | FmtTok::RangeOp(_), _) => {
            false
        }
        // Never space before range ops (`0..10`, `0..=10`).
        (_, FmtTok::RangeOp(_)) => false,
        // Always space after comma, colon, or binary operator.
        (FmtTok::Comma | FmtTok::Colon | FmtTok::BinaryOp(_), _) => true,
        // Always space before a binary operator.
        (_, FmtTok::BinaryOp(_)) => true,
        // Keywords take a space before everything remaining (including `(` and `[`).
        (FmtTok::Keyword(_), _) => true,
        // Normal identifiers/words bind tightly to `(` and `[` (e.g., `pay(amt)`, `arr[0]`).
        (FmtTok::Word(_) | FmtTok::RParen | FmtTok::RBracket | FmtTok::Question, FmtTok::LParen | FmtTok::LBracket) => {
            false
        }
        // Space between adjacent words/keywords/unary ops/closing delimiters.
        (
            FmtTok::Word(_) | FmtTok::RParen | FmtTok::RBracket | FmtTok::Question,
            FmtTok::Keyword(_) | FmtTok::Word(_) | FmtTok::UnaryOp(_),
        ) => true,
    }
}

fn token_text(tok: &FmtTok) -> &str {
    match tok {
        FmtTok::Keyword(s)
        | FmtTok::Word(s)
        | FmtTok::BinaryOp(s)
        | FmtTok::UnaryOp(s)
        | FmtTok::RangeOp(s) => s.as_str(),
        FmtTok::Comma => ",",
        FmtTok::Colon => ":",
        FmtTok::Dot => ".",
        FmtTok::Question => "?",
        FmtTok::LParen => "(",
        FmtTok::RParen => ")",
        FmtTok::LBracket => "[",
        FmtTok::RBracket => "]",
    }
}

fn normalize_code_spacing(code: &str) -> Result<String, String> {
    let tokens = tokenize_line(code)?;
    let mut out = String::with_capacity(code.len().saturating_add(8));
    let mut prev: Option<&FmtTok> = None;

    for tok in &tokens {
        if let Some(p) = prev {
            if needs_space_between(p, tok) {
                out.push(' ');
            }
        }
        out.push_str(token_text(tok));
        prev = Some(tok);
    }

    Ok(out)
}

// ============================================================================
// Lossless Block Tree IR & Parser (Handles Both `{ ... }` and `:` Layouts)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockHeaderKind {
    /// Block header such as `Vault0`, `pay(amt) when ...`, `port Audit`, `match x`, `when cond`, `else`.
    /// Emits `<header> {` in `ExplicitBraces` and `<header>:` in `IndentLayout`.
    ColonOrBrace,
    /// Rule definition block header ending with `=` (e.g., `eval(x) =`).
    /// Emits `<header> {` in `ExplicitBraces` and `<header>` in `IndentLayout`.
    EqualsBlock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Blank,
    Comment(String),
    Line {
        code: String,
        trailing_comment: Option<String>,
    },
    Block {
        header: String,
        header_kind: BlockHeaderKind,
        trailing_comment: Option<String>,
        body: Vec<Node>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenDelimiter {
    Brace { open_line: usize },
    Indent { header_indent: usize },
}

struct OpenFrame {
    delimiter: OpenDelimiter,
    header: String,
    header_kind: BlockHeaderKind,
    trailing_comment: Option<String>,
    body: Vec<Node>,
}

fn next_non_blank_indent(lines: &[LogicalLine], start_idx: usize) -> Option<usize> {
    for item in lines.iter().skip(start_idx) {
        match item {
            LogicalLine::Blank => continue,
            LogicalLine::Comment { indent, .. } => return Some(*indent),
            LogicalLine::CloseBrace { indent, .. } => return Some(*indent),
            LogicalLine::Code { indent, .. } => return Some(*indent),
        }
    }
    None
}

fn trim_trailing_blanks(nodes: &mut Vec<Node>) {
    while matches!(nodes.last(), Some(Node::Blank)) {
        nodes.pop();
    }
}

fn push_node(root: &mut Vec<Node>, stack: &mut [OpenFrame], node: Node) {
    if let Some(top) = stack.last_mut() {
        top.body.push(node);
    } else {
        root.push(node);
    }
}

fn active_has_content(root: &[Node], stack: &[OpenFrame]) -> bool {
    if let Some(top) = stack.last() {
        !top.body.is_empty()
    } else {
        !root.is_empty()
    }
}

fn flush_blanks(
    root: &mut Vec<Node>,
    stack: &mut [OpenFrame],
    pending_blanks: &mut usize,
    max_blank_lines: usize,
) {
    let count = (*pending_blanks).min(max_blank_lines);
    *pending_blanks = 0;
    if count > 0 && active_has_content(root, stack) {
        for _ in 0..count {
            push_node(root, stack, Node::Blank);
        }
    }
}

fn pop_frame_into_parent(root: &mut Vec<Node>, stack: &mut Vec<OpenFrame>) {
    if let Some(mut frame) = stack.pop() {
        trim_trailing_blanks(&mut frame.body);
        let block = Node::Block {
            header: frame.header,
            header_kind: frame.header_kind,
            trailing_comment: frame.trailing_comment,
            body: frame.body,
        };
        push_node(root, stack, block);
    }
}

fn close_indent_frames_to(root: &mut Vec<Node>, stack: &mut Vec<OpenFrame>, indent: usize) {
    while let Some(top) = stack.last() {
        match top.delimiter {
            OpenDelimiter::Indent { header_indent } if indent <= header_indent => {
                pop_frame_into_parent(root, stack);
            }
            _ => break,
        }
    }
}

fn classify_block_header(raw_header: &str) -> (String, BlockHeaderKind) {
    let trimmed = raw_header.trim();
    if trimmed.ends_with('=')
        && !trimmed.ends_with("==")
        && !trimmed.ends_with("!=")
        && !trimmed.ends_with("<=")
        && !trimmed.ends_with(">=")
        && !trimmed.ends_with("+=")
        && !trimmed.ends_with("-=")
        && !trimmed.ends_with("*=")
        && !trimmed.ends_with("..=")
    {
        (trimmed.to_string(), BlockHeaderKind::EqualsBlock)
    } else if let Some(stripped) = trimmed.strip_suffix(':') {
        (stripped.trim_end().to_string(), BlockHeaderKind::ColonOrBrace)
    } else {
        (trimmed.to_string(), BlockHeaderKind::ColonOrBrace)
    }
}

fn is_indent_block_opener(code: &str) -> bool {
    let trimmed = code.trim();
    if trimmed.ends_with(':') {
        return true;
    }
    trimmed.ends_with('=')
        && !trimmed.ends_with("==")
        && !trimmed.ends_with("!=")
        && !trimmed.ends_with("<=")
        && !trimmed.ends_with(">=")
        && !trimmed.ends_with("+=")
        && !trimmed.ends_with("-=")
        && !trimmed.ends_with("*=")
        && !trimmed.ends_with("..=")
}

fn parse_block_tree(lines: &[LogicalLine], max_blank_lines: usize) -> Result<Vec<Node>, String> {
    let mut root: Vec<Node> = Vec::new();
    let mut stack: Vec<OpenFrame> = Vec::new();
    let mut pending_blanks = 0usize;

    for (idx, line) in lines.iter().enumerate() {
        match line {
            LogicalLine::Blank => {
                pending_blanks = pending_blanks.saturating_add(1);
            }
            LogicalLine::Comment { indent, text } => {
                close_indent_frames_to(&mut root, &mut stack, *indent);
                flush_blanks(&mut root, &mut stack, &mut pending_blanks, max_blank_lines);
                push_node(&mut root, &mut stack, Node::Comment(text.clone()));
            }
            LogicalLine::CloseBrace { line_no, .. } => {
                // Drop trailing blank lines immediately before `}`.
                pending_blanks = 0;
                // Close any nested indent-delimited blocks inside this brace block first.
                while matches!(
                    stack.last().map(|f| f.delimiter),
                    Some(OpenDelimiter::Indent { .. })
                ) {
                    pop_frame_into_parent(&mut root, &mut stack);
                }
                match stack.last().map(|f| f.delimiter) {
                    Some(OpenDelimiter::Brace { .. }) => {
                        pop_frame_into_parent(&mut root, &mut stack);
                    }
                    _ => {
                        return Err(format!(
                            "E-FMT-UNMATCHED-RBRACE: line {line_no}: unmatched closing '}}'"
                        ));
                    }
                }
            }
            LogicalLine::Code {
                line_no,
                indent,
                code,
                opens_brace,
                trailing_comment,
            } => {
                close_indent_frames_to(&mut root, &mut stack, *indent);
                flush_blanks(&mut root, &mut stack, &mut pending_blanks, max_blank_lines);

                if *opens_brace {
                    let (header, header_kind) = classify_block_header(code);
                    stack.push(OpenFrame {
                        delimiter: OpenDelimiter::Brace {
                            open_line: *line_no,
                        },
                        header,
                        header_kind,
                        trailing_comment: trailing_comment.clone(),
                        body: Vec::new(),
                    });
                } else if is_indent_block_opener(code)
                    && next_non_blank_indent(lines, idx + 1)
                        .is_some_and(|next_ind| next_ind > *indent)
                {
                    let (header, header_kind) = classify_block_header(code);
                    stack.push(OpenFrame {
                        delimiter: OpenDelimiter::Indent {
                            header_indent: *indent,
                        },
                        header,
                        header_kind,
                        trailing_comment: trailing_comment.clone(),
                        body: Vec::new(),
                    });
                } else {
                    push_node(
                        &mut root,
                        &mut stack,
                        Node::Line {
                            code: code.clone(),
                            trailing_comment: trailing_comment.clone(),
                        },
                    );
                }
            }
        }
    }

    // Close any remaining indent-delimited blocks at EOF; fail on unclosed `{`.
    while let Some(top) = stack.last() {
        match top.delimiter {
            OpenDelimiter::Indent { .. } => pop_frame_into_parent(&mut root, &mut stack),
            OpenDelimiter::Brace { open_line } => {
                return Err(format!(
                    "E-FMT-UNCLOSED-LBRACE: line {open_line}: unclosed '{{' block"
                ));
            }
        }
    }

    trim_trailing_blanks(&mut root);
    Ok(root)
}

// ============================================================================
// Canonical Renderer
// ============================================================================

fn push_indent(out: &mut String, depth: usize, indent_width: usize) {
    for _ in 0..(depth * indent_width) {
        out.push(' ');
    }
}

fn render_nodes(
    nodes: &[Node],
    depth: usize,
    indent_width: usize,
    style: OmegaBlockStyle,
    out: &mut String,
    comments_preserved: &mut usize,
) {
    for node in nodes {
        match node {
            Node::Blank => {
                out.push('\n');
            }
            Node::Comment(text) => {
                *comments_preserved += 1;
                push_indent(out, depth, indent_width);
                out.push_str(text);
                out.push('\n');
            }
            Node::Line {
                code,
                trailing_comment,
            } => {
                push_indent(out, depth, indent_width);
                out.push_str(code);
                if let Some(comment) = trailing_comment {
                    *comments_preserved += 1;
                    out.push(' ');
                    out.push_str(comment);
                }
                out.push('\n');
            }
            Node::Block {
                header,
                header_kind,
                trailing_comment,
                body,
            } => {
                push_indent(out, depth, indent_width);
                match style {
                    OmegaBlockStyle::ExplicitBraces => {
                        if !header.is_empty() {
                            out.push_str(header);
                            out.push(' ');
                        }
                        out.push('{');
                    }
                    OmegaBlockStyle::IndentLayout => {
                        out.push_str(header);
                        if *header_kind == BlockHeaderKind::ColonOrBrace {
                            out.push(':');
                        }
                    }
                }
                if let Some(comment) = trailing_comment {
                    *comments_preserved += 1;
                    out.push(' ');
                    out.push_str(comment);
                }
                out.push('\n');

                render_nodes(body, depth + 1, indent_width, style, out, comments_preserved);

                if style == OmegaBlockStyle::ExplicitBraces {
                    push_indent(out, depth, indent_width);
                    out.push_str("}\n");
                }
            }
        }
    }
}

// ============================================================================
// Unit Tests & 100-Case Deterministic Idempotence Fuzz Suite
// ============================================================================

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    /// Deterministic SplitMix64 PRNG for reproducible fuzz testing.
    struct SplitMix64 {
        state: u64,
    }

    impl SplitMix64 {
        fn new(seed: u64) -> Self {
            Self { state: seed }
        }

        fn next_u64(&mut self) -> u64 {
            self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn next_usize(&mut self, bound: usize) -> usize {
            (self.next_u64() as usize) % bound
        }

        fn range_i64(&mut self, lo: i64, hi: i64) -> i64 {
            let span = (hi - lo + 1) as u64;
            lo + (self.next_u64() % span) as i64
        }
    }

    #[test]
    fn test_default_config_is_explicit_braces_2_space() {
        let cfg = OmegaFmtConfig::default();
        assert_eq!(cfg.block_style, OmegaBlockStyle::ExplicitBraces);
        assert_eq!(cfg.indent_width, 2);
        assert_eq!(cfg.max_blank_lines, 1);
    }

    #[test]
    fn test_indent_input_to_canonical_explicit_braces() {
        let src = "\
Vault:
    buyer=1000,seller=500
    always buyer>=0
    keep buyer+seller
    never buyer<0

    pay(amt) when 0<amt<=buyer:
        buyer-=amt
        seller+=amt

main()=1000+500";

        let cfg = OmegaFmtConfig::default();
        let res = format_omega_source(src, &cfg).expect("format should succeed");
        let expected = "\
Vault {
  buyer = 1000, seller = 500
  always buyer >= 0
  keep buyer + seller
  never buyer < 0

  pay(amt) when 0 < amt <= buyer {
    buyer -= amt
    seller += amt
  }
}

main() = 1000 + 500
";
        assert_eq!(res.formatted, expected);
        assert!(res.changed);
        assert_eq!(res.block_style, OmegaBlockStyle::ExplicitBraces);

        // Strict idempotence check.
        let res2 = format_omega_source(&res.formatted, &cfg).expect("re-format should succeed");
        assert_eq!(res2.formatted, res.formatted);
        assert!(!res2.changed);
    }

    #[test]
    fn test_explicit_braces_to_indent_layout_and_roundtrip() {
        let brace_src = "\
Ledger {
  buyer = 400, seller = 100
  always buyer >= 0

  pay(amt) when 0 < amt <= buyer {
    buyer -= amt
    seller += amt
  }
}

main() = 500
";
        let indent_cfg = OmegaFmtConfig {
            block_style: OmegaBlockStyle::IndentLayout,
            ..OmegaFmtConfig::default()
        };
        let as_indent = format_omega_source(brace_src, &indent_cfg).expect("indent format ok");
        let expected_indent = "\
Ledger:
  buyer = 400, seller = 100
  always buyer >= 0

  pay(amt) when 0 < amt <= buyer:
    buyer -= amt
    seller += amt

main() = 500
";
        assert_eq!(as_indent.formatted, expected_indent);

        // Idempotent in IndentLayout.
        let as_indent2 =
            format_omega_source(&as_indent.formatted, &indent_cfg).expect("indent re-format ok");
        assert_eq!(as_indent2.formatted, expected_indent);
        assert!(!as_indent2.changed);

        // Round-trip back to ExplicitBraces matches byte-for-byte.
        let back_to_braces =
            format_omega_source(&as_indent.formatted, &OmegaFmtConfig::default())
                .expect("round-trip to braces ok");
        assert_eq!(back_to_braces.formatted, brace_src);
    }

    #[test]
    fn test_preserves_hash_comments_losslessly() {
        let src = "\
# File header comment
Vault: # vault entity
  # State fields
  buyer = 250 # initial buyer
  label = \"#not_a_comment\"

  # Guarded transition
  pay(amt) when 0 < amt <= buyer: # guarded rule
    buyer -= amt # deduct

# Entrypoint
main() = 250
";
        let cfg = OmegaFmtConfig::default();
        let res = format_omega_source(src, &cfg).expect("format with comments ok");
        assert_eq!(res.comments_preserved, 8);
        assert!(res.formatted.contains("# File header comment"));
        assert!(res.formatted.contains("Vault { # vault entity"));
        assert!(res.formatted.contains("label = \"#not_a_comment\""));
        assert!(res.formatted.contains("buyer -= amt # deduct"));
        assert!(res.formatted.contains("# Entrypoint"));

        // Second pass preserves exact comment count and output.
        let res2 = format_omega_source(&res.formatted, &cfg).expect("re-format ok");
        assert_eq!(res2.formatted, res.formatted);
        assert_eq!(res2.comments_preserved, 8);
    }

    #[test]
    fn test_operator_spacing_normalization() {
        let src = "\
calc(x,y)=
  a=x+1-2*3/4%5
  b=a==0||a!=1&&!(x<=10&&x>=0)
  c=0<x<=100
  d=x??0
  e=items|>fold(0,add)
  neg=-42+-x
  msg=\"a+b==c&&d!=e\"
  when c&&!b:a+neg
  else:d-1
";
        let cfg = OmegaFmtConfig::default();
        let res = format_omega_source(src, &cfg).expect("operator spacing ok");
        let expected = "\
calc(x, y) = {
  a = x + 1 - 2 * 3 / 4 % 5
  b = a == 0 || a != 1 && !(x <= 10 && x >= 0)
  c = 0 < x <= 100
  d = x ?? 0
  e = items |> fold(0, add)
  neg = -42 + -x
  msg = \"a+b==c&&d!=e\"
  when c && !b: a + neg
  else: d - 1
}
";
        assert_eq!(res.formatted, expected);
        assert_eq!(
            format_omega_source(&res.formatted, &cfg)
                .expect("idempotent")
                .formatted,
            expected
        );
    }

    #[test]
    fn test_collapses_excessive_blank_lines_and_trailing_newline() {
        let src = "\n\n\n# top\n\n\n\na = 1\n\n\n\nb = 2\r\n\r\n\r\n";
        let cfg = OmegaFmtConfig::default();
        let res = format_omega_source(src, &cfg).expect("blank collapse ok");
        assert_eq!(res.formatted, "# top\n\na = 1\n\nb = 2\n");

        // Empty / whitespace-only input formats cleanly to empty string.
        let empty = format_omega_source("   \n\t\n", &cfg).expect("empty ok");
        assert_eq!(empty.formatted, "");
        assert_eq!(empty.lines_formatted, 0);
        assert!(check_omega_formatted("", &cfg).expect("empty check ok"));
    }

    #[test]
    fn test_rejects_forbidden_at_outside_strings_and_comments() {
        let bad1 = "@pure\nmain() = 1\n";
        let err1 = format_omega_source(bad1, &OmegaFmtConfig::default()).unwrap_err();
        assert!(err1.contains(ERR_OMEGA_NO_AT));
        assert!(err1.contains("line 1"));

        let bad2 = "main() = @invalid\n";
        let err2 = check_omega_formatted(bad2, &OmegaFmtConfig::default()).unwrap_err();
        assert!(err2.contains(ERR_OMEGA_NO_AT));
        assert!(err2.contains("col 10"));

        // `@` inside string literals and `#` comments MUST be allowed.
        let good = "# contact @ops\nemail() = \"ops@gift.dev\"\n";
        let res = format_omega_source(good, &OmegaFmtConfig::default()).expect("allowed @");
        assert_eq!(res.formatted, good);
        assert!(!res.changed);
    }

    #[test]
    fn test_rejects_unmatched_braces_and_unclosed_strings() {
        let err_rbrace = format_omega_source("a = 1\n}\n", &OmegaFmtConfig::default()).unwrap_err();
        assert!(err_rbrace.contains("E-FMT-UNMATCHED-RBRACE"));

        let err_lbrace =
            format_omega_source("Vault {\n  buyer = 1\n", &OmegaFmtConfig::default()).unwrap_err();
        assert!(err_lbrace.contains("E-FMT-UNCLOSED-LBRACE"));

        let err_str =
            format_omega_source("s = \"unterminated\n", &OmegaFmtConfig::default()).unwrap_err();
        assert!(err_str.contains("E-LEX-UNCLOSED-STR"));
    }

    #[test]
    fn test_match_and_when_else_formatting() {
        let src = "\
classify(code)=
  match code:
    0=>\"ok\"
    1=>\"warn\"
    _=>\"err\"
";
        let cfg = OmegaFmtConfig::default();
        let res = format_omega_source(src, &cfg).expect("match format ok");
        let expected = "\
classify(code) = {
  match code {
    0 => \"ok\"
    1 => \"warn\"
    _ => \"err\"
  }
}
";
        assert_eq!(res.formatted, expected);
        assert!(check_omega_formatted(&res.formatted, &cfg).expect("check ok"));
    }

    #[test]
    fn test_port_and_bind_formatting() {
        let src = "\
port Audit:
  tag(x)

bind Audit:
  tag(x)=x+42

run(v)=Audit.tag(v)
";
        let cfg = OmegaFmtConfig::default();
        let res = format_omega_source(src, &cfg).expect("port/bind ok");
        let expected = "\
port Audit {
  tag(x)
}

bind Audit {
  tag(x) = x + 42
}

run(v) = Audit.tag(v)
";
        assert_eq!(res.formatted, expected);
        assert!(check_omega_formatted(&res.formatted, &cfg).expect("check ok"));
    }

    #[test]
    fn test_check_omega_formatted_true_and_false() {
        let cfg = OmegaFmtConfig::default();
        assert!(!check_omega_formatted("main()=1+2", &cfg).expect("unformatted"));
        assert!(check_omega_formatted("main() = 1 + 2\n", &cfg).expect("formatted"));
    }

    #[test]
    fn test_inline_brace_expansion_and_idempotence() {
        let src = "when x>0 { y=1 } else { y=2 }\n";
        let cfg = OmegaFmtConfig::default();
        let res = format_omega_source(src, &cfg).expect("inline braces ok");
        let expected = "\
when x > 0 {
  y = 1
}
else {
  y = 2
}
";
        assert_eq!(res.formatted, expected);
        assert!(check_omega_formatted(&res.formatted, &cfg).expect("idempotent"));
    }

    #[test]
    fn test_rejects_bom_nul_and_bidi_controls() {
        let cfg = OmegaFmtConfig::default();
        assert!(
            format_omega_source("\u{FEFF}a = 1\n", &cfg)
                .unwrap_err()
                .contains("E-LEX-UTF8-BOM")
        );
        assert!(
            format_omega_source("a = 1\0\n", &cfg)
                .unwrap_err()
                .contains("E-LEX-NUL-BYTE")
        );
        assert!(
            format_omega_source("a = 1 # \u{202E}rtl\n", &cfg)
                .unwrap_err()
                .contains("E-LEX-BIDI")
        );
    }

    fn build_fuzz_program(idx: usize, rng: &mut SplitMix64, use_braces_input: bool) -> String {
        let mut src = String::new();
        let messy_sp = if rng.next_usize(2) == 0 { "" } else { "  " };
        let ind1 = if rng.next_usize(2) == 0 { "  " } else { "    " };
        let ind2 = if rng.next_usize(2) == 0 {
            "    "
        } else {
            "        "
        };
        let open = if use_braces_input { " {" } else { ":" };
        let eq_open = if use_braces_input { " = {" } else { " =" };
        let close1 = if use_braces_input { "}\n" } else { "" };
        let close2 = if use_braces_input {
            format!("{ind1}}}\n")
        } else {
            String::new()
        };

        let _ = writeln!(src, "# Case {idx} header (@safe in comment)");
        if rng.next_usize(2) == 0 {
            let _ = writeln!(src);
            let _ = writeln!(src);
        }

        match idx % 5 {
            0 => {
                // Stateful entity with invariants, chained inequalities, compound assignments, comments.
                let b = rng.range_i64(50, 2000);
                let s = rng.range_i64(0, 1000);
                let _ = writeln!(src, "Vault{idx}{open} # entity header");
                let _ = writeln!(src, "{ind1}# state fields");
                let _ = writeln!(src, "{ind1}buyer={b},seller={s}");
                let _ = writeln!(src, "{ind1}always buyer{messy_sp}>={messy_sp}0");
                let _ = writeln!(src, "{ind1}keep buyer{messy_sp}+{messy_sp}seller");
                let _ = writeln!(src, "{ind1}never buyer<0");
                let _ = writeln!(src);
                let _ = writeln!(src, "{ind1}pay(amt) when 0<amt<=buyer{open}");
                let _ = writeln!(src, "{ind2}buyer-=amt # debit");
                let _ = writeln!(src, "{ind2}seller+=amt");
                let _ = write!(src, "{close2}");
                let _ = write!(src, "{close1}");
                let _ = writeln!(src);
                let _ = writeln!(src, "main()={b}+{s}");
            }
            1 => {
                // Arithmetic rule + chained inequalities + when/else when/else + unary minus & `!`.
                let lo = rng.range_i64(-30, 10);
                let hi = lo + rng.range_i64(10, 80);
                let k = rng.range_i64(2, 15);
                let _ = writeln!(src, "eval_{idx}(x,lo,hi){eq_open}");
                let _ = writeln!(src, "{ind1}t=(x+{k})*3-x/2%7");
                let _ = writeln!(src, "{ind1}when lo<x<=hi&&!(x==0):t+-{k}");
                let _ = writeln!(src, "{ind1}else when x>=hi||x<lo:t-{k}");
                let _ = writeln!(src, "{ind1}else:-t");
                let _ = write!(src, "{close1}");
                let _ = writeln!(src);
                let _ = writeln!(src, "main()=eval_{idx}(-5,{lo},{hi})");
            }
            2 => {
                // Match expression with `=>` arms and string literals containing `@`, `#`, operators.
                let _ = writeln!(src, "route_{idx}(code){eq_open}");
                let _ = writeln!(src, "{ind1}# match dispatch");
                let _ = writeln!(src, "{ind1}match code{open}");
                let _ = writeln!(src, "{ind2}0=>\"ok@v1#0\"");
                let _ = writeln!(src, "{ind2}1=>\"a+b==c\"");
                let _ = writeln!(src, "{ind2}_=>\"fallback\"");
                let _ = write!(src, "{close2}");
                let _ = write!(src, "{close1}");
                let _ = writeln!(src);
                let _ = writeln!(src, "main()=route_{idx}(0)");
            }
            3 => {
                // Port + bind world boundary.
                let offset = rng.range_i64(1, 500);
                let _ = writeln!(src, "port Audit{idx}{open}");
                let _ = writeln!(src, "{ind1}tag(x)");
                let _ = write!(src, "{close1}");
                let _ = writeln!(src);
                let _ = writeln!(src, "bind Audit{idx}{open}");
                let _ = writeln!(src, "{ind1}tag(x)=x+{offset}");
                let _ = write!(src, "{close1}");
                let _ = writeln!(src);
                let _ = writeln!(src, "main()=Audit{idx}.tag(10)");
            }
            _ => {
                // Block `when` / `else` + string comparison + pipeline.
                let lim = rng.range_i64(10, 200);
                let _ = writeln!(src, "check_{idx}(tier,v){eq_open}");
                let _ = writeln!(src, "{ind1}when tier==\"vip\"&&0<=v<{lim}{open}");
                let _ = writeln!(src, "{ind2}v*2+1");
                let _ = write!(src, "{close2}");
                let _ = writeln!(src, "{ind1}else{open}");
                let _ = writeln!(src, "{ind2}v+0");
                let _ = write!(src, "{close2}");
                let _ = write!(src, "{close1}");
                let _ = writeln!(src);
                let _ = writeln!(src, "main()=check_{idx}(\"vip\",42)");
            }
        }

        src
    }

    #[test]
    fn test_100_case_deterministic_idempotence_fuzz() {
        let mut rng = SplitMix64::new(0x0000_0000_061F_7042);
        let brace_cfg = OmegaFmtConfig::default();
        let indent_cfg = OmegaFmtConfig {
            block_style: OmegaBlockStyle::IndentLayout,
            ..OmegaFmtConfig::default()
        };

        for idx in 0..100 {
            let use_braces_input = idx % 2 == 0;
            let src = build_fuzz_program(idx, &mut rng, use_braces_input);

            // 1. Format to ExplicitBraces & verify strict idempotence.
            let b1 = format_omega_source(&src, &brace_cfg)
                .unwrap_or_else(|e| panic!("case {idx} brace pass 1 failed: {e}\n{src}"));
            let b2 = format_omega_source(&b1.formatted, &brace_cfg)
                .unwrap_or_else(|e| panic!("case {idx} brace pass 2 failed: {e}"));
            assert_eq!(
                b1.formatted, b2.formatted,
                "case {idx} ExplicitBraces not idempotent"
            );
            assert!(!b2.changed, "case {idx} ExplicitBraces pass 2 reported changed");
            assert_eq!(
                b1.comments_preserved, b2.comments_preserved,
                "case {idx} comment count drifted in ExplicitBraces"
            );
            assert!(
                check_omega_formatted(&b1.formatted, &brace_cfg).expect("check brace ok"),
                "case {idx} check_omega_formatted failed for ExplicitBraces"
            );

            // 2. Format to IndentLayout & verify strict idempotence.
            let i1 = format_omega_source(&src, &indent_cfg)
                .unwrap_or_else(|e| panic!("case {idx} indent pass 1 failed: {e}\n{src}"));
            let i2 = format_omega_source(&i1.formatted, &indent_cfg)
                .unwrap_or_else(|e| panic!("case {idx} indent pass 2 failed: {e}"));
            assert_eq!(
                i1.formatted, i2.formatted,
                "case {idx} IndentLayout not idempotent"
            );
            assert!(!i2.changed, "case {idx} IndentLayout pass 2 reported changed");
            assert_eq!(
                i1.comments_preserved, i2.comments_preserved,
                "case {idx} comment count drifted in IndentLayout"
            );
            assert!(
                check_omega_formatted(&i1.formatted, &indent_cfg).expect("check indent ok"),
                "case {idx} check_omega_formatted failed for IndentLayout"
            );

            // 3. Cross-style round-trip: ExplicitBraces -> IndentLayout -> ExplicitBraces.
            let roundtrip = format_omega_source(&i1.formatted, &brace_cfg)
                .unwrap_or_else(|e| panic!("case {idx} cross-style roundtrip failed: {e}"));
            assert_eq!(
                roundtrip.formatted, b1.formatted,
                "case {idx} cross-style roundtrip mismatch"
            );
        }
    }
}
