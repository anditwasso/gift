// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)
//! Historical compatibility lexer and legacy Gift v1 keyword/token definitions for `gift-v1-frontend`.
//!
//! NOTE: This module is the historical v1 compatibility lexer (30 legacy keywords),
//! NOT the active P-1 22-keyword lexicon (`16 global + 4 contextual + 2 loop-domain`,
//! implemented in `v27_unified_lexer`).

use crate::diagnostic_catalog_ssot::{
    ERR_E_SYN_NO_AT_ATTR,
};

const ERR_E_LEX_INT_OVERFLOW: &str = "E-LEX-INT-OVERFLOW";
const ERR_E_LEX_INVALID_ESCAPE: &str = "E-LEX-INVALID-ESCAPE";
const ERR_E_LEX_UNEXPECTED_CHAR: &str = "E-LEX-UNEXPECTED-CHAR";
const ERR_E_LEX_UNTERMINATED_COMMENT: &str = "E-LEX-UNTERMINATED-COMMENT";
const ERR_E_LEX_UNTERMINATED_STRING: &str = "E-LEX-UNTERMINATED-STRING";

use crate::{FrontendDiag, Span};
use serde::{Deserialize, Serialize};

// ============================================================================
// Lexer
// ============================================================================

/// Historical compatibility table: 30 legacy keywords of Gift v1 (not the active P-1 22-keyword lexicon).
pub const FROZEN_KEYWORDS: [&str; 30] = [
    "module",
    "use",
    "pub",
    "type",
    "effect",
    "fn",
    "handle",
    "spec",
    "design",
    "let",
    "var",
    "if",
    "else",
    "match",
    "for",
    "in",
    "while",
    "loop",
    "break",
    "continue",
    "return",
    "with",
    "on",
    "when",
    "must",
    "forbid",
    "conserves",
    "fail",
    "true",
    "false",
];

/// Historical compatibility enum: 30 legacy Gift v1 keywords (not the active P-1 22-keyword lexicon).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Keyword {
    Module,
    Use,
    Pub,
    Type,
    Effect,
    Fn,
    Handle,
    Spec,
    Design,
    Let,
    Var,
    If,
    Else,
    Match,
    For,
    In,
    While,
    Loop,
    Break,
    Continue,
    Return,
    With,
    On,
    When,
    Must,
    Forbid,
    Conserves,
    Fail,
    True,
    False,
}

impl Keyword {
    pub fn from_ident(s: &str) -> Option<Self> {
        match s {
            "module" => Some(Self::Module),
            "use" => Some(Self::Use),
            "pub" => Some(Self::Pub),
            "type" => Some(Self::Type),
            "effect" => Some(Self::Effect),
            "fn" => Some(Self::Fn),
            "handle" => Some(Self::Handle),
            "spec" => Some(Self::Spec),
            "design" => Some(Self::Design),
            "let" => Some(Self::Let),
            "var" => Some(Self::Var),
            "if" => Some(Self::If),
            "else" => Some(Self::Else),
            "match" => Some(Self::Match),
            "for" => Some(Self::For),
            "in" => Some(Self::In),
            "while" => Some(Self::While),
            "loop" => Some(Self::Loop),
            "break" => Some(Self::Break),
            "continue" => Some(Self::Continue),
            "return" => Some(Self::Return),
            "with" => Some(Self::With),
            "on" => Some(Self::On),
            "when" => Some(Self::When),
            "must" => Some(Self::Must),
            "forbid" => Some(Self::Forbid),
            "conserves" => Some(Self::Conserves),
            "fail" => Some(Self::Fail),
            "true" => Some(Self::True),
            "false" => Some(Self::False),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Use => "use",
            Self::Pub => "pub",
            Self::Type => "type",
            Self::Effect => "effect",
            Self::Fn => "fn",
            Self::Handle => "handle",
            Self::Spec => "spec",
            Self::Design => "design",
            Self::Let => "let",
            Self::Var => "var",
            Self::If => "if",
            Self::Else => "else",
            Self::Match => "match",
            Self::For => "for",
            Self::In => "in",
            Self::While => "while",
            Self::Loop => "loop",
            Self::Break => "break",
            Self::Continue => "continue",
            Self::Return => "return",
            Self::With => "with",
            Self::On => "on",
            Self::When => "when",
            Self::Must => "must",
            Self::Forbid => "forbid",
            Self::Conserves => "conserves",
            Self::Fail => "fail",
            Self::True => "true",
            Self::False => "false",
        }
    }
}

/// Token kinds recognized by the Gift v1 lexer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TokenKind {
    Keyword(Keyword),
    Ident(String),
    IntLit(i128),
    DecimalLit(String),
    DurationLit(String),
    StrLit(String),

    // Punctuation
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Colon,
    ColonColon,
    Semi,
    Dot,
    DotDot,
    Pipe,
    PipeGt,
    Arrow,
    FatArrow,
    Eq,
    Question,

    // Operators
    PlusQuestion,
    MinusQuestion,
    StarQuestion,
    SlashQuestion,
    PercentQuestion,
    Plus,
    Minus,
    Star,
    EqEq,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    AmpAmp,
    PipePipe,
    Bang,
}

/// A lexed token with its source span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Lex Gift v1 source text into a sequence of tokens.
///
/// Hard rule: any `@` character immediately returns `Err(FrontendDiag { code: "E-SYN-NO-AT-ATTR", .. })`.
pub fn lex(src: &str) -> Result<Vec<Token>, FrontendDiag> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line: usize = 1;
    let mut col: usize = 1;
    let mut tokens = Vec::new();

    while i < len {
        let ch = bytes[i];

        // Hard rule: `@` is unconditionally forbidden outside comments/strings.
        if ch == b'@' {
            return Err(FrontendDiag::new(
                ERR_E_SYN_NO_AT_ATTR,
                "at-sign attributes (`@`) are forbidden in Gift v1 syntax",
                Span::new(i, i + 1, line, col),
            ));
        }

        // Whitespace
        if ch == b' ' || ch == b'\t' || ch == b'\r' {
            i += 1;
            col += 1;
            continue;
        }
        if ch == b'\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }

        // Line comment: // ...
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            col += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
                col += 1;
            }
            continue;
        }

        // Block comment: /* ... */ (supports nesting)
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            let start_line = line;
            let start_col = col;
            i += 2;
            col += 2;
            let mut depth: usize = 1;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                    col += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                    col += 2;
                } else if bytes[i] == b'\n' {
                    i += 1;
                    line += 1;
                    col = 1;
                } else {
                    i += 1;
                    col += 1;
                }
            }
            if depth > 0 {
                return Err(FrontendDiag::new(
                    ERR_E_LEX_UNTERMINATED_COMMENT,
                    "unterminated block comment",
                    Span::new(start, len, start_line, start_col),
                ));
            }
            continue;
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
                    i += 1;
                    col += 1;
                    if i >= len {
                        break;
                    }
                    let esc = bytes[i];
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'0' => out.push('\0'),
                        other => {
                            return Err(FrontendDiag::new(
                                ERR_E_LEX_INVALID_ESCAPE,
                                format!("invalid escape sequence `\\{}`", other as char),
                                Span::new(i - 1, i + 1, line, col.saturating_sub(1)),
                            ));
                        }
                    }
                    i += 1;
                    col += 1;
                    continue;
                }
                if c == b'\n' {
                    out.push('\n');
                    i += 1;
                    line += 1;
                    col = 1;
                } else {
                    let ch_str = &src[i..];
                    let Some(unicode_ch) = ch_str.chars().next() else {
                        break;
                    };
                    out.push(unicode_ch);
                    let ch_len = unicode_ch.len_utf8();
                    i += ch_len;
                    col += 1;
                }
            }
            if !closed {
                return Err(FrontendDiag::new(
                    ERR_E_LEX_UNTERMINATED_STRING,
                    "unterminated string literal",
                    Span::new(start, len, start_line, start_col),
                ));
            }
            tokens.push(Token {
                kind: TokenKind::StrLit(out),
                span: Span::new(start, i, start_line, start_col),
            });
            continue;
        }

        // Numeric literal: integer (i128), Decimal<S> (`10.50d`), or SI Duration (`30s`, `500ms`, `5m`, `2h`, `1d`)
        if ch.is_ascii_digit() {
            let mut digits = String::new();
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                if bytes[i] != b'_' {
                    digits.push(bytes[i] as char);
                }
                i += 1;
                col += 1;
            }

            // Decimal literal: digits `.` digits `d` (preserve `..` range operator)
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                col += 1;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
                while i < len && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                    col += 1;
                }
                let raw = &src[start..i];
                let span = Span::new(start, i, start_line, start_col);
                crate::decimal_units_lowering::parse_decimal_literal(raw).map_err(|msg| {
                    FrontendDiag::new(
                        crate::decimal_units_lowering::ERR_LIT_DECIMAL_INVALID,
                        msg,
                        span,
                    )
                })?;
                tokens.push(Token {
                    kind: TokenKind::DecimalLit(raw.to_string()),
                    span,
                });
                continue;
            }

            // SI Duration literal: digits + unit suffix (`ms`, `s`, `m`, `h`; rejects `1d` with E-LIT-DURATION-NO-DAYS)
            if i < len && bytes[i].is_ascii_alphabetic() {
                while i < len && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                    col += 1;
                }
                let raw = &src[start..i];
                let span = Span::new(start, i, start_line, start_col);
                crate::decimal_units_lowering::parse_duration_literal(raw).map_err(|msg| {
                    let code = if msg
                        .starts_with(crate::decimal_units_lowering::ERR_LIT_DURATION_NO_DAYS)
                    {
                        crate::decimal_units_lowering::ERR_LIT_DURATION_NO_DAYS
                    } else {
                        crate::decimal_units_lowering::ERR_LIT_DURATION_INVALID
                    };
                    FrontendDiag::new(code, msg, span)
                })?;
                tokens.push(Token {
                    kind: TokenKind::DurationLit(raw.to_string()),
                    span,
                });
                continue;
            }

            let val = digits.parse::<i128>().map_err(|_| {
                FrontendDiag::new(
                    ERR_E_LEX_INT_OVERFLOW,
                    format!("integer literal `{}` overflows i128", &src[start..i]),
                    Span::new(start, i, start_line, start_col),
                )
            })?;
            tokens.push(Token {
                kind: TokenKind::IntLit(val),
                span: Span::new(start, i, start_line, start_col),
            });
            continue;
        }

        // Identifier or frozen keyword
        if ch.is_ascii_alphabetic() || ch == b'_' {
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            let text = &src[start..i];
            let kind = match Keyword::from_ident(text) {
                Some(kw) => TokenKind::Keyword(kw),
                None => TokenKind::Ident(text.to_string()),
            };
            tokens.push(Token {
                kind,
                span: Span::new(start, i, start_line, start_col),
            });
            continue;
        }

        // Two-character tokens (maximal munch)
        if i + 1 < len {
            let two = (ch, bytes[i + 1]);
            let two_kind = match two {
                (b'+', b'?') => Some(TokenKind::PlusQuestion),
                (b'-', b'?') => Some(TokenKind::MinusQuestion),
                (b'*', b'?') => Some(TokenKind::StarQuestion),
                (b'/', b'?') => Some(TokenKind::SlashQuestion),
                (b'%', b'?') => Some(TokenKind::PercentQuestion),
                (b'-', b'>') => Some(TokenKind::Arrow),
                (b'=', b'>') => Some(TokenKind::FatArrow),
                (b'=', b'=') => Some(TokenKind::EqEq),
                (b'!', b'=') => Some(TokenKind::BangEq),
                (b'<', b'=') => Some(TokenKind::Le),
                (b'>', b'=') => Some(TokenKind::Ge),
                (b'&', b'&') => Some(TokenKind::AmpAmp),
                (b'|', b'|') => Some(TokenKind::PipePipe),
                (b':', b':') => Some(TokenKind::ColonColon),
                (b'.', b'.') => Some(TokenKind::DotDot),
                (b'|', b'>') => Some(TokenKind::PipeGt),
                _ => None,
            };
            if let Some(kind) = two_kind {
                i += 2;
                col += 2;
                tokens.push(Token {
                    kind,
                    span: Span::new(start, i, start_line, start_col),
                });
                continue;
            }
        }

        // Single-character tokens
        let one_kind = match ch {
            b'(' => Some(TokenKind::LParen),
            b')' => Some(TokenKind::RParen),
            b'{' => Some(TokenKind::LBrace),
            b'}' => Some(TokenKind::RBrace),
            b',' => Some(TokenKind::Comma),
            b':' => Some(TokenKind::Colon),
            b';' => Some(TokenKind::Semi),
            b'.' => Some(TokenKind::Dot),
            b'|' => Some(TokenKind::Pipe),
            b'=' => Some(TokenKind::Eq),
            b'+' => Some(TokenKind::Plus),
            b'-' => Some(TokenKind::Minus),
            b'*' => Some(TokenKind::Star),
            b'<' => Some(TokenKind::Lt),
            b'>' => Some(TokenKind::Gt),
            b'!' => Some(TokenKind::Bang),
            b'?' => Some(TokenKind::Question),
            _ => None,
        };
        if let Some(kind) = one_kind {
            i += 1;
            col += 1;
            tokens.push(Token {
                kind,
                span: Span::new(start, i, start_line, start_col),
            });
            continue;
        }

        let bad_char = src[i..].chars().next().unwrap_or('?');
        let bad_len = bad_char.len_utf8();
        return Err(FrontendDiag::new(
            ERR_E_LEX_UNEXPECTED_CHAR,
            format!("unexpected character `{bad_char}`"),
            Span::new(start, start + bad_len, start_line, start_col),
        ));
    }

    Ok(tokens)
}
