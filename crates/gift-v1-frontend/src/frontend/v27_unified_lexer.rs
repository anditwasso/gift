// @spec(SPEC-M1)
// @spec(ADR-072) P-1 22 词零重载词法规范对齐（16 全局 + 4 上下文 + 2 循环域）
// @spec(ADR-073) 词典序约束多目标帕累托与边缘边界锁定
#![forbid(unsafe_code)]


//! Gift 统一词法分析器（对齐 `ADR-072` / `ADR-073` P-1 22 词零重载规范与 `docs/spec/ref/tokens.json` SSOT）。
//!
//! 约束清单：
//! - P-1 22 词零重载 SSOT（`P1_GLOBAL_KEYWORDS[16]` + `P1_CONTEXTUAL_KEYWORDS[4]` + `P1_LOOP_DOMAIN_KEYWORDS[2]`）：
//!   16 个全局关键字 (`type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`,
//!   `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`)、
//!   4 个上下文关键字 (`in`, `by`, `within`, `round`) 与 2 个循环域关键字 (`break`, `continue`)；
//! - 保留既有 `GLOBAL_KEYWORDS`（14 词）与 `TokenKind` 公开枚举签名，确保下游 CST/降级器/CLI 100% 编译兼容；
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


/// P-1 零重载规范（ADR-072 / ADR-073，`docs/spec/ref/tokens.json` SSOT）16 个全局关键字表。
pub const P1_GLOBAL_KEYWORDS: [&str; 16] = [
    "type", "fn", "port", "unit", "bind", "always", "keep", "never", "when", "else", "check",
    "match", "for", "decide", "true", "false",
];


/// P-1 零重载规范（ADR-072 / ADR-073，`docs/spec/ref/tokens.json` SSOT）4 个上下文关键字表。
pub const P1_CONTEXTUAL_KEYWORDS: [&str; 4] = ["in", "by", "within", "round"];


/// P-1 零重载规范（ADR-072 / ADR-073，`docs/spec/ref/tokens.json` SSOT）2 个循环域关键字表。
pub const P1_LOOP_DOMAIN_KEYWORDS: [&str; 2] = ["break", "continue"];


/// P-1 22 词零重载关键字分类结果（ADR-072 / ADR-073）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum P1KeywordClass {
    /// 16 个全局保留关键字（`P1_GLOBAL_KEYWORDS`）。
    Global,
    /// 4 个上下文关键字（`P1_CONTEXTUAL_KEYWORDS`）。
    Contextual,
    /// 2 个循环域关键字（`P1_LOOP_DOMAIN_KEYWORDS`）。
    LoopDomain,
    /// 非 P-1 关键字（普通标识符或已退役的膨胀关键字）。
    NotAKeyword,
}


/// 按 `ADR-072` / `ADR-073` P-1 22 词零重载规范对词素分类。
///
/// 与 `docs/spec/ref/tokens.json` 22/22 严格一致，并显式拒绝已退役的膨胀关键字
/// （如 `pub`、`let`、`var`、`if`、`while`、`return`、`as`）。
pub fn classify_p1_keyword(lexeme: &str) -> P1KeywordClass {
    match lexeme {
        "type" | "fn" | "port" | "unit" | "bind" | "always" | "keep" | "never" | "when"
        | "else" | "check" | "match" | "for" | "decide" | "true" | "false" => {
            P1KeywordClass::Global
        }
        "in" | "by" | "within" | "round" => P1KeywordClass::Contextual,
        "break" | "continue" => P1KeywordClass::LoopDomain,
        // 显式拒绝已退役的膨胀关键字
        "pub" | "let" | "var" | "if" | "while" | "return" | "as" => P1KeywordClass::NotAKeyword,
        _ => P1KeywordClass::NotAKeyword,
    }
}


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
    // P-1 增量 2 个全局关键字 + 2 个循环域关键字（4 个上下文关键字保持 Ident）
    KwType,
    KwFn,
    KwBreak,
    KwContinue,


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
