// @spec(SPEC-M1)
#![forbid(unsafe_code)]


//! Gift v2.4+ 最终收敛词法分析器（ADR-063 / ADR-064）。
//!
//! 约束清单：
//! - 严格冻结 14 个全局关键字；
//! - 3 个上下文关键字 (`by`, `within`, `round`) 与 2 个循环域关键字 (`break`, `continue`)
//!   在词法层保留为 `Ident`，由 LL(1) 解析器与降级器按语法域判定；
//! - 单一 `{ ... }` 块模式（零缩进 Token）；
//! - 显式区分单下划线 `_` 与 `_helper` 模块私有标识符（FE-04）；
//! - 硬拒绝 `?.` 可选链与 `@` 属性前缀。


/// 冻结的 14 个全局关键字表。
pub const GLOBAL_KEYWORDS: [&str; 14] = [
    "always", "keep", "never", "when", "else", "check", "match", "for", "port", "bind", "unit",
    "decide", "true", "false",
];


/// 3 个上下文关键字（不占用全局保留字表）。
pub const CONTEXTUAL_KEYWORDS: [&str; 3] = ["by", "within", "round"];


/// 2 个循环域关键字（类型 `Never`，仅在 `for` 循环体内有效）。
pub const LOOP_KEYWORDS: [&str; 2] = ["break", "continue"];


/// 源码字节与行列区间。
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


/// 标识符可见性（FE-04：`_helper` 为模块私有，单 `_` 为通配符）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    ModulePrivate,
}


/// 根据标识符前缀判定可见性（FE-04）。
pub fn visibility_of(name: &str) -> Visibility {
    if name.starts_with('_') && name.len() > 1 {
        Visibility::ModulePrivate
    } else {
        Visibility::Public
    }
}


/// 词法诊断错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexDiagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}


/// 词法 Token 种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    // 14 个冻结全局关键字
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


    // 标识符、单下划线与字面量
    Ident,
    Underscore,
    IntLit,
    FloatLit,
    DurationLit,
    StrLit,


    // 唯一状态跃迁运算符
    ArrowLeft, // <-
    PlusEq,    // +=
    MinusEq,   // -=


    // 分隔符（仅支持 `{ ... }` 单一块模式）
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,


    // 标点与箭头
    Comma,
    Colon,
    Semicolon,
    Dot,
    DotDot,
    DotDotEq,
    Arrow,    // ->
    FatArrow, // =>


    // 赋值、比较、逻辑与算术运算符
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


/// 带位置与原文切片的 Token。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub lexeme: String,
    pub span: Span,
}


/// 词法输出。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexOutput {
    pub tokens: Vec<Token>,
    pub diagnostics: Vec<LexDiagnostic>,
}


/// 对 Gift v2.4+ 源码执行完整词法扫描。
pub fn lex(source: &str) -> LexOutput {
    let mut scanner = Lexer::new(source);
    scanner.run();
    LexOutput {
        tokens: scanner.tokens,
        diagnostics: scanner.diagnostics,
    }
}


struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: u32,
    col: u32,
    tokens: Vec<Token>,
    diagnostics: Vec<LexDiagnostic>,
}


impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            line: 1,
            col: 1,
            tokens: Vec::new(),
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
            b';' => self.push(TokenKind::Semicolon, start, line, col),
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
                    self.diagnostics.push(LexDiagnostic {
                        code: "E-LEX-UNEXPECTED-CHAR",
                        message: "不支持单独的 `|`，逻辑或请使用 `||`".to_string(),
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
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
                    self.diagnostics.push(LexDiagnostic {
                        code: "E-LEX-UNEXPECTED-CHAR",
                        message: "未识别的字符 `?`".to_string(),
                        span: Span::new(start as u32, self.pos as u32, line, col),
                    });
                }
            }
            b'@' => {
                self.diagnostics.push(LexDiagnostic {
                    code: "E-SYN-NO-AT-ATTR",
                    message: "Gift v2.4+ 禁止 `@` 属性前缀语法".to_string(),
                    span: Span::new(start as u32, self.pos as u32, line, col),
                });
            }
            b'"' => self.scan_string(start, line, col),
            b'0'..=b'9' => self.scan_number(start, line, col),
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


    fn scan_number(&mut self, start: usize, line: u32, col: u32) {
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || b == b'_' {
                self.advance();
            } else {
                break;
            }
        }


        // 区分浮点小数点与范围运算符 `..`
        if self.peek() == Some(b'.') && self.peek_next().is_some_and(|n| n.is_ascii_digit()) {
            self.advance();
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() || b == b'_' {
                    self.advance();
                } else {
                    break;
                }
            }
            self.push(TokenKind::FloatLit, start, line, col);
            return;
        }


        // 检查超时/时间单位后缀：ns / us / ms / s / m
        if let Some(suffix_len) = self.match_duration_suffix() {
            for _ in 0..suffix_len {
                self.advance();
            }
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