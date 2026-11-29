// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! Lossless, error-recovering Concrete Syntax Tree (CST) for Gift v1.0.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]` and pure `std` only (zero external crates).
//!
//!   Strictly deterministic collections (`BTreeSet` only, zero `HashMap`/`HashSet`).
//!
//!   Never panics or aborts on malformed, truncated, or arbitrary UTF-8 input.
//!
//!   100% byte-exact lossless round-trip: `reconstruct_source(&res.root) == src` ALWAYS holds.
//!
//!   Panic-mode recovery at sync points (`;`, `}`, `fn`, `design`, `module`, `use`, `type`)
//!   with IDE/LSP symbol recovery even on incomplete files.

use std::collections::BTreeSet;

/// Maximum recursive block nesting depth before linear fallback recovery.
const MAX_BLOCK_DEPTH: usize = 256;

/// Concrete Syntax Tree node kind for Gift v1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CstKind {
    Root,
    ModuleDecl,
    UseDecl,
    FnDecl,
    DesignDecl,
    TypeDecl,
    Block,
    ErrorNode,
    Token,
    Whitespace,
    Comment,
}

/// A lossless CST node covering `[start_byte, end_byte)` in the original source.
///
/// Leaf nodes store their exact source slice in `text` and have empty `children`.
/// Composite nodes store child nodes in source order and have empty `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstNode {
    pub kind: CstKind,
    pub text: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub children: Vec<CstNode>,
}

/// A non-fatal syntax error recorded during lossless CST parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstError {
    pub message: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// Full result of lossless CST parsing, including diagnostics and recovered symbols.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstParseResult {
    pub root: CstNode,
    pub errors: Vec<CstError>,
    pub recovered_symbols: Vec<String>,
}

/// Reconstructs the exact original source string from any CST node.
///
/// For any `res = parse_lossless_cst(src)`, `reconstruct_source(&res.root) == src`
/// holds for all valid UTF-8 inputs.
pub fn reconstruct_source(node: &CstNode) -> String {
    let mut out = String::new();
    reconstruct_into(node, &mut out);
    out
}

fn reconstruct_into(node: &CstNode, out: &mut String) {
    if node.children.is_empty() {
        out.push_str(&node.text);
    } else {
        for child in &node.children {
            reconstruct_into(child, out);
        }
    }
}

/// Parses Gift v1.0 source text into a lossless, error-recovering CST.
///
/// Never panics or aborts on malformed or half-typed `.gift` code. Preserves every
/// byte (whitespace, comments, broken tokens), recovers at synchronization points
/// (`;`, `}`, `fn`, `design`, `module`, `use`, `type`), and extracts
/// `recovered_symbols` for IDE/LSP completion even on incomplete files.
pub fn parse_lossless_cst(src: &str) -> CstParseResult {
    let (tokens, lex_errors) = tokenize_lossless(src);
    let mut parser = CstParser::new(src.len(), tokens, lex_errors);
    parser.parse_root()
}

// ============================================================================
// Lossless Lexer
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawKind {
    Whitespace,
    Comment,
    Ident,
    Number,
    StringLit,
    CharLit,
    Punct,
    Invalid,
}

#[derive(Debug, Clone, Copy)]
struct RawToken<'a> {
    kind: RawKind,
    text: &'a str,
    start: usize,
    end: usize,
}

fn tokenize_lossless(src: &str) -> (Vec<RawToken<'_>>, Vec<CstError>) {
    let mut tokens = Vec::new();
    let mut errors = Vec::new();
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;

    while pos < len {
        let start = pos;
        let b = bytes[pos];

        // 1. ASCII whitespace fast-path or Unicode whitespace
        if b.is_ascii_whitespace() {
            pos += 1;
            while pos < len && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            // Extend through any contiguous Unicode whitespace
            while pos < len {
                if let Some(ch) = src[pos..].chars().next()
                    && ch.is_whitespace()
                {
                    pos += ch.len_utf8();
                    continue;
                }
                break;
            }
            tokens.push(RawToken {
                kind: RawKind::Whitespace,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        // Non-ASCII character check (could be Unicode whitespace, identifier, or invalid)
        if b >= 0x80
            && let Some(ch) = src[pos..].chars().next()
        {
            if ch.is_whitespace() {
                pos += ch.len_utf8();
                while pos < len {
                    if let Some(next_ch) = src[pos..].chars().next()
                        && next_ch.is_whitespace()
                    {
                        pos += next_ch.len_utf8();
                        continue;
                    }
                    break;
                }
                tokens.push(RawToken {
                    kind: RawKind::Whitespace,
                    text: &src[start..pos],
                    start,
                    end: pos,
                });
                continue;
            }
            if ch.is_alphabetic() {
                pos += ch.len_utf8();
                while pos < len {
                    if let Some(next_ch) = src[pos..].chars().next()
                        && (next_ch.is_alphanumeric() || next_ch == '_')
                    {
                        pos += next_ch.len_utf8();
                        continue;
                    }
                    break;
                }
                tokens.push(RawToken {
                    kind: RawKind::Ident,
                    text: &src[start..pos],
                    start,
                    end: pos,
                });
                continue;
            }
            pos += ch.len_utf8();
            errors.push(CstError {
                message: format!("unexpected character '{}'", ch),
                start_byte: start,
                end_byte: pos,
            });
            tokens.push(RawToken {
                kind: RawKind::Invalid,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        // 2. Comments: // line comment or /* nested block comment */
        if b == b'/' && pos + 1 < len && bytes[pos + 1] == b'/' {
            pos += 2;
            while pos < len && bytes[pos] != b'\n' && bytes[pos] != b'\r' {
                if bytes[pos] < 0x80 {
                    pos += 1;
                } else if let Some(ch) = src[pos..].chars().next() {
                    pos += ch.len_utf8();
                } else {
                    break;
                }
            }
            tokens.push(RawToken {
                kind: RawKind::Comment,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        if b == b'/' && pos + 1 < len && bytes[pos + 1] == b'*' {
            pos += 2;
            let mut depth = 1usize;
            while pos < len && depth > 0 {
                if bytes[pos] == b'/' && pos + 1 < len && bytes[pos + 1] == b'*' {
                    depth += 1;
                    pos += 2;
                } else if bytes[pos] == b'*' && pos + 1 < len && bytes[pos + 1] == b'/' {
                    depth -= 1;
                    pos += 2;
                } else if bytes[pos] < 0x80 {
                    pos += 1;
                } else if let Some(ch) = src[pos..].chars().next() {
                    pos += ch.len_utf8();
                } else {
                    break;
                }
            }
            if depth > 0 {
                errors.push(CstError {
                    message: String::from("unterminated block comment"),
                    start_byte: start,
                    end_byte: pos,
                });
            }
            tokens.push(RawToken {
                kind: RawKind::Comment,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        // 3. String literal: "..."
        if b == b'"' {
            pos += 1;
            let mut terminated = false;
            while pos < len {
                let cur = bytes[pos];
                if cur == b'\\' {
                    pos += 1;
                    if pos < len {
                        if bytes[pos] < 0x80 {
                            pos += 1;
                        } else if let Some(ch) = src[pos..].chars().next() {
                            pos += ch.len_utf8();
                        }
                    }
                } else if cur == b'"' {
                    pos += 1;
                    terminated = true;
                    break;
                } else if cur < 0x80 {
                    pos += 1;
                } else if let Some(ch) = src[pos..].chars().next() {
                    pos += ch.len_utf8();
                } else {
                    break;
                }
            }
            let kind = if terminated {
                RawKind::StringLit
            } else {
                errors.push(CstError {
                    message: String::from("unterminated string literal"),
                    start_byte: start,
                    end_byte: pos,
                });
                RawKind::Invalid
            };
            tokens.push(RawToken {
                kind,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        // 4. Char literal: '...'
        if b == b'\'' {
            pos += 1;
            let mut terminated = false;
            while pos < len {
                let cur = bytes[pos];
                if cur == b'\n' || cur == b'\r' {
                    break;
                }
                if cur == b'\\' {
                    pos += 1;
                    if pos < len {
                        if bytes[pos] < 0x80 {
                            pos += 1;
                        } else if let Some(ch) = src[pos..].chars().next() {
                            pos += ch.len_utf8();
                        }
                    }
                } else if cur == b'\'' {
                    pos += 1;
                    terminated = true;
                    break;
                } else if cur < 0x80 {
                    pos += 1;
                } else if let Some(ch) = src[pos..].chars().next() {
                    pos += ch.len_utf8();
                } else {
                    break;
                }
            }
            let kind = if terminated {
                RawKind::CharLit
            } else {
                errors.push(CstError {
                    message: String::from("unterminated character literal"),
                    start_byte: start,
                    end_byte: pos,
                });
                RawKind::Invalid
            };
            tokens.push(RawToken {
                kind,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        // 5. Identifiers & keywords
        if b.is_ascii_alphabetic() || b == b'_' {
            pos += 1;
            while pos < len {
                let cur = bytes[pos];
                if cur.is_ascii_alphanumeric() || cur == b'_' {
                    pos += 1;
                } else if cur >= 0x80 {
                    if let Some(ch) = src[pos..].chars().next()
                        && ch.is_alphanumeric()
                    {
                        pos += ch.len_utf8();
                        continue;
                    }
                    break;
                } else {
                    break;
                }
            }
            tokens.push(RawToken {
                kind: RawKind::Ident,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        // 6. Numeric literals (including Gift Decimal `10.50d` and Duration `30s`)
        if b.is_ascii_digit() {
            pos += 1;
            while pos < len && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
                pos += 1;
            }
            // Fractional part if '.' is immediately followed by an ASCII digit (avoids `1..10`)
            if pos + 1 < len && bytes[pos] == b'.' && bytes[pos + 1].is_ascii_digit() {
                pos += 1;
                while pos < len && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
                    pos += 1;
                }
            }
            tokens.push(RawToken {
                kind: RawKind::Number,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        // 7. Forbidden `@` attribute prefix in Gift v1.0 (`E-SYN-NO-AT-ATTR`)
        if b == b'@' {
            pos += 1;
            errors.push(CstError {
                message: format!(
                    "{}: '@' attributes are forbidden in Gift v1.0",
                    crate::diagnostic_catalog_ssot::ERR_E_SYN_NO_AT_ATTR
                ),
                start_byte: start,
                end_byte: pos,
            });
            tokens.push(RawToken {
                kind: RawKind::Invalid,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        // 8. Multi-character operators
        if let Some(op_len) = match_multi_char_punct(bytes, pos) {
            pos += op_len;
            tokens.push(RawToken {
                kind: RawKind::Punct,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        // 9. Single-character punctuation
        if is_single_char_punct(b) {
            pos += 1;
            tokens.push(RawToken {
                kind: RawKind::Punct,
                text: &src[start..pos],
                start,
                end: pos,
            });
            continue;
        }

        // 10. Any other ASCII byte (control chars, `$`, `` ` ``, etc.)
        pos += 1;
        errors.push(CstError {
            message: format!("unexpected token '{}'", &src[start..pos]),
            start_byte: start,
            end_byte: pos,
        });
        tokens.push(RawToken {
            kind: RawKind::Invalid,
            text: &src[start..pos],
            start,
            end: pos,
        });
    }

    (tokens, errors)
}

fn match_multi_char_punct(bytes: &[u8], pos: usize) -> Option<usize> {
    let rem = bytes.len().saturating_sub(pos);
    if rem >= 3 && bytes[pos] == b'.' && bytes[pos + 1] == b'.' && bytes[pos + 2] == b'=' {
        return Some(3);
    }
    if rem >= 2 {
        match (bytes[pos], bytes[pos + 1]) {
            (b'|', b'>')
            | (b'-', b'>')
            | (b'=', b'>')
            | (b':', b':')
            | (b'.', b'.')
            | (b'=', b'=')
            | (b'!', b'=')
            | (b'<', b'=')
            | (b'>', b'=')
            | (b'&', b'&')
            | (b'|', b'|')
            | (b'+', b'=')
            | (b'-', b'=')
            | (b'*', b'=')
            | (b'/', b'=') => return Some(2),
            _ => {}
        }
    }
    None
}

fn is_single_char_punct(b: u8) -> bool {
    matches!(
        b,
        b'{' | b'}'
            | b'('
            | b')'
            | b'['
            | b']'
            | b';'
            | b','
            | b':'
            | b'.'
            | b'='
            | b'+'
            | b'-'
            | b'*'
            | b'/'
            | b'%'
            | b'<'
            | b'>'
            | b'!'
            | b'&'
            | b'|'
            | b'^'
            | b'?'
            | b'#'
            | b'~'
    )
}

// ============================================================================
// Error-Recovering CST Parser
// ============================================================================

struct CstParser<'a> {
    src_len: usize,
    tokens: Vec<RawToken<'a>>,
    cursor: usize,
    errors: Vec<CstError>,
    recovered_symbols: Vec<String>,
    seen_symbols: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeclStart {
    Module,
    Use,
    Fn,
    Design,
    Type,
}

impl<'a> CstParser<'a> {
    fn new(src_len: usize, tokens: Vec<RawToken<'a>>, lex_errors: Vec<CstError>) -> Self {
        Self {
            src_len,
            tokens,
            cursor: 0,
            errors: lex_errors,
            recovered_symbols: Vec::new(),
            seen_symbols: BTreeSet::new(),
        }
    }

    fn is_eof(&self) -> bool {
        self.cursor >= self.tokens.len()
    }

    fn current_byte_offset(&self) -> usize {
        if let Some(tok) = self.tokens.get(self.cursor) {
            tok.start
        } else {
            self.src_len
        }
    }

    fn peek(&self) -> Option<RawToken<'a>> {
        self.tokens.get(self.cursor).copied()
    }

    fn peek_non_trivia_index(&self, start_idx: usize) -> Option<usize> {
        let mut idx = start_idx;
        while idx < self.tokens.len() {
            if !is_trivia(self.tokens[idx].kind) {
                return Some(idx);
            }
            idx += 1;
        }
        None
    }

    fn peek_non_trivia(&self) -> Option<RawToken<'a>> {
        self.peek_non_trivia_index(self.cursor)
            .map(|idx| self.tokens[idx])
    }

    fn bump_leaf(&mut self) -> Option<CstNode> {
        let tok = self.tokens.get(self.cursor).copied()?;
        self.cursor += 1;
        Some(raw_to_leaf(tok))
    }

    fn consume_trivia_into(&mut self, out: &mut Vec<CstNode>) {
        while let Some(tok) = self.peek() {
            if is_trivia(tok.kind) {
                self.cursor += 1;
                out.push(raw_to_leaf(tok));
            } else {
                break;
            }
        }
    }

    fn record_symbol(&mut self, sym: String) {
        if !sym.is_empty() && self.seen_symbols.insert(sym.clone()) {
            self.recovered_symbols.push(sym);
        }
    }

    fn push_error(&mut self, message: impl Into<String>, start_byte: usize, end_byte: usize) {
        self.errors.push(CstError {
            message: message.into(),
            start_byte,
            end_byte,
        });
    }

    /// Checks whether the current token starts a valid declaration, optionally
    /// preceded by visibility/effect modifiers (`pub`, `pure`, `effect`).
    fn classify_decl_start(&self) -> Option<DeclStart> {
        let mut idx = self.cursor;
        let first = *self.tokens.get(idx)?;
        if first.kind != RawKind::Ident {
            return None;
        }

        if let Some(kind) = keyword_to_decl_start(first.text) {
            return Some(kind);
        }

        if !is_decl_modifier(first.text) {
            return None;
        }

        // Skip consecutive modifiers separated by trivia to see if a declaration keyword follows.
        loop {
            idx = self.peek_non_trivia_index(idx + 1)?;
            let tok = self.tokens[idx];
            if tok.kind != RawKind::Ident {
                return None;
            }
            if let Some(kind) = keyword_to_decl_start(tok.text) {
                return Some(kind);
            }
            if !is_decl_modifier(tok.text) {
                return None;
            }
        }
    }

    fn consume_leading_modifiers(&mut self, children: &mut Vec<CstNode>) {
        while let Some(tok) = self.peek() {
            if tok.kind == RawKind::Ident && is_decl_modifier(tok.text) {
                if let Some(leaf) = self.bump_leaf() {
                    children.push(leaf);
                }
                self.consume_trivia_into(children);
            } else {
                break;
            }
        }
    }

    fn parse_root(&mut self) -> CstParseResult {
        let mut children = Vec::new();

        while !self.is_eof() {
            let tok = self.tokens[self.cursor];
            if is_trivia(tok.kind) {
                if let Some(leaf) = self.bump_leaf() {
                    children.push(leaf);
                }
                continue;
            }

            if let Some(decl_start) = self.classify_decl_start() {
                let node = self.parse_decl(decl_start, 0);
                children.push(node);
                continue;
            }

            if tok.kind == RawKind::Punct && tok.text == "}" {
                self.push_error(
                    "unexpected closing brace '}' at top level",
                    tok.start,
                    tok.end,
                );
                if let Some(leaf) = self.bump_leaf() {
                    children.push(CstNode {
                        kind: CstKind::ErrorNode,
                        text: leaf.text,
                        start_byte: leaf.start_byte,
                        end_byte: leaf.end_byte,
                        children: Vec::new(),
                    });
                }
                continue;
            }

            let err_node = self.parse_error_until_sync();
            children.push(err_node);
        }

        let root = make_composite(CstKind::Root, children, 0);
        CstParseResult {
            root,
            errors: std::mem::take(&mut self.errors),
            recovered_symbols: std::mem::take(&mut self.recovered_symbols),
        }
    }

    fn parse_decl(&mut self, decl_start: DeclStart, depth: usize) -> CstNode {
        match decl_start {
            DeclStart::Module => self.parse_module_decl(),
            DeclStart::Use => self.parse_use_decl(),
            DeclStart::Fn => self.parse_fn_decl(depth),
            DeclStart::Design => self.parse_design_decl(depth),
            DeclStart::Type => self.parse_type_decl(depth),
        }
    }

    /// Parses `module path.to.mod;` with error recovery on missing name or `;`.
    fn parse_module_decl(&mut self) -> CstNode {
        let start_pos = self.current_byte_offset();
        let mut children = Vec::new();
        self.consume_leading_modifiers(&mut children);

        // Consume `module` keyword
        if let Some(leaf) = self.bump_leaf() {
            children.push(leaf);
        }

        let mut path_parts: Vec<String> = Vec::new();

        // Parse dotted or `::`-separated module path
        while let Some(next_idx) = self.peek_non_trivia_index(self.cursor) {
            let next_tok = self.tokens[next_idx];
            if next_tok.kind == RawKind::Ident && !is_top_level_sync_keyword(next_tok.text) {
                self.consume_trivia_into(&mut children);
                if let Some(leaf) = self.bump_leaf() {
                    path_parts.push(leaf.text.clone());
                    children.push(leaf);
                }
                // Check for `.` or `::` separator
                if let Some(sep_idx) = self.peek_non_trivia_index(self.cursor) {
                    let sep_tok = self.tokens[sep_idx];
                    if sep_tok.kind == RawKind::Punct
                        && (sep_tok.text == "." || sep_tok.text == "::")
                    {
                        self.consume_trivia_into(&mut children);
                        if let Some(sep_leaf) = self.bump_leaf() {
                            children.push(sep_leaf);
                        }
                        continue;
                    }
                }
                break;
            } else {
                break;
            }
        }

        if path_parts.is_empty() {
            let err_pos = self.current_byte_offset();
            self.push_error("expected module name after 'module'", start_pos, err_pos);
        } else {
            self.record_symbol(path_parts.join("."));
        }

        // Expect `;` terminator or recover before next sync point
        if let Some(next_idx) = self.peek_non_trivia_index(self.cursor) {
            let next_tok = self.tokens[next_idx];
            if next_tok.kind == RawKind::Punct && next_tok.text == ";" {
                self.consume_trivia_into(&mut children);
                if let Some(semi) = self.bump_leaf() {
                    children.push(semi);
                }
            } else {
                let err_end = children.last().map_or(start_pos, |c| c.end_byte);
                self.push_error("expected ';' after module declaration", start_pos, err_end);
            }
        } else {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error("expected ';' after module declaration", start_pos, err_end);
        }

        make_composite(CstKind::ModuleDecl, children, start_pos)
    }

    /// Parses `use std.ledger;` / `use foo::bar as baz;` with error recovery.
    fn parse_use_decl(&mut self) -> CstNode {
        let start_pos = self.current_byte_offset();
        let mut children = Vec::new();
        self.consume_leading_modifiers(&mut children);

        // Consume `use` keyword
        if let Some(leaf) = self.bump_leaf() {
            children.push(leaf);
        }

        let mut path_parts: Vec<String> = Vec::new();
        let mut alias: Option<String> = None;
        let mut saw_as = false;
        let mut closed_with_semi = false;

        while let Some(next_idx) = self.peek_non_trivia_index(self.cursor) {
            let next_tok = self.tokens[next_idx];

            if next_tok.kind == RawKind::Punct && next_tok.text == ";" {
                self.consume_trivia_into(&mut children);
                if let Some(semi) = self.bump_leaf() {
                    children.push(semi);
                }
                closed_with_semi = true;
                break;
            }

            if is_sync_token(next_tok) {
                break;
            }

            // Stop at a new modifier that begins another declaration
            if next_tok.kind == RawKind::Ident && is_decl_modifier(next_tok.text) {
                break;
            }

            self.consume_trivia_into(&mut children);
            if let Some(leaf) = self.bump_leaf() {
                if next_tok.kind == RawKind::Ident {
                    if next_tok.text == "as" {
                        saw_as = true;
                    } else if saw_as {
                        alias = Some(leaf.text.clone());
                        saw_as = false;
                    } else {
                        path_parts.push(leaf.text.clone());
                    }
                }
                children.push(leaf);
            }
        }

        if let Some(alias_name) = alias {
            self.record_symbol(alias_name);
        } else if !path_parts.is_empty() {
            self.record_symbol(path_parts.join("."));
        } else {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error("expected import path after 'use'", start_pos, err_end);
        }

        if !closed_with_semi {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error("expected ';' after use declaration", start_pos, err_end);
        }

        make_composite(CstKind::UseDecl, children, start_pos)
    }

    /// Parses `[pub] [pure|effect] fn name<T>(params) -> Ret { body }` with recovery.
    fn parse_fn_decl(&mut self, depth: usize) -> CstNode {
        let start_pos = self.current_byte_offset();
        let mut children = Vec::new();
        self.consume_leading_modifiers(&mut children);

        // Consume `fn` keyword
        if let Some(leaf) = self.bump_leaf() {
            children.push(leaf);
        }

        // Parse function name
        if let Some(name_idx) = self.peek_non_trivia_index(self.cursor) {
            let name_tok = self.tokens[name_idx];
            if name_tok.kind == RawKind::Ident && !is_top_level_sync_keyword(name_tok.text) {
                self.consume_trivia_into(&mut children);
                if let Some(name_leaf) = self.bump_leaf() {
                    self.record_symbol(name_leaf.text.clone());
                    children.push(name_leaf);
                }
            } else {
                self.push_error(
                    "expected function name after 'fn'",
                    start_pos,
                    name_tok.start,
                );
            }
        } else {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error("expected function name after 'fn'", start_pos, err_end);
            return make_composite(CstKind::FnDecl, children, start_pos);
        }

        // Optional generic parameters `<...>`
        if let Some(next_tok) = self.peek_non_trivia()
            && next_tok.kind == RawKind::Punct
            && next_tok.text == "<"
        {
            self.consume_trivia_into(&mut children);
            self.consume_delimited_header(&mut children, "<", ">", "generic parameter list");
        }

        // Parameter list `(...)`
        if let Some(next_tok) = self.peek_non_trivia() {
            if next_tok.kind == RawKind::Punct && next_tok.text == "(" {
                self.consume_trivia_into(&mut children);
                self.consume_delimited_header(&mut children, "(", ")", "parameter list");
            } else {
                let err_end = children.last().map_or(start_pos, |c| c.end_byte);
                self.push_error(
                    "expected '(' for function parameter list",
                    start_pos,
                    err_end,
                );
            }
        } else {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error(
                "expected '(' for function parameter list",
                start_pos,
                err_end,
            );
            return make_composite(CstKind::FnDecl, children, start_pos);
        }

        // Return type / effect clause tokens up to `{` or `;` or sync point
        while let Some(next_idx) = self.peek_non_trivia_index(self.cursor) {
            let next_tok = self.tokens[next_idx];
            if next_tok.kind == RawKind::Punct && (next_tok.text == "{" || next_tok.text == ";") {
                break;
            }
            if is_sync_token(next_tok) {
                break;
            }
            if next_tok.kind == RawKind::Ident && is_decl_modifier(next_tok.text) {
                break;
            }
            self.consume_trivia_into(&mut children);
            if let Some(leaf) = self.bump_leaf() {
                children.push(leaf);
            }
        }

        // Function body `{ ... }` or signature terminator `;`
        if let Some(next_idx) = self.peek_non_trivia_index(self.cursor) {
            let next_tok = self.tokens[next_idx];
            if next_tok.kind == RawKind::Punct && next_tok.text == "{" {
                self.consume_trivia_into(&mut children);
                let block = self.parse_block(depth + 1);
                children.push(block);
            } else if next_tok.kind == RawKind::Punct && next_tok.text == ";" {
                self.consume_trivia_into(&mut children);
                if let Some(semi) = self.bump_leaf() {
                    children.push(semi);
                }
            } else {
                let err_end = children.last().map_or(start_pos, |c| c.end_byte);
                self.push_error(
                    "expected '{' or ';' to complete function declaration",
                    start_pos,
                    err_end,
                );
            }
        } else {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error(
                "expected '{' or ';' to complete function declaration",
                start_pos,
                err_end,
            );
        }

        make_composite(CstKind::FnDecl, children, start_pos)
    }

    /// Parses `[pub] design Name<T> { ... }` with recovery.
    fn parse_design_decl(&mut self, depth: usize) -> CstNode {
        let start_pos = self.current_byte_offset();
        let mut children = Vec::new();
        self.consume_leading_modifiers(&mut children);

        // Consume `design` keyword
        if let Some(leaf) = self.bump_leaf() {
            children.push(leaf);
        }

        // Parse design name
        if let Some(name_idx) = self.peek_non_trivia_index(self.cursor) {
            let name_tok = self.tokens[name_idx];
            if name_tok.kind == RawKind::Ident && !is_top_level_sync_keyword(name_tok.text) {
                self.consume_trivia_into(&mut children);
                if let Some(name_leaf) = self.bump_leaf() {
                    self.record_symbol(name_leaf.text.clone());
                    children.push(name_leaf);
                }
            } else {
                self.push_error(
                    "expected design name after 'design'",
                    start_pos,
                    name_tok.start,
                );
            }
        } else {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error("expected design name after 'design'", start_pos, err_end);
            return make_composite(CstKind::DesignDecl, children, start_pos);
        }

        // Optional header tokens (generics, bounds, implements) until `{` or sync point
        while let Some(next_idx) = self.peek_non_trivia_index(self.cursor) {
            let next_tok = self.tokens[next_idx];
            if next_tok.kind == RawKind::Punct && next_tok.text == "{" {
                break;
            }
            if is_sync_token(next_tok) {
                break;
            }
            if next_tok.kind == RawKind::Ident && is_decl_modifier(next_tok.text) {
                break;
            }
            self.consume_trivia_into(&mut children);
            if let Some(leaf) = self.bump_leaf() {
                children.push(leaf);
            }
        }

        // Design body `{ ... }`
        if let Some(next_idx) = self.peek_non_trivia_index(self.cursor) {
            let next_tok = self.tokens[next_idx];
            if next_tok.kind == RawKind::Punct && next_tok.text == "{" {
                self.consume_trivia_into(&mut children);
                let block = self.parse_block(depth + 1);
                children.push(block);
            } else {
                let err_end = children.last().map_or(start_pos, |c| c.end_byte);
                self.push_error("expected '{' for design body", start_pos, err_end);
            }
        } else {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error("expected '{' for design body", start_pos, err_end);
        }

        make_composite(CstKind::DesignDecl, children, start_pos)
    }

    /// Parses `[pub] type Name<T> = ...;` or `[pub] type Name<T> { ... }` with recovery.
    fn parse_type_decl(&mut self, depth: usize) -> CstNode {
        let start_pos = self.current_byte_offset();
        let mut children = Vec::new();
        self.consume_leading_modifiers(&mut children);

        // Consume `type` keyword
        if let Some(leaf) = self.bump_leaf() {
            children.push(leaf);
        }

        // Parse type name
        if let Some(name_idx) = self.peek_non_trivia_index(self.cursor) {
            let name_tok = self.tokens[name_idx];
            if name_tok.kind == RawKind::Ident && !is_top_level_sync_keyword(name_tok.text) {
                self.consume_trivia_into(&mut children);
                if let Some(name_leaf) = self.bump_leaf() {
                    self.record_symbol(name_leaf.text.clone());
                    children.push(name_leaf);
                }
            } else {
                self.push_error("expected type name after 'type'", start_pos, name_tok.start);
            }
        } else {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error("expected type name after 'type'", start_pos, err_end);
            return make_composite(CstKind::TypeDecl, children, start_pos);
        }

        // Consume type definition tokens until `;`, `{`, or sync point
        let mut completed = false;
        while let Some(next_idx) = self.peek_non_trivia_index(self.cursor) {
            let next_tok = self.tokens[next_idx];
            if next_tok.kind == RawKind::Punct && next_tok.text == ";" {
                self.consume_trivia_into(&mut children);
                if let Some(semi) = self.bump_leaf() {
                    children.push(semi);
                }
                completed = true;
                break;
            }
            if next_tok.kind == RawKind::Punct && next_tok.text == "{" {
                self.consume_trivia_into(&mut children);
                let block = self.parse_block(depth + 1);
                children.push(block);
                completed = true;
                break;
            }
            if is_sync_token(next_tok) {
                break;
            }
            if next_tok.kind == RawKind::Ident && is_decl_modifier(next_tok.text) {
                break;
            }
            self.consume_trivia_into(&mut children);
            if let Some(leaf) = self.bump_leaf() {
                children.push(leaf);
            }
        }

        if !completed {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error(
                "expected ';' or '{' to complete type declaration",
                start_pos,
                err_end,
            );
        }

        make_composite(CstKind::TypeDecl, children, start_pos)
    }

    /// Consumes a delimited header list such as `(...)` or `<...>`, stopping safely
    /// on `{`, `;`, `}`, top-level sync keywords, or EOF if the closing delimiter is missing.
    fn consume_delimited_header(
        &mut self,
        children: &mut Vec<CstNode>,
        open: &str,
        close: &str,
        label: &str,
    ) {
        let open_pos = self.current_byte_offset();
        if let Some(open_leaf) = self.bump_leaf() {
            children.push(open_leaf);
        }

        let mut nesting = 1usize;
        while !self.is_eof() && nesting > 0 {
            let tok = self.tokens[self.cursor];
            if is_trivia(tok.kind) {
                if let Some(leaf) = self.bump_leaf() {
                    children.push(leaf);
                }
                continue;
            }

            if tok.kind == RawKind::Punct && tok.text == open {
                nesting += 1;
                if let Some(leaf) = self.bump_leaf() {
                    children.push(leaf);
                }
                continue;
            }

            if tok.kind == RawKind::Punct && tok.text == close {
                nesting -= 1;
                if let Some(leaf) = self.bump_leaf() {
                    children.push(leaf);
                }
                continue;
            }

            // Recover immediately if a block or top-level declaration starts before closing delimiter
            if (tok.kind == RawKind::Punct
                && (tok.text == "{" || tok.text == "}" || tok.text == ";"))
                || (tok.kind == RawKind::Ident && is_top_level_sync_keyword(tok.text))
            {
                self.push_error(
                    format!("unclosed {}: expected '{}'", label, close),
                    open_pos,
                    tok.start,
                );
                return;
            }

            if let Some(leaf) = self.bump_leaf() {
                children.push(leaf);
            }
        }

        if nesting > 0 {
            let err_end = children.last().map_or(open_pos, |c| c.end_byte);
            self.push_error(
                format!("unclosed {}: expected '{}'", label, close),
                open_pos,
                err_end,
            );
        }
    }

    /// Parses a `{ ... }` block, preserving nested blocks and nested declarations.
    fn parse_block(&mut self, depth: usize) -> CstNode {
        let start_pos = self.current_byte_offset();
        let mut children = Vec::new();

        // Consume opening `{`
        if let Some(open_leaf) = self.bump_leaf() {
            children.push(open_leaf);
        }

        if depth > MAX_BLOCK_DEPTH {
            self.push_error(
                "maximum block nesting depth exceeded",
                start_pos,
                self.current_byte_offset(),
            );
            // Linear fallback: consume until matching depth returns to 0 or EOF
            let mut local_depth = 1usize;
            while !self.is_eof() && local_depth > 0 {
                let tok = self.tokens[self.cursor];
                if tok.kind == RawKind::Punct && tok.text == "{" {
                    local_depth += 1;
                } else if tok.kind == RawKind::Punct && tok.text == "}" {
                    local_depth -= 1;
                }
                if let Some(leaf) = self.bump_leaf() {
                    children.push(leaf);
                }
            }
            return make_composite(CstKind::ErrorNode, children, start_pos);
        }

        let mut closed = false;
        while !self.is_eof() {
            let tok = self.tokens[self.cursor];
            if is_trivia(tok.kind) {
                if let Some(leaf) = self.bump_leaf() {
                    children.push(leaf);
                }
                continue;
            }

            if tok.kind == RawKind::Punct && tok.text == "}" {
                if let Some(close_leaf) = self.bump_leaf() {
                    children.push(close_leaf);
                }
                closed = true;
                break;
            }

            if tok.kind == RawKind::Punct && tok.text == "{" {
                let nested = self.parse_block(depth + 1);
                children.push(nested);
                continue;
            }

            // Allow nested declarations inside `design { ... }` or function blocks so
            // inner methods/types are also structurally represented and symbol-recovered.
            if let Some(decl_start) = self.classify_decl_start() {
                let nested_decl = self.parse_decl(decl_start, depth);
                children.push(nested_decl);
                continue;
            }

            if let Some(leaf) = self.bump_leaf() {
                children.push(leaf);
            }
        }

        if !closed {
            let err_end = children.last().map_or(start_pos, |c| c.end_byte);
            self.push_error("unclosed block: expected '}'", start_pos, err_end);
        }

        make_composite(CstKind::Block, children, start_pos)
    }

    /// Consumes unexpected top-level tokens into a `CstKind::ErrorNode` until a
    /// synchronization point (`;`, `}`, `fn`, `design`, `module`, `use`, `type`) or EOF.
    fn parse_error_until_sync(&mut self) -> CstNode {
        let start_pos = self.current_byte_offset();
        let mut children = Vec::new();
        let mut already_invalid_only = true;

        // Always consume at least one token to guarantee forward progress.
        if let Some(first) = self.peek() {
            if first.kind != RawKind::Invalid {
                already_invalid_only = false;
            }
            if let Some(leaf) = self.bump_leaf() {
                children.push(leaf);
            }
            // If the first token itself was `;` or `}`, stop immediately after consuming it.
            if first.kind == RawKind::Punct && (first.text == ";" || first.text == "}") {
                let end_pos = children.last().map_or(start_pos, |c| c.end_byte);
                self.push_error(
                    format!("unexpected '{}' at top level", first.text),
                    start_pos,
                    end_pos,
                );
                return make_composite(CstKind::ErrorNode, children, start_pos);
            }
        }

        while !self.is_eof() {
            let tok = self.tokens[self.cursor];

            // Leave trailing trivia before a sync point outside the ErrorNode so the
            // CST stays clean and readable.
            if is_trivia(tok.kind) {
                if let Some(next_idx) = self.peek_non_trivia_index(self.cursor) {
                    let next_tok = self.tokens[next_idx];
                    if is_sync_token(next_tok) || self.starts_decl_at(next_idx) {
                        break;
                    }
                } else {
                    break;
                }
                if let Some(leaf) = self.bump_leaf() {
                    children.push(leaf);
                }
                continue;
            }

            if tok.kind == RawKind::Punct && tok.text == ";" {
                // Consume `;` as the statement terminator sync point, then stop.
                if let Some(semi) = self.bump_leaf() {
                    children.push(semi);
                }
                break;
            }

            if is_sync_token(tok) || self.classify_decl_start().is_some() {
                break;
            }

            if tok.kind != RawKind::Invalid {
                already_invalid_only = false;
            }
            if let Some(leaf) = self.bump_leaf() {
                children.push(leaf);
            }
        }

        let end_pos = children.last().map_or(start_pos, |c| c.end_byte);
        if !already_invalid_only {
            self.push_error(
                "unexpected tokens at top level; recovered at sync point",
                start_pos,
                end_pos,
            );
        }

        make_composite(CstKind::ErrorNode, children, start_pos)
    }

    fn starts_decl_at(&self, idx: usize) -> bool {
        let Some(first) = self.tokens.get(idx).copied() else {
            return false;
        };
        if first.kind != RawKind::Ident {
            return false;
        }
        if keyword_to_decl_start(first.text).is_some() {
            return true;
        }
        if !is_decl_modifier(first.text) {
            return false;
        }
        let mut cur = idx;
        loop {
            let Some(next_idx) = self.peek_non_trivia_index(cur + 1) else {
                return false;
            };
            let next_tok = self.tokens[next_idx];
            if next_tok.kind != RawKind::Ident {
                return false;
            }
            if keyword_to_decl_start(next_tok.text).is_some() {
                return true;
            }
            if !is_decl_modifier(next_tok.text) {
                return false;
            }
            cur = next_idx;
        }
    }
}

fn is_trivia(kind: RawKind) -> bool {
    matches!(kind, RawKind::Whitespace | RawKind::Comment)
}

fn is_decl_modifier(word: &str) -> bool {
    matches!(word, "pub" | "pure" | "effect")
}

fn keyword_to_decl_start(word: &str) -> Option<DeclStart> {
    match word {
        "module" => Some(DeclStart::Module),
        "use" => Some(DeclStart::Use),
        "fn" => Some(DeclStart::Fn),
        "design" => Some(DeclStart::Design),
        "type" => Some(DeclStart::Type),
        _ => None,
    }
}

fn is_top_level_sync_keyword(word: &str) -> bool {
    matches!(word, "fn" | "design" | "module" | "use" | "type")
}

fn is_sync_token(tok: RawToken<'_>) -> bool {
    (tok.kind == RawKind::Punct && (tok.text == ";" || tok.text == "}"))
        || (tok.kind == RawKind::Ident && is_top_level_sync_keyword(tok.text))
}

fn raw_to_leaf(tok: RawToken<'_>) -> CstNode {
    let kind = match tok.kind {
        RawKind::Whitespace => CstKind::Whitespace,
        RawKind::Comment => CstKind::Comment,
        RawKind::Invalid => CstKind::ErrorNode,
        RawKind::Ident
        | RawKind::Number
        | RawKind::StringLit
        | RawKind::CharLit
        | RawKind::Punct => CstKind::Token,
    };
    CstNode {
        kind,
        text: String::from(tok.text),
        start_byte: tok.start,
        end_byte: tok.end,
        children: Vec::new(),
    }
}

fn make_composite(kind: CstKind, children: Vec<CstNode>, fallback_pos: usize) -> CstNode {
    let start_byte = children.first().map_or(fallback_pos, |c| c.start_byte);
    let end_byte = children.last().map_or(fallback_pos, |c| c.end_byte);
    CstNode {
        kind,
        text: String::new(),
        start_byte,
        end_byte,
        children,
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_spans_contiguous(node: &CstNode) {
        assert!(
            node.start_byte <= node.end_byte,
            "invalid span {:?}: {}..{}",
            node.kind,
            node.start_byte,
            node.end_byte
        );
        if !node.children.is_empty() {
            assert_eq!(node.start_byte, node.children[0].start_byte);
            assert_eq!(
                node.end_byte,
                node.children[node.children.len() - 1].end_byte
            );
            for window in node.children.windows(2) {
                assert_eq!(
                    window[0].end_byte, window[1].start_byte,
                    "gap or overlap between {:?} and {:?}",
                    window[0].kind, window[1].kind
                );
            }
            for child in &node.children {
                assert_spans_contiguous(child);
            }
        }
    }

    #[test]
    fn roundtrip_valid_gift_program_zero_errors() {
        let src = r#"// Gift v1.0 Ledger Vault
/* Nested /* block */ comment */
module bank.ledger;

use std.decimal;
use std.collections as cols;

pub type AccountId = u64;

pub design Vault {
    fn deposit(amount: Decimal) -> Decimal {
        amount + 10.50d
    }
}

pub pure fn transfer(from: AccountId, to: AccountId) -> u64 {
    from + to
}
"#;

        let res = parse_lossless_cst(src);
        assert_eq!(reconstruct_source(&res.root), src);
        assert_eq!(res.root.kind, CstKind::Root);
        assert_eq!(res.root.start_byte, 0);
        assert_eq!(res.root.end_byte, src.len());
        assert_spans_contiguous(&res.root);
        assert!(res.errors.is_empty(), "unexpected errors: {:?}", res.errors);
        assert_eq!(
            res.recovered_symbols,
            vec![
                "bank.ledger",
                "std.decimal",
                "cols",
                "AccountId",
                "Vault",
                "deposit",
                "transfer",
            ]
        );
    }

    #[test]
    fn roundtrip_empty_and_whitespace_only() {
        for src in ["", "   \n\t\r\n  ", "// only a comment", "/* block */"] {
            let res = parse_lossless_cst(src);
            assert_eq!(reconstruct_source(&res.root), src);
            assert_spans_contiguous(&res.root);
            assert!(res.errors.is_empty());
        }
    }

    #[test]
    fn recovers_symbols_after_syntax_errors_and_forbidden_at() {
        let src = r#"module broken.mod
@forbidden_attr(123)
??? stray garbage === 42
fn half_typed(x: Int,
design RecoveredVault {
    fn settle(val: Int) -> Int {
        val + 1
    }
}
type RecoveredId = u64;
"#;

        let res = parse_lossless_cst(src);
        assert_eq!(reconstruct_source(&res.root), src);
        assert_spans_contiguous(&res.root);
        assert!(
            !res.errors.is_empty(),
            "expected syntax errors to be recorded"
        );
        assert!(
            res.errors.iter().any(|e| e
                .message
                .contains(crate::diagnostic_catalog_ssot::ERR_E_SYN_NO_AT_ATTR)),
            "expected E-SYN-NO-AT-ATTR error, got: {:?}",
            res.errors
        );
        assert!(res.recovered_symbols.contains(&String::from("broken.mod")));
        assert!(res.recovered_symbols.contains(&String::from("half_typed")));
        assert!(
            res.recovered_symbols
                .contains(&String::from("RecoveredVault"))
        );
        assert!(res.recovered_symbols.contains(&String::from("settle")));
        assert!(res.recovered_symbols.contains(&String::from("RecoveredId")));
    }

    #[test]
    fn roundtrip_half_typed_unclosed_blocks_strings_and_comments() {
        let cases = [
            "fn incomplete(",
            "fn incomplete(a: Int { let s = \"unterminated string",
            "design Unclosed { fn inner() { /* unclosed /* nested comment",
            "type Incomplete =",
            "use std.",
            "module ",
            "}}} ;;; fn after_braces() -> Int { 7 }",
            "pub fn utf8_emoji() { let x = \"🚀 café \u{65E5}\u{672C}\u{8A9E}\"; 'a",
        ];

        for src in cases {
            let res = parse_lossless_cst(src);
            assert_eq!(
                reconstruct_source(&res.root),
                src,
                "failed byte-exact roundtrip for: {:?}",
                src
            );
            assert_spans_contiguous(&res.root);
            assert!(
                !res.errors.is_empty(),
                "expected at least one error for broken input: {:?}",
                src
            );
        }
    }

    #[test]
    fn recovers_symbol_after_stray_closing_braces_and_semicolons() {
        let src = "}}} ;;; fn surviving_fn() -> Int { 99 }";
        let res = parse_lossless_cst(src);
        assert_eq!(reconstruct_source(&res.root), src);
        assert_spans_contiguous(&res.root);
        assert!(!res.errors.is_empty());
        assert_eq!(res.recovered_symbols, vec!["surviving_fn"]);
    }

    #[test]
    fn handles_deeply_nested_blocks_without_stack_overflow() {
        let mut src = String::from("fn deep() ");
        for _ in 0..400 {
            src.push('{');
        }
        for _ in 0..400 {
            src.push('}');
        }
        let res = parse_lossless_cst(&src);
        assert_eq!(reconstruct_source(&res.root), src);
        assert_spans_contiguous(&res.root);
        assert!(res.recovered_symbols.contains(&String::from("deep")));
        assert!(
            res.errors
                .iter()
                .any(|e| e.message.contains("maximum block nesting depth"))
        );
    }

    #[test]
    fn verifies_all_cst_kinds_produced() {
        let src = r#"// header
module demo.core;
use std.io;
type Balance = u64;
design Ledger {
    fn credit(v: Balance) -> Balance { v }
}
@bad
"#;
        let res = parse_lossless_cst(src);
        assert_eq!(reconstruct_source(&res.root), src);
        assert_spans_contiguous(&res.root);

        let mut kinds = BTreeSet::new();
        fn collect(node: &CstNode, out: &mut BTreeSet<CstKind>) {
            out.insert(node.kind);
            for child in &node.children {
                collect(child, out);
            }
        }
        collect(&res.root, &mut kinds);

        for expected in [
            CstKind::Root,
            CstKind::ModuleDecl,
            CstKind::UseDecl,
            CstKind::FnDecl,
            CstKind::DesignDecl,
            CstKind::TypeDecl,
            CstKind::Block,
            CstKind::ErrorNode,
            CstKind::Token,
            CstKind::Whitespace,
            CstKind::Comment,
        ] {
            assert!(
                kinds.contains(&expected),
                "missing expected CstKind::{:?} in {:?}",
                expected,
                kinds
            );
        }
    }
}
