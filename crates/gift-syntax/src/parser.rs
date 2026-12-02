#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Lossless LL(1) + 18-level Pratt parser for Gift Core v1.0 (`gift-syntax`).
//!
//! Pure Rust `std` (plus workspace `gift-ir`), zero external crates, `#![forbid(unsafe_code)]`.
//! Implements `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md` and `spec/machine/grammar_21word.ebnf`:
//! 21 frozen keywords, table-driven 18-level Pratt expressions (`1..=36`), `BreakNoBlock` and
//! `ExprNoStruct` disambiguation, lossless `>>`/`>>=`/`>=` generic splitting, and panic-mode
//! recovery with cursor-progress and recursion-depth guards (`cst.text() == src`).

use gift_ir::diag::{DiagCode, DiagSeverity, Diagnostic};
use gift_ir::span::DebugSpan;

use crate::asi::{AsiAction, AsiClass, AsiMachine, DelimKind};
use crate::cst::{
    CstNode, CstSink, ParseEvent, SyntaxDiagnostic, SyntaxKind, UpqSink, replay_events,
};
use crate::lexer;
use crate::token::{LexError, Token, TokenKind};
use SyntaxKind as S;
use TokenKind as T;

mod expr;
mod items;
mod types_pats;
/// Maximum recursion depth for nested expressions, types, patterns, and blocks.
pub const MAX_RECURSION_DEPTH: usize = 256;

/// Operator associativity in the 18-level Pratt expression table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Assoc {
    Left,
    Right,
    NonAssoc,
}

/// Structured syntax diagnostic emitted by the parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDiagnostic {
    pub code: Option<DiagCode>,
    pub severity: DiagSeverity,
    pub message: String,
    pub span: DebugSpan,
}

impl ParseDiagnostic {
    /// Converts this diagnostic into a `gift_ir::Diagnostic`, defaulting uncoded syntax errors
    /// to `DiagCode::ESynChainAssign` (the canonical `E-SYN-UNEXPECTED-TOKEN` bucket in `gift-ir`).
    #[must_use]
    pub fn to_ir_diagnostic(&self) -> Option<Diagnostic> {
        Some(Diagnostic::new(
            self.code.unwrap_or(DiagCode::ESynChainAssign),
            self.span,
            self.message.clone(),
        ))
    }
}

/// Complete lossless parse output returned by [`parse`].
#[derive(Debug, Clone)]
pub struct ParseResult {
    pub cst: CstNode,
    pub events: Vec<ParseEvent>,
    pub diagnostics: Vec<ParseDiagnostic>,
    pub sink_diagnostics: Vec<SyntaxDiagnostic>,
    pub lex_errors: Vec<LexError>,
}

impl ParseResult {
    #[must_use]
    /// Returns `true` if parsing recorded any diagnostic errors.
    pub fn has_errors(&self) -> bool {
        !self.diagnostics.is_empty() || !self.lex_errors.is_empty()
    }
    #[must_use]
    /// Returns `true` if parsing succeeded with zero diagnostic errors.
    pub fn is_ok(&self) -> bool {
        !self.has_errors()
    }
    #[must_use]
    /// Converts parser diagnostics into canonical `gift-ir` [`Diagnostic`] records.
    pub fn to_ir_diagnostics(&self) -> Vec<Diagnostic> {
        self.diagnostics
            .iter()
            .filter_map(ParseDiagnostic::to_ir_diagnostic)
            .collect()
    }
    #[must_use]
    /// Replays the parsed lossless CST against `src` into a [`UpqSink`].
    pub fn replay_upq(&self, src: &str) -> UpqSink {
        let mut sink = UpqSink::new();
        replay_events(&self.events, src, &mut sink);
        sink
    }
}

/// Parses a Gift Core v1.0 source string into a lossless CST, event stream, and diagnostics.
#[must_use]
pub fn parse(src: &str) -> ParseResult {
    let lex_out = lexer::lex(src);
    parse_tokens(src, &lex_out.tokens, lex_out.errors)
}

/// Parses a pre-lexed token slice (without synthetic `VirtualSemi` yet) into a [`ParseResult`].
#[must_use]
pub fn parse_tokens(src: &str, raw_tokens: &[Token], lex_errors: Vec<LexError>) -> ParseResult {
    let (stream, asi_diags) = build_asi_stream(raw_tokens);
    let mut parser = Parser::new(src, &stream);
    parser.diagnostics.extend(asi_diags);
    parser.parse_source_file();
    let mut cst_sink = CstSink::new();
    replay_events(&parser.events, src, &mut cst_sink);
    let (cst, sink_diagnostics) = cst_sink.finish();
    ParseResult {
        cst,
        events: parser.events,
        diagnostics: parser.diagnostics,
        sink_diagnostics,
        lex_errors,
    }
}

// ── Table-Driven 18-Level Pratt Precedence & Token Dispatch ──────────────────

macro_rules! infix_table {
    ($(($l:expr, $r:expr, $a:ident, $n:ident => $($t:ident),+);)*) => {
        &[$($((T::$t, $l, $r, Assoc::$a, S::$n),)+)*]
    };
}

const INFIX_TABLE: &[(TokenKind, u8, u8, Assoc, SyntaxKind)] = infix_table!(
    (2, 2, NonAssoc, AssignExpr => Eq, PlusEq, MinusEq, StarEq, SlashEq, PercentEq, AmpEq, PipeEq, CaretEq, ShlEq, ShrEq);
    (6, 5, Right, CoalesceExpr => QuestionQuestion);
    (8, 7, Right, BinaryExpr => Implies, Iff);
    (9, 10, Left, BinaryExpr => PipePipe);
    (11, 12, Left, BinaryExpr => AmpAmp);
    (13, 13, NonAssoc, BinaryExpr => EqEq, BangEq);
    (15, 15, NonAssoc, BinaryExpr => Lt, LtEq, Gt, GtEq);
    (17, 18, Left, PipeExpr => PipeGt);
    (19, 19, NonAssoc, RangeExpr => DotDot, DotDotEq);
    (21, 22, Left, BinaryExpr => Pipe);
    (23, 24, Left, BinaryExpr => Caret);
    (25, 26, Left, BinaryExpr => Amp);
    (27, 28, Left, BinaryExpr => Shl, Shr);
    (29, 30, Left, BinaryExpr => Plus, Minus);
    (31, 32, Left, BinaryExpr => Star, Slash, Percent);
);

const TOP_SYNC: &[TokenKind] = &[
    T::Eof,
    T::RBrace,
    T::KwBind,
    T::KwType,
    T::KwFn,
    T::KwPort,
    T::KwUnit,
    T::KwAlways,
    T::KwKeep,
    T::KwNever,
    T::KwCheck,
];
const BLOCK_SYNC: &[TokenKind] = &[
    T::Eof,
    T::RBrace,
    T::KwBind,
    T::KwFn,
    T::KwAlways,
    T::KwKeep,
    T::KwNever,
    T::KwCheck,
    T::KwWhen,
    T::KwMatch,
    T::KwFor,
    T::KwWithin,
    T::KwBreak,
    T::KwContinue,
];
const PAT_SYNC: &[TokenKind] = &[T::Eq, T::Arrow, T::Comma, T::RParen, T::RBrace, T::KwIn];
const DELIM_PAIRS: &[(TokenKind, TokenKind)] = &[
    (T::LParen, T::RParen),
    (T::LBracket, T::RBracket),
    (T::LBrace, T::RBrace),
];
const FULL: bool = true;
const NO_STRUCT: bool = false;

const fn infix_spec(kind: TokenKind) -> Option<(u8, u8, Assoc, SyntaxKind)> {
    let mut i = 0;
    while i < INFIX_TABLE.len() {
        let (tok, l_bp, r_bp, assoc, node) = INFIX_TABLE[i];
        if tok as u8 == kind as u8 {
            return Some((l_bp, r_bp, assoc, node));
        }
        i += 1;
    }
    None
}

/// Returns `(l_bp, r_bp, assoc)` for infix operators in the 18-level Pratt table.
#[must_use]
pub const fn infix_binding_power(kind: TokenKind) -> Option<(u8, u8, Assoc)> {
    match infix_spec(kind) {
        Some((l, r, a, _)) => Some((l, r, a)),
        None => None,
    }
}

/// Returns the right binding power `r_bp` for prefix operators in the 18-level Pratt table.
#[must_use]
pub const fn prefix_binding_power(kind: TokenKind) -> Option<u8> {
    match kind {
        T::PipePipe | T::Pipe | T::KwBreak => Some(1),
        T::Minus | T::Bang | T::Tilde => Some(33),
        _ => None,
    }
}

/// Returns the left binding power `l_bp` for postfix operators in the 18-level Pratt table.
#[must_use]
pub const fn postfix_binding_power(kind: TokenKind) -> Option<u8> {
    match kind {
        T::Dot | T::LParen | T::LBracket | T::Question => Some(35),
        _ => None,
    }
}

macro_rules! map_token_to_syntax {
    ($kind:expr, [$($same:ident),* $(,)?], {$($pat:pat => $out:expr),* $(,)?}) => {
        match $kind { $(T::$same => S::$same,)* $($pat => $out,)* }
    };
}

/// Maps a concrete lexer [`TokenKind`] to its CST [`SyntaxKind`].
#[must_use]
pub const fn token_to_syntax_kind(kind: TokenKind) -> SyntaxKind {
    map_token_to_syntax!(kind, [
        KwType, KwFn, KwPort, KwUnit, KwBind, KwAlways, KwKeep, KwNever, KwWhen, KwElse,
        KwCheck, KwMatch, KwFor, KwDecide, KwTrue, KwFalse, KwWithin, KwIn, KwBy, KwBreak,
        KwContinue, LowerIdent, UpperIdent, Underscore, IntLit, UnitLit, LParen, RParen,
        LBracket, RBracket, LBrace, RBrace, Comma, Colon, Dot, DotDot, DotDotEq, Hash,
        Question, QuestionQuestion, Arrow, PipeGt, Plus, PlusEq, Minus, MinusEq, Star, StarEq,
        Slash, SlashEq, Percent, PercentEq, Amp, AmpAmp, AmpEq, Pipe, PipePipe, PipeEq, Caret,
        CaretEq, Tilde, Bang, BangEq, Eq, EqEq, Lt, LtEq, Shl, ShlEq, Gt, GtEq, Shr, ShrEq,
        Whitespace, Newline, LineComment, OuterDocComment, InnerDocComment, Error, Eof,
    ], {
        T::DecLit | T::FloatLit => S::DecLit,
        T::StringLit | T::StringStart | T::StringMid | T::StringEnd => S::StringLit,
        T::Implies => S::FatImplies,
        T::Iff => S::FatIff,
    })
}

/// Classifies a lexer [`TokenKind`] for the ASI Mealy state machine (`crate::asi`).
#[must_use]
pub const fn token_to_asi_class(kind: TokenKind) -> AsiClass {
    match kind {
        T::Whitespace | T::LineComment | T::OuterDocComment | T::InnerDocComment => {
            AsiClass::Trivia
        }
        T::Newline => AsiClass::Newline,
        T::Eof => AsiClass::Eof,
        T::LParen => AsiClass::OpenDelim(DelimKind::Paren),
        T::RParen => AsiClass::CloseDelim(DelimKind::Paren),
        T::LBracket => AsiClass::OpenDelim(DelimKind::Bracket),
        T::RBracket => AsiClass::CloseDelim(DelimKind::Bracket),
        T::LBrace => AsiClass::OpenDelim(DelimKind::Brace),
        T::RBrace => AsiClass::CloseDelim(DelimKind::Brace),
        T::Dot
        | T::PipeGt
        | T::QuestionQuestion
        | T::KwElse
        | T::KwBy
        | T::Arrow
        | T::PipePipe
        | T::AmpAmp
        | T::Implies
        | T::Iff
        | T::Plus
        | T::Minus
        | T::Star
        | T::Slash
        | T::Percent
        | T::EqEq
        | T::BangEq
        | T::Lt
        | T::LtEq
        | T::GtEq
        | T::DotDot
        | T::DotDotEq
        | T::Pipe
        | T::Caret
        | T::Amp
        | T::Shl
        | T::Shr => AsiClass::BinaryContinuation,
        T::LowerIdent
        | T::UpperIdent
        | T::Underscore
        | T::KwIn
        | T::IntLit
        | T::DecLit
        | T::FloatLit
        | T::UnitLit
        | T::StringLit
        | T::StringEnd
        | T::KwTrue
        | T::KwFalse
        | T::KwBreak
        | T::KwContinue
        | T::KwDecide
        | T::Question
        | T::Gt => AsiClass::CanEndStmt,
        _ => AsiClass::LinePrefix,
    }
}

const fn is_non_doc_trivia(k: TokenKind) -> bool {
    matches!(k, T::Whitespace | T::Newline | T::LineComment)
}
const fn is_literal_kind(k: TokenKind) -> bool {
    matches!(
        k,
        T::IntLit | T::DecLit | T::FloatLit | T::UnitLit | T::StringLit | T::KwTrue | T::KwFalse
    )
}

// ── ASI Stream & Parser State Types ──────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputToken {
    Real(Token),
    VirtualSemi { offset: u32 },
}

impl InputToken {
    const fn is_trivia(self) -> bool {
        matches!(self, Self::Real(tok) if tok.kind.is_trivia())
    }
    const fn span(self) -> DebugSpan {
        match self {
            Self::Real(tok) => DebugSpan {
                start: tok.start,
                end: tok.end(),
            },
            Self::VirtualSemi { offset } => DebugSpan {
                start: offset,
                end: offset,
            },
        }
    }
}

fn build_asi_stream(raw_tokens: &[Token]) -> (Vec<InputToken>, Vec<ParseDiagnostic>) {
    let mut machine = AsiMachine::new();
    let mut out = Vec::with_capacity(raw_tokens.len() + raw_tokens.len() / 8);
    let mut diags = Vec::new();
    for (idx, &tok) in raw_tokens.iter().enumerate() {
        let class = token_to_asi_class(tok.kind);
        let next = if class == AsiClass::Newline {
            let mut non_trivia = raw_tokens[idx + 1..].iter().filter(|t| {
                !matches!(
                    token_to_asi_class(t.kind),
                    AsiClass::Trivia | AsiClass::Newline
                )
            });
            non_trivia.next().map_or(AsiClass::Eof, |t| {
                if t.kind == T::Dot
                    && matches!(non_trivia.next(), Some(n) if n.kind == T::UpperIdent)
                {
                    AsiClass::LinePrefix
                } else {
                    token_to_asi_class(t.kind)
                }
            })
        } else {
            AsiClass::Eof
        };
        match machine.step(class, next) {
            Ok(AsiAction::VirtualSemi) => out.push(InputToken::VirtualSemi { offset: tok.start }),
            Ok(AsiAction::Continue) => {}
            Err(err) => diags.push(ParseDiagnostic {
                code: None,
                severity: DiagSeverity::Error,
                message: err.to_string(),
                span: DebugSpan {
                    start: tok.start,
                    end: tok.end(),
                },
            }),
        }
        out.push(InputToken::Real(tok));
    }
    (out, diags)
}

#[derive(Debug, Clone, Copy)]
struct Marker(usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lookahead {
    Token(TokenKind),
    VirtualSemi,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BraceSep {
    Any,
    OptComma,
    CommaBreak,
    CommaError,
}

struct Parser<'a> {
    src: &'a str,
    tokens: &'a [InputToken],
    pos: usize,
    pending_split: Option<(TokenKind, u32)>,
    events: Vec<ParseEvent>,
    diagnostics: Vec<ParseDiagnostic>,
    loop_depth: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str, tokens: &'a [InputToken]) -> Self {
        Self {
            src,
            tokens,
            pos: 0,
            pending_split: None,
            events: Vec::with_capacity(tokens.len().saturating_mul(2)),
            diagnostics: Vec::new(),
            loop_depth: 0,
            depth: 0,
        }
    }

    // ── Cursor, Lookahead, Trivia, Docs, Events & Recovery ───────────────────

    fn cursor_state(&self) -> (usize, Option<(TokenKind, u32)>) {
        (self.pos, self.pending_split)
    }
    fn next_non_trivia_index(&self, mut idx: usize) -> usize {
        while idx < self.tokens.len() && self.tokens[idx].is_trivia() {
            idx += 1;
        }
        idx
    }
    fn current(&self) -> Lookahead {
        self.nth(0)
    }
    fn nth(&self, mut n: usize) -> Lookahead {
        if let Some((kind, _)) = self.pending_split {
            if n == 0 {
                return Lookahead::Token(kind);
            }
            n -= 1;
        }
        let mut idx = self.pos;
        loop {
            idx = self.next_non_trivia_index(idx);
            let Some(item) = self.tokens.get(idx).copied() else {
                return Lookahead::Token(T::Eof);
            };
            if n == 0 {
                return match item {
                    InputToken::Real(tok) => Lookahead::Token(tok.kind),
                    InputToken::VirtualSemi { .. } => Lookahead::VirtualSemi,
                };
            }
            n -= 1;
            idx += 1;
        }
    }
    fn current_span(&self) -> DebugSpan {
        self.tokens
            .get(self.next_non_trivia_index(self.pos))
            .copied()
            .map_or_else(
                || {
                    let end = u32::try_from(self.src.len()).unwrap_or(u32::MAX);
                    DebugSpan { start: end, end }
                },
                InputToken::span,
            )
    }
    fn at(&self, kind: TokenKind) -> bool {
        self.current() == Lookahead::Token(kind)
    }
    fn at_vs(&self) -> bool {
        self.current() == Lookahead::VirtualSemi
    }
    fn at_eof(&self) -> bool {
        self.at(T::Eof)
    }
    fn at_lower_ident_like(&self) -> bool {
        matches!(self.current(), Lookahead::Token(k) if k.is_lower_ident_like())
    }
    fn at_gt_closing(&self) -> bool {
        matches!(
            self.current(),
            Lookahead::Token(T::Gt | T::Shr | T::ShrEq | T::GtEq)
        )
    }
    fn at_sync(&self, set: &[TokenKind]) -> bool {
        self.at_vs() || matches!(self.current(), Lookahead::Token(k) if set.contains(&k))
    }
    fn push_token(&mut self, kind: SyntaxKind, text_len: u32) {
        self.events.push(ParseEvent::Token { kind, text_len });
    }
    fn emit_input_token(&mut self, item: InputToken) {
        match item {
            InputToken::Real(tok) => self.push_token(token_to_syntax_kind(tok.kind), tok.len),
            InputToken::VirtualSemi { .. } => self.push_token(S::VirtualSemi, 0),
        }
    }
    fn eat_trivia_where(&mut self, pred: fn(TokenKind) -> bool) {
        if self.pending_split.is_some() {
            return;
        }
        while let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied() {
            if !pred(tok.kind) {
                break;
            }
            self.push_token(token_to_syntax_kind(tok.kind), tok.len);
            self.pos += 1;
        }
    }
    fn eat_trivia(&mut self) {
        self.eat_trivia_where(TokenKind::is_trivia);
    }
    fn eat_docs(&mut self, target: TokenKind) {
        while self.pending_split.is_none() {
            let mut idx = self.pos;
            while let Some(InputToken::Real(tok)) = self.tokens.get(idx).copied() {
                if is_non_doc_trivia(tok.kind) {
                    idx += 1;
                } else {
                    break;
                }
            }
            if !matches!(self.tokens.get(idx), Some(InputToken::Real(tok)) if tok.kind == target) {
                break;
            }
            self.eat_trivia_where(is_non_doc_trivia);
            if let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied() {
                self.push_token(token_to_syntax_kind(target), tok.len);
                self.pos += 1;
            }
        }
    }
    fn start(&mut self) -> Marker {
        self.eat_trivia();
        self.start_raw()
    }
    fn start_with_docs(&mut self) -> Marker {
        self.eat_trivia_where(is_non_doc_trivia);
        let m = self.start_raw();
        self.eat_docs(T::OuterDocComment);
        m
    }
    fn start_raw(&mut self) -> Marker {
        let pos = self.events.len();
        self.events.push(ParseEvent::StartNode {
            kind: S::Tombstone,
            forward_parent: None,
        });
        Marker(pos)
    }
    fn checkpoint(&mut self) -> usize {
        self.eat_trivia();
        self.events.len()
    }
    fn start_at(&mut self, checkpoint: usize) -> Marker {
        let pos = self.events.len();
        self.events.push(ParseEvent::StartNode {
            kind: S::Tombstone,
            forward_parent: None,
        });
        let mut cur = checkpoint;
        while let Some(ParseEvent::StartNode {
            forward_parent: Some(delta),
            ..
        }) = self.events.get(cur)
        {
            let next = cur.saturating_add(*delta as usize);
            if next <= cur || next >= self.events.len() {
                break;
            }
            cur = next;
        }
        if let Some(ParseEvent::StartNode { forward_parent, .. }) = self.events.get_mut(cur) {
            *forward_parent = u32::try_from(pos - cur).ok();
        }
        Marker(pos)
    }
    fn complete(&mut self, m: Marker, kind: SyntaxKind) {
        if let Some(ParseEvent::StartNode { kind: slot, .. }) = self.events.get_mut(m.0) {
            *slot = kind;
        }
        self.events.push(ParseEvent::FinishNode);
    }
    fn abandon(&mut self, m: Marker) {
        if m.0 == self.events.len().saturating_sub(1) {
            self.events.pop();
        } else if let Some(ParseEvent::StartNode { kind, .. }) = self.events.get_mut(m.0) {
            *kind = S::Tombstone;
        }
    }
    fn node(&mut self, kind: SyntaxKind, f: impl FnOnce(&mut Self)) {
        let m = self.start();
        f(self);
        self.complete(m, kind);
    }
    fn doc_node(&mut self, kind: SyntaxKind, f: impl FnOnce(&mut Self)) {
        let m = self.start_with_docs();
        f(self);
        self.complete(m, kind);
    }
    fn node_at(&mut self, cp: usize, kind: SyntaxKind, f: impl FnOnce(&mut Self)) {
        let m = self.start_at(cp);
        f(self);
        self.complete(m, kind);
    }
    fn bump(&mut self) {
        if let Some((kind, len)) = self.pending_split.take() {
            self.push_token(token_to_syntax_kind(kind), len);
            return;
        }
        self.eat_trivia();
        if let Some(item) = self.tokens.get(self.pos).copied() {
            if matches!(item, InputToken::Real(tok) if tok.kind == T::Eof) {
                return;
            }
            self.emit_input_token(item);
            self.pos += 1;
        }
    }
    fn bump_node(&mut self, kind: SyntaxKind) {
        self.node(kind, Self::bump);
    }
    fn eat(&mut self, kind: TokenKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn expect(&mut self, kind: TokenKind, msg: &str) -> bool {
        if self.eat(kind) {
            true
        } else {
            self.error(None, msg);
            false
        }
    }
    fn expect_lower_ident_like(&mut self, msg: &str) -> bool {
        if self.at_lower_ident_like() {
            self.bump();
            true
        } else {
            self.error(None, msg);
            false
        }
    }
    fn eat_virtual_semis(&mut self) {
        while self.at_vs() {
            self.bump();
        }
    }
    fn expect_gt_closing(&mut self) -> bool {
        if let Some((split_kind, split_len)) = self.pending_split {
            match split_kind {
                T::Gt => {
                    self.pending_split = None;
                    self.push_token(S::Gt, split_len);
                    return true;
                }
                T::GtEq if split_len >= 2 => {
                    self.pending_split = Some((T::Eq, split_len - 1));
                    self.push_token(S::Gt, 1);
                    return true;
                }
                _ => {}
            }
        }
        let rem_kind = match self.current() {
            Lookahead::Token(T::Gt) => {
                self.bump();
                return true;
            }
            Lookahead::Token(T::Shr) => T::Gt,
            Lookahead::Token(T::ShrEq) => T::GtEq,
            Lookahead::Token(T::GtEq) => T::Eq,
            _ => {
                self.error(None, "expected `>` to close generic list");
                return false;
            }
        };
        self.eat_trivia();
        let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied() else {
            return false;
        };
        let rem = tok.len.saturating_sub(1);
        self.push_token(S::Gt, tok.len.min(1));
        self.pos += 1;
        if rem > 0 {
            self.pending_split = Some((rem_kind, rem));
        }
        true
    }
    fn error(&mut self, code: Option<DiagCode>, message: impl Into<String>) {
        let span = self.current_span();
        let msg = message.into();
        self.diagnostics.push(ParseDiagnostic {
            code,
            severity: DiagSeverity::Error,
            message: msg.clone(),
            span,
        });
        self.events.push(ParseEvent::Error { msg });
    }
    fn error_wildcard_import(&mut self) {
        self.error(
            Some(DiagCode::ESynWildcardImport),
            "wildcard imports (`*`) are forbidden in Gift Core v1.0",
        );
        self.bump();
    }
    fn bump_error_token(&mut self, msg: &str) {
        if !self.at_eof() {
            self.node(S::Error, |p| {
                p.error(None, msg);
                p.bump();
            });
        }
    }
    fn recover_until(&mut self, sync: &[TokenKind]) {
        if self.at_eof() || self.at_sync(sync) {
            return;
        }
        self.node(S::Error, |p| {
            while !p.at_eof() && !p.at_sync(sync) {
                let before = p.cursor_state();
                p.bump();
                if p.cursor_state() == before {
                    break;
                }
            }
        });
    }
    fn with_recursion<R>(&mut self, fallback: R, f: impl FnOnce(&mut Self) -> R) -> R {
        if self.depth >= MAX_RECURSION_DEPTH {
            self.error(None, "maximum syntax nesting depth exceeded");
            return fallback;
        }
        self.depth += 1;
        let out = f(self);
        self.depth -= 1;
        out
    }
    fn with_loop_depth(&mut self, depth: usize, f: impl FnOnce(&mut Self)) {
        let saved = self.loop_depth;
        self.loop_depth = depth;
        f(self);
        self.loop_depth = saved;
    }

    // ── Shared Delimited-List, Brace-Block, Clause & Path Helpers ────────────

    fn parse_sep_list(
        &mut self,
        done: impl Fn(&Self) -> bool,
        err_msg: &str,
        mut elem: impl FnMut(&mut Self),
    ) -> (usize, bool) {
        let (mut count, mut saw_comma) = (0usize, false);
        while !done(self) && !self.at_eof() {
            let before = self.cursor_state();
            elem(self);
            count += 1;
            if self.eat(T::Comma) {
                saw_comma = true;
            } else {
                break;
            }
            if self.cursor_state() == before {
                self.bump_error_token(err_msg);
            }
        }
        (count, saw_comma)
    }
    fn parse_bracketed(
        &mut self,
        open: TokenKind,
        close: TokenKind,
        label: &str,
        elem: impl FnMut(&mut Self),
    ) -> (usize, bool) {
        if !self.eat(open) {
            self.error(None, format!("expected opening delimiter for {label}"));
        }
        let res = self.parse_sep_list(|p| p.at(close), label, elem);
        if !self.eat(close) {
            self.error(None, format!("expected closing delimiter for {label}"));
        }
        res
    }
    fn parse_delim_comma_list(
        &mut self,
        open: TokenKind,
        close: TokenKind,
        node: SyntaxKind,
        label: &str,
        elem: impl FnMut(&mut Self),
    ) {
        self.node(node, |p| {
            p.parse_bracketed(open, close, label, elem);
        });
    }
    fn parse_angle_list(&mut self, node: SyntaxKind, err_msg: &str, elem: impl FnMut(&mut Self)) {
        self.node(node, |p| {
            p.expect(T::Lt, "expected `<`");
            p.parse_sep_list(Self::at_gt_closing, err_msg, elem);
            p.expect_gt_closing();
        });
    }
    fn parse_brace_list(&mut self, sep: BraceSep, label: &str, mut item: impl FnMut(&mut Self)) {
        if !self.eat(T::LBrace) {
            self.error(None, format!("expected `{{` for {label}"));
        }
        while !self.at(T::RBrace) && !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at(T::RBrace) || self.at_eof() {
                break;
            }
            item(self);
            match sep {
                BraceSep::Any => self.eat_virtual_semis(),
                BraceSep::OptComma => {
                    let _ = self.eat(T::Comma);
                    self.eat_virtual_semis();
                }
                BraceSep::CommaBreak | BraceSep::CommaError => {
                    if !self.eat(T::Comma) {
                        self.eat_virtual_semis();
                        if !self.at(T::RBrace) && !self.at_eof() {
                            if sep == BraceSep::CommaBreak {
                                break;
                            }
                            self.error(None, format!("expected `,` or `}}` in {label}"));
                        }
                    }
                }
            }
            if self.cursor_state() == before {
                self.bump_error_token(label);
            }
        }
        if !self.eat(T::RBrace) {
            self.error(None, format!("expected `}}` to close {label}"));
        }
    }
    fn parse_by_clause(&mut self, node: SyntaxKind, mut item: impl FnMut(&mut Self)) {
        self.node(node, |p| {
            p.expect(T::KwBy, "expected `by`");
            item(p);
            while p.eat(T::Comma) {
                let before = p.cursor_state();
                item(p);
                if p.cursor_state() == before {
                    break;
                }
            }
        });
    }
    fn eat_dot_upper_chain(&mut self) {
        while self.at(T::Dot) && self.nth(1) == Lookahead::Token(T::UpperIdent) {
            self.bump();
            self.bump();
        }
    }
    fn parse_ctor_pat_tail_opt(&mut self) {
        if matches!(self.current(), Lookahead::Token(T::LParen | T::LBrace)) {
            self.parse_ctor_pat_tail();
        }
    }
    fn parse_type_annot_opt(&mut self) {
        if self.eat(T::Colon) {
            self.parse_type_expr();
        }
    }
    fn parse_bind_rhs(&mut self, eq_msg: &str) {
        self.parse_type_annot_opt();
        self.expect(T::Eq, eq_msg);
        self.parse_expr(FULL);
    }
    fn parse_typed_binding_tail(&mut self, name_msg: &str, colon_msg: &str) {
        self.expect_lower_ident_like(name_msg);
        self.expect(T::Colon, colon_msg);
        self.parse_type_expr();
        if self.eat(T::Eq) {
            self.parse_expr(FULL);
        }
    }
    fn parse_required_expr(&mut self, full: bool, msg: &str) {
        if !self.parse_expr(full) {
            self.error(None, msg);
        }
    }
    fn parse_derive_opt(&mut self) {
        if self.at(T::KwBy) {
            self.parse_by_clause(S::DeriveClause, Self::parse_derive_item);
        }
    }
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod tests;
