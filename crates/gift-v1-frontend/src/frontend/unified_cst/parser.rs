//! @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use crate::diagnostic_catalog_ssot::{
    ERR_E_SYN_BLOCK_BRACE_ONLY, ERR_E_SYN_EXPECTED_IDENT, ERR_E_SYN_MAX_DEPTH,
    ERR_E_SYN_UNEXPECTED_TOKEN,
};
use crate::unified_lexer::{Span, Token, TokenKind};

/// Safe fallback EOF token for empty token slices, eliminating any `peek()` panic.
static SYNTHETIC_EOF_TOKEN: Token = Token {
    kind: TokenKind::Eof,
    lexeme: String::new(),
    span: Span::new(0, 0, 1, 1),
};

pub(super) struct Parser<'a> {
    pub(super) tokens: &'a [Token],
    pub(super) pos: usize,
    pub(super) depth: usize,
    pub(super) loop_depth: u32,
    pub(super) in_header_expr: bool,
    pub(super) diagnostics: Vec<ParseDiagnostic>,
}

impl<'a> Parser<'a> {
    pub(super) fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
            loop_depth: 0,
            in_header_expr: false,
            diagnostics: Vec::new(),
        }
    }

    pub(super) fn enter_depth(&mut self) -> bool {
        if self.depth >= MAX_PARSE_DEPTH {
            let span = self.peek().span;
            self.error(
                ERR_E_SYN_MAX_DEPTH,
                format!("syntax nesting depth exceeded limit {}", MAX_PARSE_DEPTH),
                span,
            );
            return false;
        }
        self.depth += 1;
        true
    }

    pub(super) fn exit_depth(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Sole strict LL(1) lookahead method: inspects only the current token (returns synthetic EOF on empty slice).
    pub(super) fn peek(&self) -> &'a Token {
        self.tokens
            .get(self.pos)
            .or_else(|| self.tokens.last())
            .unwrap_or(&SYNTHETIC_EOF_TOKEN)
    }

    pub(super) fn peek_kind(&self) -> TokenKind {
        self.peek().kind
    }

    pub(super) fn prev_line(&self) -> u32 {
        self.pos
            .checked_sub(1)
            .and_then(|idx| self.tokens.get(idx))
            .map_or(0, |t| t.span.line)
    }

    pub(super) fn is_contextual(&self, kw: &str) -> bool {
        self.peek_kind() == TokenKind::Ident && self.peek().lexeme == kw
    }

    pub(super) fn bump(&mut self) -> &'a Token {
        let tok = self.peek();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    pub(super) fn error(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.diagnostics.push(ParseDiagnostic {
            code,
            message: message.into(),
            span,
        });
    }

    pub(super) fn expect_token(&mut self, kind: TokenKind, expected: &str) -> Option<&'a Token> {
        if self.peek_kind() == kind {
            Some(self.bump())
        } else {
            let tok = self.peek();
            self.error(
                ERR_E_SYN_UNEXPECTED_TOKEN,
                format!("expected {}, found `{}`", expected, tok.lexeme),
                tok.span,
            );
            None
        }
    }

    pub(super) fn expect_ident(&mut self, label: &str) -> Option<(String, Span)> {
        if self.peek_kind() == TokenKind::Ident {
            let tok = self.bump();
            Some((tok.lexeme.clone(), tok.span))
        } else {
            let tok = self.peek();
            self.error(
                ERR_E_SYN_EXPECTED_IDENT,
                format!("expected {} identifier, found `{}`", label, tok.lexeme),
                tok.span,
            );
            None
        }
    }

    /// Enforces brace-only blocks: emits `E-SYN-BLOCK-BRACE-ONLY` if `:` is encountered.
    pub(super) fn reject_colon_block_if_present(&mut self) -> bool {
        if self.peek_kind() == TokenKind::Colon {
            let tok = self.bump();
            self.error(
                ERR_E_SYN_BLOCK_BRACE_ONLY,
                "Gift v2.4+ removed `:` indented-block syntax; blocks must use `{ ... }`",
                tok.span,
            );
            true
        } else {
            false
        }
    }

    pub(super) fn parse_program(&mut self) -> Vec<CstItem> {
        let mut items = Vec::with_capacity(self.tokens.len() / 16 + 1);
        while self.peek_kind() != TokenKind::Eof {
            let before = self.pos;
            if let Some(item) = self.parse_item() {
                items.push(item);
            }
            if self.pos == before {
                self.bump();
            }
        }
        items
    }

    pub(super) fn is_top_level_item_start(kind: TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::KwType
                | TokenKind::KwFn
                | TokenKind::KwUnit
                | TokenKind::KwPort
                | TokenKind::KwDecide
                | TokenKind::KwAlways
                | TokenKind::KwKeep
                | TokenKind::KwNever
                | TokenKind::KwBind
                | TokenKind::Eof
        )
    }
}

pub(super) fn format_token_slice(tokens: &[Token]) -> String {
    let cap: usize = tokens
        .iter()
        .map(|t| t.lexeme.len() + if t.kind == TokenKind::StrLit { 3 } else { 1 })
        .sum();
    let mut out = String::with_capacity(cap);
    for (idx, tok) in tokens.iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        if tok.kind == TokenKind::StrLit {
            out.push('"');
            out.push_str(&tok.lexeme);
            out.push('"');
        } else {
            out.push_str(&tok.lexeme);
        }
    }
    out
}
