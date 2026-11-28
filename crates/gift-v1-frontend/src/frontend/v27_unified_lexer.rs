// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)
// @spec(ADR-072) P-1 22-keyword zero-overload lexicon alignment (16 global + 4 contextual + 2 loop-domain)
// @spec(ADR-073) Lexicographic constrained multi-objective Pareto and edge boundary lock
// @spec(ADR-074) Full alignment of 7 extended literal classes (HexLit/BinLit/OctLit/SciLit/RawStrLit/ByteStrLit/TripleStrLit)
#![forbid(unsafe_code)]

//! Gift unified lexer aligned with the single P-1 22-keyword zero-overload SSOT
//! (`ADR-072` / `ADR-073` and `docs/spec/ref/tokens.json`).
//!
//! Constraints:
//!
//!   Single P-1 22-keyword SSOT (`16 global + 4 contextual + 2 loop-domain` across
//!   `P1_GLOBAL_KEYWORDS[16]`, `P1_CONTEXTUAL_KEYWORDS[4]`, and `P1_LOOP_DOMAIN_KEYWORDS[2]`):
//!   16 global keywords (`type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`,
//!   `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`),
//!   4 contextual keywords (`in`, `by`, `within`, `round`), and 2 loop-domain keywords (`break`, `continue`);
//!
//!   Retains legacy `GLOBAL_KEYWORDS` and `TokenKind` public signatures for downstream CST/lowerer/CLI compatibility;
//!
//!   Single `{ ... }` block mode (zero indentation tokens);
//!
//!   Explicitly distinguishes single underscore `_` from module-private `_helper` identifiers (FE-04);
//!
//!   Hard-rejects `?.` optional chaining and `@` attribute prefixes.

/// Legacy compatibility subset (14 keywords) retained for downstream compatibility;
/// the active P-1 22-keyword SSOT is `16 global + 4 contextual + 2 loop-domain`
/// (`P1_GLOBAL_KEYWORDS` + `P1_CONTEXTUAL_KEYWORDS` + `P1_LOOP_DOMAIN_KEYWORDS`).
pub const GLOBAL_KEYWORDS: [&str; 14] = [
    "always", "keep", "never", "when", "else", "check", "match", "for", "port", "bind", "unit",
    "decide", "true", "false",
];

/// Legacy compatibility subset (3 contextual keywords); see `P1_CONTEXTUAL_KEYWORDS` (4 contextual keywords) for the active P-1 22-keyword SSOT.
pub const CONTEXTUAL_KEYWORDS: [&str; 3] = ["by", "within", "round"];

/// 2 loop-domain keywords (type `Never`, valid only inside `for` loop bodies).
pub const LOOP_KEYWORDS: [&str; 2] = ["break", "continue"];

/// P-1 22-keyword zero-overload SSOT (ADR-072 / ADR-073, `docs/spec/ref/tokens.json`): 16 global keywords.
pub const P1_GLOBAL_KEYWORDS: [&str; 16] = [
    "type", "fn", "port", "unit", "bind", "always", "keep", "never", "when", "else", "check",
    "match", "for", "decide", "true", "false",
];

/// P-1 22-keyword zero-overload SSOT (ADR-072 / ADR-073, `docs/spec/ref/tokens.json`): 4 contextual keywords.
pub const P1_CONTEXTUAL_KEYWORDS: [&str; 4] = ["in", "by", "within", "round"];

/// P-1 22-keyword zero-overload SSOT (ADR-072 / ADR-073, `docs/spec/ref/tokens.json`): 2 loop-domain keywords.
pub const P1_LOOP_DOMAIN_KEYWORDS: [&str; 2] = ["break", "continue"];

/// P-1 22-keyword zero-overload classification result (16 global + 4 contextual + 2 loop-domain; ADR-072 / ADR-073).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum P1KeywordClass {
    /// 16 global reserved keywords (`P1_GLOBAL_KEYWORDS`).
    Global,
    /// 4 contextual keywords (`P1_CONTEXTUAL_KEYWORDS`).
    Contextual,
    /// 2 loop-domain keywords (`P1_LOOP_DOMAIN_KEYWORDS`).
    LoopDomain,
    /// Not a P-1 keyword (ordinary identifier or retired legacy keyword).
    NotAKeyword,
}

/// Classifies a lexeme under the P-1 22-keyword zero-overload SSOT (`ADR-072` / `ADR-073`).
///
/// Matches `docs/spec/ref/tokens.json` 22/22 (16 global + 4 contextual + 2 loop-domain)
/// and explicitly rejects retired legacy keywords (such as `pub`, `let`, `var`, `if`, `while`, `return`, `as`).
pub fn classify_p1_keyword(lexeme: &str) -> P1KeywordClass {
    match lexeme {
        "type" | "fn" | "port" | "unit" | "bind" | "always" | "keep" | "never" | "when"
        | "else" | "check" | "match" | "for" | "decide" | "true" | "false" => {
            P1KeywordClass::Global
        }
        "in" | "by" | "within" | "round" => P1KeywordClass::Contextual,
        "break" | "continue" => P1KeywordClass::LoopDomain,
        // Explicitly reject retired legacy keywords
        "pub" | "let" | "var" | "if" | "while" | "return" | "as" => P1KeywordClass::NotAKeyword,
        _ => P1KeywordClass::NotAKeyword,
    }
}

/// Source byte offsets and line/column span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: u32,
    pub end: u32,
    pub line: u32,
    pub col: u32,
}

impl Span {
    pub const fn new(start: u32, end: u32, line: u32, col: u32) -> Self {
        Self {
            start,
            end,
            line,
            col,
        }
    }

    pub const fn merge(self, other: Self) -> Self {
        Self {
            start: self.start,
            end: other.end,
            line: self.line,
            col: self.col,
        }
    }
}

/// Identifier visibility (FE-04: `_helper` is module-private; single `_` is a wildcard).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    ModulePrivate,
}

/// Determines visibility from an identifier's prefix (FE-04).
pub fn visibility_of(name: &str) -> Visibility {
    if name.starts_with('_') && name.len() > 1 {
        Visibility::ModulePrivate
    } else {
        Visibility::Public
    }
}

/// Lexical diagnostic error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexDiagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

/// Lexical token kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    // 14 legacy global keywords (subset of the 16 P-1 global keywords)
    KwAlways,
    KwKeep,
    KwNever,
    KwWhen,
    KwElse,
    KwCheck,
    KwMatch,
    KwFor,
    KwPort,
    KwBind,
    KwUnit,
    KwDecide,
    KwTrue,
    KwFalse,
    // Remaining 2 P-1 global keywords + 2 loop-domain keywords (the 4 contextual keywords remain `Ident`)
    KwType,
    KwFn,
    KwBreak,
    KwContinue,

    // Identifiers, single underscore, and literals
    Ident,
    Underscore,
    IntLit,
    FloatLit,
    DurationLit,
    StrLit,
    // ADR-074 7 extended literal classes (aligned with docs/spec/ref/tokens.json & grammar.ebnf)
    HexLit,
    BinLit,
    OctLit,
    SciLit,
    RawStrLit,
    ByteStrLit,
    TripleStrLit,

    // Unique state-transition operators
    ArrowLeft, // <-
    PlusEq,    // +=
    MinusEq,   // -=

    // Delimiters (single `{ ... }` block mode only)
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,

    // Punctuation and arrows
    Comma,
    Colon,
    Semicolon,
    Dot,
    DotDot,
    DotDotEq,
    Arrow,    // ->
    FatArrow, // =>
    Pipe,     // |
    Question, // ?

    // Assignment, comparison, logical, and arithmetic operators
    Eq,
    EqEq,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    AndAnd,
    OrOr,
    Bang,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,

    Eof,
}

/// Token with source span and original lexeme slice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub lexeme: String,
    pub span: Span,
}

/// Lexer output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexOutput {
    pub tokens: Vec<Token>,
    pub diagnostics: Vec<LexDiagnostic>,
}

/// Hard upper bound on lexer input size (16 MiB) to prevent memory/CPU DoS.
pub const MAX_LEX_INPUT_BYTES: usize = 16 * 1024 * 1024;

/// Returns `true` if `ch` is a Unicode Bidirectional control character used in Trojan Source attacks.
fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{061C}'
    )
}

/// Runs full lexical scanning on Gift P-1 source code (legacy-compatible mode).
pub fn lex(source: &str) -> LexOutput {
    lex_with_mode(source, false)
}

/// Runs strict Gift P-1 lexical scanning, rejecting forbidden block comments (`/* ... */`),
/// semicolons (`;`), and raw floating-point literals (`FloatLit`).
pub fn lex_strict_p1(src: &str) -> LexOutput {
    lex_with_mode(src, true)
}

fn lex_with_mode(source: &str, strict_p1: bool) -> LexOutput {
    if source.len() > MAX_LEX_INPUT_BYTES {
        return LexOutput {
            tokens: vec![Token {
                kind: TokenKind::Eof,
                lexeme: String::new(),
                span: Span::new(0, 0, 1, 1),
            }],
            diagnostics: vec![LexDiagnostic {
                code: "E-LEX-INPUT-TOO-LARGE",
                message: format!(
                    "输入源码大小 {} 字节超过词法分析器上限 {} 字节",
                    source.len(),
                    MAX_LEX_INPUT_BYTES
                ),
                span: Span::new(0, 0, 1, 1),
            }],
        };
    }

    if !source.is_ascii() {
        let mut bidi_diagnostics = Vec::new();
        let mut line: u32 = 1;
        let mut col: u32 = 1;
        for (byte_idx, ch) in source.char_indices() {
            if is_bidi_control(ch) {
                let end = byte_idx.saturating_add(ch.len_utf8());
                bidi_diagnostics.push(LexDiagnostic {
                    code: "E-SYN-BIDI-TROJAN",
                    message: format!(
                        "检测到非法 Unicode 双向控制字符 U+{:04X}（Trojan Source 拒绝）",
                        ch as u32
                    ),
                    span: Span::new(byte_idx as u32, end as u32, line, col),
                });
            }
            if ch == '\n' {
                line = line.saturating_add(1);
                col = 1;
            } else {
                col = col.saturating_add(1);
            }
        }
        if !bidi_diagnostics.is_empty() {
            return LexOutput {
                tokens: vec![Token {
                    kind: TokenKind::Eof,
                    lexeme: String::new(),
                    span: Span::new(0, 0, 1, 1),
                }],
                diagnostics: bidi_diagnostics,
            };
        }
    }

    let mut scanner = Lexer::new(source, strict_p1);
    scanner.run();
    LexOutput {
        tokens: scanner.tokens,
        diagnostics: scanner.diagnostics,
    }
}

#[derive(Clone, Copy)]
enum Radix {
    Hex,
    Bin,
    Oct,
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: u32,
    col: u32,
    strict_p1: bool,
    tokens: Vec<Token>,
    diagnostics: Vec<LexDiagnostic>,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str, strict_p1: bool) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            line: 1,
            col: 1,
            strict_p1,
            tokens: Vec::with_capacity(src.len() / 4 + 1),
            diagnostics: Vec::new(),
        }
    }

    fn run(&mut self) {
        while !self.is_eof() {
            self.skip_whitespace_and_comments();
            if self.is_eof() {
                break;
            }
            self.scan_token();
        }
        let eof_pos = self.pos as u32;
        self.tokens.push(Token {
            kind: TokenKind::Eof,
            lexeme: String::new(),
            span: Span::new(eof_pos, eof_pos, self.line, self.col),
        });
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_next(&self) -> Option<u8> {
        self.bytes.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(b)
    }

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            while let Some(b) = self.peek() {
                if b.is_ascii_whitespace() {
                    self.advance();
                } else {
                    break;
                }
            }
            if self.peek() == Some(b'/') && self.peek_next() == Some(b'/') {
                while let Some(b) = self.peek() {
                    self.advance();
                    if b == b'\n' {
                        break;
                    }
                }
                continue;
            }
            if self.peek() == Some(b'/') && self.peek_next() == Some(b'*') {
                let start = self.pos as u32;
                let line = self.line;
                let col = self.col;
                self.advance();
                self.advance();
                let mut depth: u32 = 1;
                while !self.is_eof() && depth > 0 {
                    if self.peek() == Some(b'/') && self.peek_next() == Some(b'*') {
                        self.advance();
                        self.advance();
                        depth += 1;
                    } else if self.peek() == Some(b'*') && self.peek_next() == Some(b'/') {
                        self.advance();
                        self.advance();
                        depth -= 1;
                    } else {
                        self.advance();
                    }
                }
                if self.strict_p1 {
                    self.diagnostics.push(LexDiagnostic {
                        code: "E-SYN-FORBIDDEN-BLOCK-COMMENT",
                        message: "Gift P-1 禁止使用块注释 `/* ... */`，请改用单行注释 `//`"
                            .to_string(),
                        span: Span::new(start, self.pos as u32, line, col),
                    });
                }
                if depth > 0 {
                    self.diagnostics.push(LexDiagnostic {
                        code: "E-LEX-UNTERMINATED-COMMENT",
                        message: "未闭合的块注释 `/* ... */`".to_string(),
                        span: Span::new(start, self.pos as u32, line, col),
                    });
                }
                continue;
            }
            break;
        }
    }

    fn scan_token(&mut self) {
        let start = self.pos;
        let line = self.line;
        let col = self.col;
        let Some(b) = self.advance() else {
            return;
        };

        match b {
            b'(' => self.push(TokenKind::LParen, start, line, col),
            b')' => self.push(TokenKind::RParen, start, line, col),
            b'{' => self.push(TokenKind::LBrace, start, line, col),
            b'}' => self.push(TokenKind::RBrace, start, line, col),
            b'[' => self.push(TokenKind::LBracket, start, line, col),
            b']' => self.push(TokenKind::RBracket, start, line, col),
            b',' => self.push(TokenKind::Comma, start, line, col),
            b':' => self.push(TokenKind::Colon, start, line, col),
            b';' => {
                if self.strict_p1 {
                    self.diagnostics.push(LexDiagnostic {
                        code: "E-SYN-FORBIDDEN-SEMICOLON",
                        message: "Gift P-1 禁止使用分号 `;` 语句终结符，请使用换行分隔语句"
                            .to_string(),
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
                }
                self.push(TokenKind::Semicolon, start, line, col);
            }
            b'*' => self.push(TokenKind::Star, start, line, col),
            b'/' => self.push(TokenKind::Slash, start, line, col),
            b'%' => self.push(TokenKind::Percent, start, line, col),
            b'.' => {
                if self.peek() == Some(b'.') {
                    self.advance();
                    if self.peek() == Some(b'=') {
                        self.advance();
                        self.push(TokenKind::DotDotEq, start, line, col);
                    } else {
                        self.push(TokenKind::DotDot, start, line, col);
                    }
                } else {
                    self.push(TokenKind::Dot, start, line, col);
                }
            }
            b'+' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    self.push(TokenKind::PlusEq, start, line, col);
                } else {
                    self.push(TokenKind::Plus, start, line, col);
                }
            }
            b'-' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    self.push(TokenKind::MinusEq, start, line, col);
                } else if self.peek() == Some(b'>') {
                    self.advance();
                    self.push(TokenKind::Arrow, start, line, col);
                } else {
                    self.push(TokenKind::Minus, start, line, col);
                }
            }
            b'<' => {
                if self.peek() == Some(b'-') {
                    self.advance();
                    self.push(TokenKind::ArrowLeft, start, line, col);
                } else if self.peek() == Some(b'=') {
                    self.advance();
                    self.push(TokenKind::LtEq, start, line, col);
                } else {
                    self.push(TokenKind::Lt, start, line, col);
                }
            }
            b'>' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    self.push(TokenKind::GtEq, start, line, col);
                } else {
                    self.push(TokenKind::Gt, start, line, col);
                }
            }
            b'=' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    self.push(TokenKind::EqEq, start, line, col);
                } else if self.peek() == Some(b'>') {
                    self.advance();
                    self.push(TokenKind::FatArrow, start, line, col);
                } else {
                    self.push(TokenKind::Eq, start, line, col);
                }
            }
            b'!' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    self.push(TokenKind::BangEq, start, line, col);
                } else {
                    self.push(TokenKind::Bang, start, line, col);
                }
            }
            b'&' => {
                if self.peek() == Some(b'&') {
                    self.advance();
                    self.push(TokenKind::AndAnd, start, line, col);
                } else {
                    self.diagnostics.push(LexDiagnostic {
                        code: "E-LEX-UNEXPECTED-CHAR",
                        message: "不支持单独的 `&`，逻辑与请使用 `&&`".to_string(),
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
                }
            }
            b'|' => {
                if self.peek() == Some(b'|') {
                    self.advance();
                    self.push(TokenKind::OrOr, start, line, col);
                } else {
                    self.push(TokenKind::Pipe, start, line, col);
                }
            }
            b'?' => {
                if self.peek() == Some(b'.') {
                    self.advance();
                    self.diagnostics.push(LexDiagnostic {
                        code: "E-SYN-FORBIDDEN-OPT-CHAIN",
                        message: "Gift v2.4+ 禁止使用 `?.` 可选链，请使用显式 `match` 或 `check`"
                            .to_string(),
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
                } else {
                    self.push(TokenKind::Question, start, line, col);
                }
            }
            b'@' => {
                self.diagnostics.push(LexDiagnostic {
                    code: "E-SYN-NO-AT-ATTR",
                    message: "Gift v2.4+ 禁止 `@` 属性前缀语法".to_string(),
                    span: Span::new(start as u32, self.pos as u32, line, col),
                });
            }
            b'"' => {
                if self.peek() == Some(b'"') && self.peek_next() == Some(b'"') {
                    self.advance();
                    self.advance();
                    self.scan_triple_string(start, line, col);
                } else {
                    self.scan_string(start, line, col);
                }
            }
            b'0'..=b'9' => self.scan_number(start, line, col),
            b'r' => {
                if let Some(hash_count) = self.peek_raw_string_hashes(self.pos) {
                    self.scan_raw_string(start, line, col, hash_count, false);
                } else {
                    self.scan_ident_or_keyword(start, line, col);
                }
            }
            b'b' => {
                if self.peek() == Some(b'"') {
                    self.scan_byte_string(start, line, col);
                } else if self.peek() == Some(b'r') {
                    if let Some(hash_count) = self.peek_raw_string_hashes(self.pos + 1) {
                        self.advance();
                        self.scan_raw_string(start, line, col, hash_count, true);
                    } else {
                        self.scan_ident_or_keyword(start, line, col);
                    }
                } else {
                    self.scan_ident_or_keyword(start, line, col);
                }
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.scan_ident_or_keyword(start, line, col),
            other => {
                self.diagnostics.push(LexDiagnostic {
                    code: "E-LEX-UNEXPECTED-CHAR",
                    message: format!("非法字符 `{}` (0x{:02X})", other as char, other),
                    span: Span::new(start as u32, self.pos as u32, line, col),
                });
            }
        }
    }

    fn scan_string(&mut self, start: usize, line: u32, col: u32) {
        let mut value = String::new();
        while let Some(b) = self.advance() {
            match b {
                b'"' => {
                    self.tokens.push(Token {
                        kind: TokenKind::StrLit,
                        lexeme: value,
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
                    return;
                }
                b'\\' => {
                    let Some(esc) = self.advance() else {
                        break;
                    };
                    match esc {
                        b'n' => value.push('\n'),
                        b'r' => value.push('\r'),
                        b't' => value.push('\t'),
                        b'"' => value.push('"'),
                        b'\\' => value.push('\\'),
                        other => {
                            self.diagnostics.push(LexDiagnostic {
                                code: "E-LEX-INVALID-ESCAPE",
                                message: format!("无效的字符串转义 `\\{}`", other as char),
                                span: Span::new(start as u32, self.pos as u32, line, col),
                            });
                            value.push(other as char);
                        }
                    }
                }
                b'\n' => {
                    self.diagnostics.push(LexDiagnostic {
                        code: "E-LEX-UNTERMINATED-STRING",
                        message: "字符串字面量未闭合".to_string(),
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
                    return;
                }
                other => value.push(other as char),
            }
        }
        self.diagnostics.push(LexDiagnostic {
            code: "E-LEX-UNTERMINATED-STRING",
            message: "字符串字面量在文件末尾未闭合".to_string(),
            span: Span::new(start as u32, self.pos as u32, line, col),
        });
    }

    fn peek_raw_string_hashes(&self, offset: usize) -> Option<usize> {
        let mut idx = offset;
        while self.bytes.get(idx) == Some(&b'#') {
            idx += 1;
        }
        if self.bytes.get(idx) == Some(&b'"') {
            Some(idx - offset)
        } else {
            None
        }
    }

    fn scan_raw_string(
        &mut self,
        start: usize,
        line: u32,
        col: u32,
        hash_count: usize,
        is_byte: bool,
    ) {
        for _ in 0..hash_count {
            self.advance();
        }
        // Consume opening '"'
        self.advance();
        let content_start = self.pos;
        while let Some(b) = self.advance() {
            if is_byte && !b.is_ascii() && (b & 0xC0) != 0x80 {
                self.diagnostics.push(LexDiagnostic {
                    code: "E-LEX-NON-ASCII-BYTE-LIT",
                    message: format!("原始字节串字面量仅允许 ASCII 字符 (0x{:02X})", b),
                    span: Span::new(start as u32, self.pos as u32, line, col),
                });
            }
            if b == b'"' {
                let content_end = self.pos - 1;
                let mut matched_hashes = 0;
                while matched_hashes < hash_count && self.peek() == Some(b'#') {
                    self.advance();
                    matched_hashes += 1;
                }
                if matched_hashes == hash_count {
                    let kind = if is_byte {
                        TokenKind::ByteStrLit
                    } else {
                        TokenKind::RawStrLit
                    };
                    self.tokens.push(Token {
                        kind,
                        lexeme: self.src[content_start..content_end].to_string(),
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
                    return;
                }
            }
        }
        let msg = if is_byte {
            "原始字节串字面量在文件末尾未闭合"
        } else {
            "原始字符串字面量在文件末尾未闭合"
        };
        self.diagnostics.push(LexDiagnostic {
            code: "E-LEX-UNTERMINATED-STRING",
            message: msg.to_string(),
            span: Span::new(start as u32, self.pos as u32, line, col),
        });
    }

    fn hex_digit_value(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }

    fn scan_byte_string(&mut self, start: usize, line: u32, col: u32) {
        // Consume opening '"'
        self.advance();
        let mut value = String::new();
        while let Some(b) = self.advance() {
            match b {
                b'"' => {
                    self.tokens.push(Token {
                        kind: TokenKind::ByteStrLit,
                        lexeme: value,
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
                    return;
                }
                b'\\' => {
                    let Some(esc) = self.advance() else {
                        break;
                    };
                    match esc {
                        b'n' => value.push('\n'),
                        b'r' => value.push('\r'),
                        b't' => value.push('\t'),
                        b'"' => value.push('"'),
                        b'\\' => value.push('\\'),
                        b'0' => value.push('\0'),
                        b'x' => {
                            let hi = self.peek().and_then(Self::hex_digit_value);
                            let lo = self.peek_next().and_then(Self::hex_digit_value);
                            if let (Some(h), Some(l)) = (hi, lo) {
                                self.advance();
                                self.advance();
                                value.push(((h << 4) | l) as char);
                            } else {
                                self.diagnostics.push(LexDiagnostic {
                                    code: "E-LEX-INVALID-ESCAPE",
                                    message: "无效的字节串十六进制转义 `\\xHH`".to_string(),
                                    span: Span::new(start as u32, self.pos as u32, line, col),
                                });
                            }
                        }
                        other => {
                            self.diagnostics.push(LexDiagnostic {
                                code: "E-LEX-INVALID-ESCAPE",
                                message: format!("无效的字节串转义 `\\{}`", other as char),
                                span: Span::new(start as u32, self.pos as u32, line, col),
                            });
                            value.push(other as char);
                        }
                    }
                }
                b'\n' => {
                    self.diagnostics.push(LexDiagnostic {
                        code: "E-LEX-UNTERMINATED-STRING",
                        message: "字节串字面量未闭合".to_string(),
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
                    return;
                }
                other if !other.is_ascii() => {
                    if (other & 0xC0) != 0x80 {
                        self.diagnostics.push(LexDiagnostic {
                            code: "E-LEX-NON-ASCII-BYTE-LIT",
                            message: format!("字节串字面量仅允许 ASCII 字符 (0x{:02X})", other),
                            span: Span::new(start as u32, self.pos as u32, line, col),
                        });
                    }
                }
                other => value.push(other as char),
            }
        }
        self.diagnostics.push(LexDiagnostic {
            code: "E-LEX-UNTERMINATED-STRING",
            message: "字节串字面量在文件末尾未闭合".to_string(),
            span: Span::new(start as u32, self.pos as u32, line, col),
        });
    }

    fn scan_triple_string(&mut self, start: usize, line: u32, col: u32) {
        let mut value = String::new();
        let mut seg_start = self.pos;
        while let Some(b) = self.advance() {
            match b {
                b'"' if self.peek() == Some(b'"') && self.peek_next() == Some(b'"') => {
                    value.push_str(&self.src[seg_start..self.pos - 1]);
                    self.advance();
                    self.advance();
                    self.tokens.push(Token {
                        kind: TokenKind::TripleStrLit,
                        lexeme: value,
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
                    return;
                }
                b'\\' => {
                    value.push_str(&self.src[seg_start..self.pos - 1]);
                    let Some(esc_char) = self.src[self.pos..].chars().next() else {
                        break;
                    };
                    let step = esc_char.len_utf8();
                    for _ in 0..step {
                        self.advance();
                    }
                    match esc_char {
                        'n' => value.push('\n'),
                        'r' => value.push('\r'),
                        't' => value.push('\t'),
                        '"' => value.push('"'),
                        '\\' => value.push('\\'),
                        other => {
                            self.diagnostics.push(LexDiagnostic {
                                code: "E-LEX-INVALID-ESCAPE",
                                message: format!("无效的多行字符串转义 `\\{}`", other),
                                span: Span::new(start as u32, self.pos as u32, line, col),
                            });
                            value.push(other);
                        }
                    }
                    seg_start = self.pos;
                }
                _ => {}
            }
        }
        self.diagnostics.push(LexDiagnostic {
            code: "E-LEX-UNTERMINATED-STRING",
            message: "多行三引号字符串字面量在文件末尾未闭合".to_string(),
            span: Span::new(start as u32, self.pos as u32, line, col),
        });
    }

    fn scan_radix_number(&mut self, start: usize, line: u32, col: u32, radix: Radix) {
        // Consume radix prefix 'x'/'X'/'b'/'B'/'o'/'O'
        self.advance();
        let mut has_digit = false;
        let mut has_invalid_digit = false;
        while let Some(b) = self.peek() {
            if b == b'_' {
                self.advance();
            } else if b.is_ascii_alphanumeric() {
                let valid = match radix {
                    Radix::Hex => b.is_ascii_hexdigit(),
                    Radix::Bin => matches!(b, b'0' | b'1'),
                    Radix::Oct => matches!(b, b'0'..=b'7'),
                };
                if valid {
                    has_digit = true;
                } else {
                    has_invalid_digit = true;
                }
                self.advance();
            } else {
                break;
            }
        }
        if !has_digit || has_invalid_digit {
            let label = match radix {
                Radix::Hex => "十六进制",
                Radix::Bin => "二进制",
                Radix::Oct => "八进制",
            };
            self.diagnostics.push(LexDiagnostic {
                code: "E-LEX-INVALID-RADIX-LIT",
                message: format!("无效的{label}整数字面量"),
                span: Span::new(start as u32, self.pos as u32, line, col),
            });
            return;
        }
        let kind = match radix {
            Radix::Hex => TokenKind::HexLit,
            Radix::Bin => TokenKind::BinLit,
            Radix::Oct => TokenKind::OctLit,
        };
        self.push(kind, start, line, col);
    }

    fn scan_number(&mut self, start: usize, line: u32, col: u32) {
        // ADR-074: non-decimal integer literals (0x / 0b / 0o)
        if self.bytes[start] == b'0' {
            match self.peek() {
                Some(b'x' | b'X') => {
                    self.scan_radix_number(start, line, col, Radix::Hex);
                    return;
                }
                Some(b'b' | b'B')
                    if !matches!(
                        self.bytes.get(self.pos + 1),
                        Some(b'a'..=b'z' | b'A'..=b'Z')
                    ) =>
                {
                    self.scan_radix_number(start, line, col, Radix::Bin);
                    return;
                }
                Some(b'o' | b'O') => {
                    self.scan_radix_number(start, line, col, Radix::Oct);
                    return;
                }
                _ => {}
            }
        }

        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || b == b'_' {
                self.advance();
            } else {
                break;
            }
        }

        // Distinguish floating-point decimal dot from range operator `..`
        let mut has_fraction = false;
        if self.peek() == Some(b'.') && self.peek_next().is_some_and(|n| n.is_ascii_digit()) {
            has_fraction = true;
            self.advance();
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() || b == b'_' {
                    self.advance();
                } else {
                    break;
                }
            }
        }

        // ADR-074: scientific-notation exponent suffix `[eE][+-]?[0-9][0-9_]*`
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.advance();
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.advance();
            }
            let mut has_exp_digit = false;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    has_exp_digit = true;
                    self.advance();
                } else if b == b'_' {
                    self.advance();
                } else {
                    break;
                }
            }
            if !has_exp_digit {
                self.diagnostics.push(LexDiagnostic {
                    code: "E-LEX-INVALID-EXPONENT",
                    message: "科学计数法字面量缺少有效指数数字".to_string(),
                    span: Span::new(start as u32, self.pos as u32, line, col),
                });
                return;
            }
            self.push(TokenKind::SciLit, start, line, col);
            return;
        }

        if has_fraction {
            if self.strict_p1 {
                self.diagnostics.push(LexDiagnostic {
                    code: "E-SYN-FORBIDDEN-RAW-FLOAT",
                    message: "Gift P-1 严格模式禁止裸浮点字面量，请使用定点数或显式数值类型"
                        .to_string(),
                    span: Span::new(start as u32, self.pos as u32, line, col),
                });
            }
            self.push(TokenKind::FloatLit, start, line, col);
            return;
        }

        // Check timeout/duration unit suffix: ns / us / ms / s / m
        if let Some(suffix_len) = self.match_duration_suffix() {
            for _ in 0..suffix_len {
                self.advance();
            }
            self.push(TokenKind::DurationLit, start, line, col);
            return;
        }

        if self.bytes.get(self.pos) == Some(&b'd')
            && !self
                .bytes
                .get(self.pos + 1)
                .map(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .unwrap_or(false)
        {
            self.advance();
            self.diagnostics.push(LexDiagnostic {
                code: "E-LIT-DURATION-NO-DAYS",
                message: "禁止使用天 (`d`) 作为时长单位，请使用精确 SI 单位 (ns/us/ms/s/min/h)"
                    .to_string(),
                span: Span::new(start as u32, self.pos as u32, line, col),
            });
            self.push(TokenKind::DurationLit, start, line, col);
            return;
        }

        self.push(TokenKind::IntLit, start, line, col);
    }

    fn match_duration_suffix(&self) -> Option<usize> {
        let rest = &self.bytes[self.pos..];
        let candidates: [&[u8]; 5] = [b"ms", b"us", b"ns", b"s", b"m"];
        for cand in candidates {
            if rest.starts_with(cand) {
                let next_idx = cand.len();
                let boundary = rest
                    .get(next_idx)
                    .is_none_or(|b| !(b.is_ascii_alphanumeric() || *b == b'_'));
                if boundary {
                    return Some(cand.len());
                }
            }
        }
        None
    }

    fn scan_ident_or_keyword(&mut self, start: usize, line: u32, col: u32) {
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' {
                self.advance();
            } else {
                break;
            }
        }
        let text = &self.src[start..self.pos];
        let kind = match text {
            "_" => TokenKind::Underscore,
            "type" => TokenKind::KwType,
            "fn" => TokenKind::KwFn,
            "always" => TokenKind::KwAlways,
            "keep" => TokenKind::KwKeep,
            "never" => TokenKind::KwNever,
            "when" => TokenKind::KwWhen,
            "else" => TokenKind::KwElse,
            "check" => TokenKind::KwCheck,
            "match" => TokenKind::KwMatch,
            "for" => TokenKind::KwFor,
            "port" => TokenKind::KwPort,
            "bind" => TokenKind::KwBind,
            "unit" => TokenKind::KwUnit,
            "decide" => TokenKind::KwDecide,
            "true" => TokenKind::KwTrue,
            "false" => TokenKind::KwFalse,
            "break" => TokenKind::KwBreak,
            "continue" => TokenKind::KwContinue,
            _ => TokenKind::Ident,
        };
        self.push(kind, start, line, col);
    }

    fn push(&mut self, kind: TokenKind, start: usize, line: u32, col: u32) {
        self.tokens.push(Token {
            kind,
            lexeme: self.src[start..self.pos].to_string(),
            span: Span::new(start as u32, self.pos as u32, line, col),
        });
    }
}

#[cfg(test)]
mod p1_keyword_tests {
    use super::{
        P1_CONTEXTUAL_KEYWORDS, P1_GLOBAL_KEYWORDS, P1_LOOP_DOMAIN_KEYWORDS, P1KeywordClass,
        TokenKind, classify_p1_keyword, lex,
    };
    use std::collections::BTreeSet;

    #[test]
    fn p1_keyword_tables_are_complete_22_and_disjoint() {
        assert_eq!(P1_GLOBAL_KEYWORDS.len(), 16);
        assert_eq!(P1_CONTEXTUAL_KEYWORDS.len(), 4);
        assert_eq!(P1_LOOP_DOMAIN_KEYWORDS.len(), 2);

        let mut unique = BTreeSet::new();
        for kw in P1_GLOBAL_KEYWORDS
            .iter()
            .chain(P1_CONTEXTUAL_KEYWORDS.iter())
            .chain(P1_LOOP_DOMAIN_KEYWORDS.iter())
        {
            assert!(unique.insert(*kw), "重复的 P-1 关键字: {kw}");
        }
        assert_eq!(unique.len(), 22);
    }

    #[test]
    fn classify_p1_keyword_matches_all_22_tiers() {
        for kw in P1_GLOBAL_KEYWORDS {
            assert_eq!(
                classify_p1_keyword(kw),
                P1KeywordClass::Global,
                "全局关键字分类不匹配: {kw}"
            );
        }
        for kw in P1_CONTEXTUAL_KEYWORDS {
            assert_eq!(
                classify_p1_keyword(kw),
                P1KeywordClass::Contextual,
                "上下文关键字分类不匹配: {kw}"
            );
        }
        for kw in P1_LOOP_DOMAIN_KEYWORDS {
            assert_eq!(
                classify_p1_keyword(kw),
                P1KeywordClass::LoopDomain,
                "循环域关键字分类不匹配: {kw}"
            );
        }
    }

    #[test]
    fn classify_p1_keyword_rejects_retired_bloated_keywords_and_identifiers() {
        let retired = [
            "pub", "let", "var", "if", "while", "return", "as", "mut", "const", "struct", "enum",
            "class", "impl", "trait", "async", "await", "import", "export", "try", "catch",
            "throw", "switch", "case", "loop",
        ];
        for kw in retired {
            assert_eq!(
                classify_p1_keyword(kw),
                P1KeywordClass::NotAKeyword,
                "已退役膨胀关键字必须被拒绝: {kw}"
            );
            assert!(!P1_GLOBAL_KEYWORDS.contains(&kw));
            assert!(!P1_CONTEXTUAL_KEYWORDS.contains(&kw));
            assert!(!P1_LOOP_DOMAIN_KEYWORDS.contains(&kw));
        }

        for ident in ["Account", "amount", "_helper", "_"] {
            assert_eq!(classify_p1_keyword(ident), P1KeywordClass::NotAKeyword);
        }
    }

    #[test]
    fn lex_produces_real_tokens_for_all_22_p1_keywords() {
        let expected_global: [(&str, TokenKind); 16] = [
            ("type", TokenKind::KwType),
            ("fn", TokenKind::KwFn),
            ("port", TokenKind::KwPort),
            ("unit", TokenKind::KwUnit),
            ("bind", TokenKind::KwBind),
            ("always", TokenKind::KwAlways),
            ("keep", TokenKind::KwKeep),
            ("never", TokenKind::KwNever),
            ("when", TokenKind::KwWhen),
            ("else", TokenKind::KwElse),
            ("check", TokenKind::KwCheck),
            ("match", TokenKind::KwMatch),
            ("for", TokenKind::KwFor),
            ("decide", TokenKind::KwDecide),
            ("true", TokenKind::KwTrue),
            ("false", TokenKind::KwFalse),
        ];
        let expected_contextual: [(&str, TokenKind); 4] = [
            ("in", TokenKind::Ident),
            ("by", TokenKind::Ident),
            ("within", TokenKind::Ident),
            ("round", TokenKind::Ident),
        ];
        let expected_loop_domain: [(&str, TokenKind); 2] = [
            ("break", TokenKind::KwBreak),
            ("continue", TokenKind::KwContinue),
        ];

        assert_eq!(expected_global.len(), P1_GLOBAL_KEYWORDS.len());
        assert_eq!(expected_contextual.len(), P1_CONTEXTUAL_KEYWORDS.len());
        assert_eq!(expected_loop_domain.len(), P1_LOOP_DOMAIN_KEYWORDS.len());

        let mut all_expected = Vec::with_capacity(22);
        all_expected.extend_from_slice(&expected_global);
        all_expected.extend_from_slice(&expected_contextual);
        all_expected.extend_from_slice(&expected_loop_domain);
        assert_eq!(all_expected.len(), 22);

        for &(kw, expected_kind) in &all_expected {
            let out = lex(kw);
            assert!(
                out.diagnostics.is_empty(),
                "关键字 `{kw}` 不应产生词法诊断: {:?}",
                out.diagnostics
            );
            assert_eq!(out.tokens.len(), 2, "关键字 `{kw}` 应产出 1 个 Token + Eof");
            assert_eq!(
                out.tokens[0].kind, expected_kind,
                "关键字 `{kw}` 的 TokenKind 不匹配"
            );
            assert_eq!(out.tokens[0].lexeme, kw);
            assert_eq!(out.tokens[1].kind, TokenKind::Eof);
        }

        let combined = all_expected
            .iter()
            .map(|(kw, _)| *kw)
            .collect::<Vec<_>>()
            .join(" ");
        let stream = lex(&combined);
        assert!(
            stream.diagnostics.is_empty(),
            "22 词联合扫描不应产生词法诊断: {:?}",
            stream.diagnostics
        );
        assert_eq!(stream.tokens.len(), 23);
        for (idx, &(kw, expected_kind)) in all_expected.iter().enumerate() {
            assert_eq!(stream.tokens[idx].kind, expected_kind);
            assert_eq!(stream.tokens[idx].lexeme, kw);
        }
        assert_eq!(stream.tokens[22].kind, TokenKind::Eof);
    }

    #[test]
    fn lex_keeps_identifier_prefixes_and_retired_words_as_ident() {
        let non_keywords = [
            "type_id",
            "fn_name",
            "breaker",
            "continued",
            "pub",
            "let",
            "var",
            "if",
            "while",
            "return",
            "as",
        ];
        for word in non_keywords {
            let out = lex(word);
            assert!(out.diagnostics.is_empty());
            assert_eq!(out.tokens.len(), 2);
            assert_eq!(
                out.tokens[0].kind,
                TokenKind::Ident,
                "`{word}` 必须保持为 TokenKind::Ident"
            );
            assert_eq!(out.tokens[0].lexeme, word);
            assert_eq!(out.tokens[1].kind, TokenKind::Eof);
        }
    }
}

#[cfg(test)]
mod adr074_literal_tests {
    use super::{MAX_LEX_INPUT_BYTES, TokenKind, lex};

    #[test]
    fn lex_hex_bin_oct_literals_and_invalid_radix_diagnostics() {
        let valid_cases: [(&str, TokenKind); 9] = [
            ("0x0", TokenKind::HexLit),
            ("0xDEAD_BEEF", TokenKind::HexLit),
            ("0Xff_0a", TokenKind::HexLit),
            ("0b0", TokenKind::BinLit),
            ("0b1010_0101", TokenKind::BinLit),
            ("0B11", TokenKind::BinLit),
            ("0o0", TokenKind::OctLit),
            ("0o755", TokenKind::OctLit),
            ("0O12_34", TokenKind::OctLit),
        ];

        for &(src, expected_kind) in &valid_cases {
            let out = lex(src);
            assert!(
                out.diagnostics.is_empty(),
                "合法进制字面量 `{src}` 不应产生诊断: {:?}",
                out.diagnostics
            );
            assert_eq!(out.tokens.len(), 2);
            assert_eq!(out.tokens[0].kind, expected_kind);
            assert_eq!(out.tokens[0].lexeme, src);
            assert_eq!(out.tokens[1].kind, TokenKind::Eof);
        }

        let range_out = lex("0x10..0x20");
        assert!(range_out.diagnostics.is_empty());
        assert_eq!(range_out.tokens.len(), 4);
        assert_eq!(range_out.tokens[0].kind, TokenKind::HexLit);
        assert_eq!(range_out.tokens[0].lexeme, "0x10");
        assert_eq!(range_out.tokens[1].kind, TokenKind::DotDot);
        assert_eq!(range_out.tokens[2].kind, TokenKind::HexLit);
        assert_eq!(range_out.tokens[2].lexeme, "0x20");

        for bad in ["0x", "0x___", "0x1G", "0b", "0b102", "0o", "0o78"] {
            let out = lex(bad);
            assert_eq!(
                out.diagnostics.len(),
                1,
                "非法进制字面量 `{bad}` 应产出 1 条诊断"
            );
            assert_eq!(out.diagnostics[0].code, "E-LEX-INVALID-RADIX-LIT");
        }
    }

    #[test]
    fn lex_sci_literals_and_numeric_disambiguation() {
        let valid_sci = [
            "1e6",
            "1E6",
            "1e+6",
            "1e-6",
            "2.5e-3",
            "6.022_140_76e23",
            "0e0",
            "1_000E+1_0",
        ];
        for src in valid_sci {
            let out = lex(src);
            assert!(
                out.diagnostics.is_empty(),
                "合法科学计数法 `{src}` 不应产生诊断: {:?}",
                out.diagnostics
            );
            assert_eq!(out.tokens.len(), 2);
            assert_eq!(out.tokens[0].kind, TokenKind::SciLit);
            assert_eq!(out.tokens[0].lexeme, src);
            assert_eq!(out.tokens[1].kind, TokenKind::Eof);
        }

        for bad in ["1e", "1e+", "2.5E-", "1e_"] {
            let out = lex(bad);
            assert_eq!(out.diagnostics.len(), 1);
            assert_eq!(out.diagnostics[0].code, "E-LEX-INVALID-EXPONENT");
        }

        // Confirm existing decimal, float, range, and duration literals remain compatible
        let compat = lex("42 3.14 1..10 250ms");
        assert!(compat.diagnostics.is_empty());
        assert_eq!(compat.tokens[0].kind, TokenKind::IntLit);
        assert_eq!(compat.tokens[1].kind, TokenKind::FloatLit);
        assert_eq!(compat.tokens[2].kind, TokenKind::IntLit);
        assert_eq!(compat.tokens[3].kind, TokenKind::DotDot);
        assert_eq!(compat.tokens[4].kind, TokenKind::IntLit);
        assert_eq!(compat.tokens[5].kind, TokenKind::DurationLit);
    }

    #[test]
    fn lex_raw_string_literals_and_hash_delimiters() {
        let cases: [(&str, &str); 3] = [
            (r#"r"hello\nworld""#, r"hello\nworld"),
            (r##"r#"say "hi" \t {x}"#"##, r#"say "hi" \t {x}"#),
            (
                r###"r##"inner "# still raw"##"###,
                r##"inner "# still raw"##,
            ),
        ];

        for &(src, expected_lexeme) in &cases {
            let out = lex(src);
            assert!(
                out.diagnostics.is_empty(),
                "合法原始字符串 `{src}` 不应产生诊断: {:?}",
                out.diagnostics
            );
            assert_eq!(out.tokens.len(), 2);
            assert_eq!(out.tokens[0].kind, TokenKind::RawStrLit);
            assert_eq!(out.tokens[0].lexeme, expected_lexeme);
            assert_eq!(out.tokens[1].kind, TokenKind::Eof);
        }

        let unterminated = lex(r#"r"unterminated"#);
        assert_eq!(unterminated.diagnostics.len(), 1);
        assert_eq!(
            unterminated.diagnostics[0].code,
            "E-LEX-UNTERMINATED-STRING"
        );

        // `r`-prefixed identifiers and contextual keyword `round` are unaffected
        let idents = lex("r round result");
        assert!(idents.diagnostics.is_empty());
        assert_eq!(idents.tokens[0].kind, TokenKind::Ident);
        assert_eq!(idents.tokens[1].kind, TokenKind::Ident);
        assert_eq!(idents.tokens[2].kind, TokenKind::Ident);
    }

    #[test]
    fn lex_byte_string_literals_and_ascii_enforcement() {
        let out = lex(r#"b"GET /\r\n\t\0\x41\\""#);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(out.tokens.len(), 2);
        assert_eq!(out.tokens[0].kind, TokenKind::ByteStrLit);
        assert_eq!(out.tokens[0].lexeme, "GET /\r\n\t\0A\\");

        let raw_bytes = lex(r#"br"raw\nbytes""#);
        assert!(raw_bytes.diagnostics.is_empty());
        assert_eq!(raw_bytes.tokens[0].kind, TokenKind::ByteStrLit);
        assert_eq!(raw_bytes.tokens[0].lexeme, r"raw\nbytes");

        let raw_hash_bytes = lex(r##"br#"a "b""#"##);
        assert!(raw_hash_bytes.diagnostics.is_empty());
        assert_eq!(raw_hash_bytes.tokens[0].kind, TokenKind::ByteStrLit);
        assert_eq!(raw_hash_bytes.tokens[0].lexeme, r#"a "b""#);

        let non_ascii = lex("b\"你好\"");
        assert!(!non_ascii.diagnostics.is_empty());
        assert_eq!(non_ascii.diagnostics[0].code, "E-LEX-NON-ASCII-BYTE-LIT");

        let bad_hex = lex(r#"b"\xZZ""#);
        assert_eq!(bad_hex.diagnostics.len(), 1);
        assert_eq!(bad_hex.diagnostics[0].code, "E-LEX-INVALID-ESCAPE");

        let unterminated = lex(r#"b"abc"#);
        assert_eq!(unterminated.diagnostics.len(), 1);
        assert_eq!(
            unterminated.diagnostics[0].code,
            "E-LEX-UNTERMINATED-STRING"
        );

        // `b`/`br`-prefixed keywords and identifiers are unaffected
        let kw_check = lex("bind by break br");
        assert!(kw_check.diagnostics.is_empty());
        assert_eq!(kw_check.tokens[0].kind, TokenKind::KwBind);
        assert_eq!(kw_check.tokens[1].kind, TokenKind::Ident);
        assert_eq!(kw_check.tokens[2].kind, TokenKind::KwBreak);
        assert_eq!(kw_check.tokens[3].kind, TokenKind::Ident);
    }

    #[test]
    fn lex_triple_string_literals_and_empty_str_disambiguation() {
        let multiline = lex("\"\"\"line1\nline2\nline3\"\"\" after");
        assert!(
            multiline.diagnostics.is_empty(),
            "{:?}",
            multiline.diagnostics
        );
        assert_eq!(multiline.tokens.len(), 3);
        assert_eq!(multiline.tokens[0].kind, TokenKind::TripleStrLit);
        assert_eq!(multiline.tokens[0].lexeme, "line1\nline2\nline3");
        assert_eq!(multiline.tokens[1].kind, TokenKind::Ident);
        assert_eq!(multiline.tokens[1].lexeme, "after");
        assert_eq!(multiline.tokens[1].span.line, 3);

        let embedded = lex("\"\"\"a \"b\" \"\"c\"\" d\"\"\"");
        assert!(embedded.diagnostics.is_empty());
        assert_eq!(embedded.tokens[0].kind, TokenKind::TripleStrLit);
        assert_eq!(embedded.tokens[0].lexeme, "a \"b\" \"\"c\"\" d");

        let utf8_multi = lex("\"\"\"你好\n世界\"\"\"");
        assert!(utf8_multi.diagnostics.is_empty());
        assert_eq!(utf8_multi.tokens[0].kind, TokenKind::TripleStrLit);
        assert_eq!(utf8_multi.tokens[0].lexeme, "你好\n世界");

        let empty_triple = lex("\"\"\"\"\"\"");
        assert!(empty_triple.diagnostics.is_empty());
        assert_eq!(empty_triple.tokens[0].kind, TokenKind::TripleStrLit);
        assert_eq!(empty_triple.tokens[0].lexeme, "");

        // Empty double-quoted string is still recognized as StrLit
        let empty_normal = lex("\"\"");
        assert!(empty_normal.diagnostics.is_empty());
        assert_eq!(empty_normal.tokens[0].kind, TokenKind::StrLit);
        assert_eq!(empty_normal.tokens[0].lexeme, "");

        let unterminated = lex("\"\"\"unclosed\nline");
        assert_eq!(unterminated.diagnostics.len(), 1);
        assert_eq!(
            unterminated.diagnostics[0].code,
            "E-LEX-UNTERMINATED-STRING"
        );
    }

    #[test]
    fn lex_all_seven_adr074_literals_in_single_stream() {
        let src =
            "0xDEAD_BEEF 0b1010_0101 0o755 2.5e-3 r\"raw\\n\" b\"abc\" \"\"\"multi\nline\"\"\"";
        let out = lex(src);
        assert!(
            out.diagnostics.is_empty(),
            "7 类字面量联合扫描不应产生诊断: {:?}",
            out.diagnostics
        );
        let kinds: Vec<TokenKind> = out.tokens.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::HexLit,
                TokenKind::BinLit,
                TokenKind::OctLit,
                TokenKind::SciLit,
                TokenKind::RawStrLit,
                TokenKind::ByteStrLit,
                TokenKind::TripleStrLit,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lex_triple_string_backslash_before_multibyte_utf8_does_not_panic() {
        let out = lex("\"\"\"prefix\\你好suffix\"\"\"");
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E-LEX-INVALID-ESCAPE");
        assert_eq!(out.tokens[0].kind, TokenKind::TripleStrLit);
        assert_eq!(out.tokens[0].lexeme, "prefix你好suffix");

        let emoji = lex("\"\"\"a\\🚀b\"\"\"");
        assert_eq!(emoji.diagnostics.len(), 1);
        assert_eq!(emoji.diagnostics[0].code, "E-LEX-INVALID-ESCAPE");
        assert_eq!(emoji.tokens[0].kind, TokenKind::TripleStrLit);
        assert_eq!(emoji.tokens[0].lexeme, "a🚀b");
    }

    #[test]
    fn lex_rejects_trojan_source_bidi_control_chars() {
        let samples = [
            "bind x = 1 // \u{202E}reversed",
            "bind \u{2066}a = 1\u{2069}",
            "bind y = \"\u{200E}ltr\u{200F}rtl\"",
            "bind z = \u{061C}1",
        ];
        for src in samples {
            let out = lex(src);
            assert!(
                out.diagnostics
                    .iter()
                    .any(|d| d.code == "E-SYN-BIDI-TROJAN"),
                "expected E-SYN-BIDI-TROJAN for {:?}, got {:?}",
                src,
                out.diagnostics
            );
            assert_eq!(out.tokens.last().map(|t| t.kind), Some(TokenKind::Eof));
        }
        assert_eq!(MAX_LEX_INPUT_BYTES, 16 * 1024 * 1024);
    }
}

#[cfg(test)]
mod strict_p1_constitution_tests {
    use super::{TokenKind, lex, lex_strict_p1};

    #[test]
    fn lex_strict_p1_rejects_block_comment_with_exact_code() {
        let src = "/* forbidden block comment */\nfn main() -> Int {\n  0\n}";
        let strict_out = lex_strict_p1(src);
        assert!(
            strict_out
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-FORBIDDEN-BLOCK-COMMENT"),
            "expected E-SYN-FORBIDDEN-BLOCK-COMMENT, got {:?}",
            strict_out.diagnostics
        );

        let compat_out = lex(src);
        assert!(
            compat_out.diagnostics.is_empty(),
            "legacy lex() should stay compatible: {:?}",
            compat_out.diagnostics
        );
    }

    #[test]
    fn lex_strict_p1_rejects_semicolon_with_exact_code() {
        let src = "fn main() -> Int {\n  bind total = 42;\n  total\n}";
        let strict_out = lex_strict_p1(src);
        assert!(
            strict_out
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-FORBIDDEN-SEMICOLON"),
            "expected E-SYN-FORBIDDEN-SEMICOLON, got {:?}",
            strict_out.diagnostics
        );

        let compat_out = lex(src);
        assert!(
            compat_out.diagnostics.is_empty(),
            "legacy lex() should stay compatible: {:?}",
            compat_out.diagnostics
        );
    }

    #[test]
    fn lex_strict_p1_rejects_raw_float_and_accepts_clean_p1() {
        let float_out = lex_strict_p1("bind rate = 3.14");
        assert!(
            float_out
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-FORBIDDEN-RAW-FLOAT"),
            "expected E-SYN-FORBIDDEN-RAW-FLOAT, got {:?}",
            float_out.diagnostics
        );

        let clean_out = lex_strict_p1("// single-line comment\nfn id(x: Int) -> Int { x }");
        assert!(
            clean_out.diagnostics.is_empty(),
            "clean P-1 source should have no diagnostics: {:?}",
            clean_out.diagnostics
        );
        assert_eq!(clean_out.tokens[0].kind, TokenKind::KwFn);
    }

    #[test]
    fn lex_accepts_single_pipe_and_preserves_logical_or() {
        let enum_out = lex("type Status = | Pending | Settled");
        assert!(
            enum_out.diagnostics.is_empty(),
            "single `|` in sum type must lex cleanly: {:?}",
            enum_out.diagnostics
        );
        let pipe_count = enum_out
            .tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Pipe && t.lexeme == "|")
            .count();
        assert_eq!(pipe_count, 2);

        let or_out = lex("a || b");
        assert!(or_out.diagnostics.is_empty(), "{:?}", or_out.diagnostics);
        assert_eq!(or_out.tokens[1].kind, TokenKind::OrOr);
        assert_eq!(or_out.tokens[1].lexeme, "||");
    }

    #[test]
    fn lex_accepts_question_suffix_and_rejects_opt_chain() {
        let ok_out = lex("bind res = transfer(1)?");
        assert!(
            ok_out.diagnostics.is_empty(),
            "postfix `?` must lex cleanly: {:?}",
            ok_out.diagnostics
        );
        assert!(
            ok_out
                .tokens
                .iter()
                .any(|t| t.kind == TokenKind::Question && t.lexeme == "?"),
            "expected TokenKind::Question in {:?}",
            ok_out.tokens
        );

        let bad_out = lex("a?.b");
        assert!(
            bad_out
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-FORBIDDEN-OPT-CHAIN"),
            "expected E-SYN-FORBIDDEN-OPT-CHAIN, got {:?}",
            bad_out.diagnostics
        );
    }
}
