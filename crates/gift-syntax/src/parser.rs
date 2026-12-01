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
    pub fn has_errors(&self) -> bool {
        !self.diagnostics.is_empty() || !self.lex_errors.is_empty()
    }
    #[must_use]
    pub fn is_ok(&self) -> bool {
        !self.has_errors()
    }
    #[must_use]
    pub fn to_ir_diagnostics(&self) -> Vec<Diagnostic> {
        self.diagnostics
            .iter()
            .filter_map(ParseDiagnostic::to_ir_diagnostic)
            .collect()
    }
    #[must_use]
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
            raw_tokens[idx + 1..]
                .iter()
                .map(|t| token_to_asi_class(t.kind))
                .find(|c| !matches!(c, AsiClass::Trivia | AsiClass::Newline))
                .unwrap_or(AsiClass::Eof)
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

    // ── 1. Compilation Unit & Top-Level Items ────────────────────────────────

    fn parse_source_file(&mut self) {
        let m = self.start_raw();
        self.eat_docs(T::InnerDocComment);
        while !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at_eof() {
                break;
            }
            self.parse_top_item();
            self.eat_virtual_semis();
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token at top level");
            }
        }
        if let Some((kind, len)) = self.pending_split.take() {
            self.push_token(token_to_syntax_kind(kind), len);
        }
        while self.pos < self.tokens.len() {
            self.emit_input_token(self.tokens[self.pos]);
            self.pos += 1;
        }
        self.complete(m, S::SourceFile);
    }
    fn try_parse_common_item(&mut self) -> bool {
        match self.current() {
            Lookahead::Token(T::KwFn) => self.parse_fn_decl(),
            Lookahead::Token(T::KwCheck) => self.parse_check_decl(),
            Lookahead::Token(T::KwAlways) => self.parse_contract_decl(S::AlwaysDecl),
            Lookahead::Token(T::KwKeep) => self.parse_contract_decl(S::KeepDecl),
            Lookahead::Token(T::KwNever) => self.parse_contract_decl(S::NeverDecl),
            _ => return false,
        }
        true
    }
    fn parse_top_item(&mut self) {
        if self.try_parse_common_item() {
            return;
        }
        match self.current() {
            Lookahead::Token(T::KwBind) => self.parse_top_bind_decl(),
            Lookahead::Token(T::KwType) => self.parse_type_decl(),
            Lookahead::Token(T::KwPort) => self.parse_port_decl(),
            Lookahead::Token(T::KwUnit) => self.parse_unit_decl(),
            _ => self.doc_node(S::Error, |p| {
                p.error(None, "expected top-level declaration (`bind`, `type`, `fn`, `port`, `unit`, `always`, `keep`, `never`, or `check`)");
                p.bump();
                p.recover_until(TOP_SYNC);
            }),
        }
    }

    // ── 2. Left-Factored TopBindDecl (Imports & Top-Level Bindings) ──────────

    fn parse_top_bind_decl(&mut self) {
        self.doc_node(S::TopBindDecl, |p| {
            p.expect(T::KwBind, "expected `bind`");
            match p.current() {
                Lookahead::Token(k) if k.is_lower_ident_like() => {
                    p.bump();
                    match p.current() {
                        Lookahead::Token(T::Colon) => {
                            p.parse_bind_rhs("expected `=` after type annotation in `bind`")
                        }
                        Lookahead::Token(T::Eq) => {
                            p.bump();
                            p.parse_expr(FULL);
                        }
                        Lookahead::Token(T::Dot) => {
                            p.bump();
                            p.parse_top_bind_path_tail();
                        }
                        _ => p.error(
                            None,
                            "expected `:`, `=`, or `.` after identifier in top-level `bind`",
                        ),
                    }
                }
                Lookahead::Token(T::UpperIdent) => {
                    p.bump();
                    p.eat_dot_upper_chain();
                    p.parse_ctor_pat_tail_opt();
                    p.parse_bind_rhs("expected `=` in top-level pattern `bind`");
                }
                Lookahead::Token(k) if k == T::Underscore || is_literal_kind(k) => {
                    p.bump();
                    p.parse_bind_rhs("expected `=` in `bind` declaration");
                }
                Lookahead::Token(T::LParen) => {
                    p.parse_paren_pattern();
                    p.parse_bind_rhs("expected `=` in `bind` declaration");
                }
                _ => {
                    p.error(
                        None,
                        "expected identifier, pattern, or import path after `bind`",
                    );
                    p.recover_until(TOP_SYNC);
                }
            }
        });
    }
    fn parse_top_bind_path_tail(&mut self) {
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                self.bump();
                if self.eat(T::Dot) {
                    self.parse_top_bind_path_tail();
                } else if self.eat(T::Colon) {
                    self.expect_lower_ident_like("expected lowercase alias after `:`");
                }
            }
            Lookahead::Token(T::UpperIdent) => {
                self.bump();
                if matches!(self.current(), Lookahead::Token(T::LParen | T::LBrace)) {
                    self.parse_ctor_pat_tail();
                    self.parse_bind_rhs("expected `=` after constructor pattern in `bind`");
                    return;
                }
                if self.at(T::Dot) {
                    while self.eat(T::Dot) {
                        if self.at(T::Star) {
                            self.error_wildcard_import();
                            return;
                        }
                        self.expect(T::UpperIdent, "expected uppercase variant or type name");
                    }
                    self.parse_ctor_pat_tail_opt();
                }
                self.parse_type_annot_opt();
                if self.eat(T::Eq) {
                    self.parse_expr(FULL);
                }
            }
            Lookahead::Token(T::LBrace) => self.node(S::ImportList, |p| {
                p.parse_brace_list(BraceSep::CommaError, "import list", Self::parse_import_item);
            }),
            Lookahead::Token(T::Star) => self.error_wildcard_import(),
            _ => self.error(
                None,
                "expected module/item name or `{ ... }` after `.` in `bind`",
            ),
        }
    }
    fn parse_import_item(&mut self) {
        self.node(S::ImportItem, |p| match p.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                p.bump();
                if p.eat(T::Colon) {
                    p.expect_lower_ident_like("expected lowercase alias after `:`");
                }
            }
            Lookahead::Token(T::UpperIdent) => {
                p.bump();
                if p.eat(T::Colon) {
                    p.expect(T::UpperIdent, "expected uppercase alias after `:`");
                }
            }
            Lookahead::Token(T::Star) => p.error_wildcard_import(),
            _ => {
                p.error(None, "expected import item identifier");
                if !p.at(T::Comma) && !p.at(T::RBrace) {
                    p.bump();
                }
            }
        });
    }

    // ── 3. TypeDecl, RecordBody, SumBody, WireTag, DeriveClause ──────────────

    fn parse_type_decl(&mut self) {
        self.doc_node(S::TypeDecl, |p| {
            p.expect(T::KwType, "expected `type`");
            p.expect(T::UpperIdent, "expected uppercase type name");
            if p.at(T::Lt) {
                p.parse_type_param_list();
            }
            if p.eat(T::Eq) {
                p.parse_type_body();
            } else if p.at(T::LBrace) {
                p.parse_record_body();
            } else {
                p.error(None, "expected `=` or `{` in `type` declaration");
            }
            p.parse_derive_opt();
        });
    }
    fn parse_type_param_list(&mut self) {
        self.parse_angle_list(
            S::TypeParamList,
            "unexpected token in type parameter list",
            |p| {
                p.node(S::TypeParam, |p| {
                    p.expect(T::UpperIdent, "expected uppercase type parameter name");
                    if p.eat(T::Colon) {
                        p.parse_type_expr();
                    } else if p.eat(T::KwBy) {
                        p.parse_type_path();
                        while p.eat(T::Plus) {
                            p.parse_type_path();
                        }
                    }
                    if p.eat(T::Eq) {
                        p.parse_type_arg();
                    }
                });
            },
        );
    }
    fn parse_type_body(&mut self) {
        match self.current() {
            Lookahead::Token(T::Pipe) => self.node(S::SumBody, |p| {
                while p.eat(T::Pipe) {
                    let before = p.cursor_state();
                    p.parse_variant_item();
                    if p.cursor_state() == before {
                        break;
                    }
                }
            }),
            Lookahead::Token(T::LBrace) => self.node(S::SumBody, |p| {
                p.parse_brace_list(BraceSep::Any, "sum type body", |p| {
                    if p.eat(T::Pipe) {
                        p.parse_variant_item();
                    } else {
                        p.error(None, "expected `|` before sum type variant");
                        p.bump();
                    }
                });
            }),
            _ => self.parse_type_expr(),
        }
    }
    fn parse_record_body(&mut self) {
        self.node(S::RecordBody, |p| {
            p.parse_brace_list(
                BraceSep::OptComma,
                "record body",
                Self::parse_field_or_tombstone,
            )
        });
    }
    fn parse_field_or_tombstone(&mut self) {
        let m = self.start_with_docs();
        if self.at(T::Hash) {
            self.parse_wire_tag();
            if self.eat(T::Colon) {
                self.expect(T::Underscore, "expected `_` for field tombstone");
                self.complete(m, S::FieldTombstone);
                return;
            }
        }
        self.parse_typed_binding_tail("expected field name", "expected `:` after field name");
        self.complete(m, S::FieldDecl);
    }
    fn parse_variant_item(&mut self) {
        let m = self.start_with_docs();
        if self.at(T::Hash) {
            self.parse_wire_tag();
            if self.at(T::Colon) && self.nth(1) == Lookahead::Token(T::Underscore) {
                self.bump();
                self.bump();
                self.complete(m, S::VariantTombstone);
                return;
            }
            if self.eat(T::Underscore) {
                self.complete(m, S::VariantTombstone);
                return;
            }
        }
        self.expect(T::UpperIdent, "expected uppercase variant constructor name");
        if self.at(T::LParen) {
            self.parse_bracketed(
                T::LParen,
                T::RParen,
                "variant payload types",
                Self::parse_type_expr,
            );
        } else if self.at(T::LBrace) {
            self.parse_record_body();
        }
        self.complete(m, S::VariantDecl);
    }
    fn parse_wire_tag(&mut self) {
        self.node(S::WireTag, |p| {
            p.expect(T::Hash, "expected `#`");
            p.expect(T::IntLit, "expected integer wire tag after `#`");
        });
    }
    fn parse_derive_item(&mut self) {
        self.node(S::DeriveItem, |p| {
            p.parse_type_path();
            if p.at(T::LParen) {
                p.parse_arg_list();
            }
        });
    }
    fn parse_type_path(&mut self) {
        self.node(S::TypePath, |p| {
            while p.at_lower_ident_like() && p.nth(1) == Lookahead::Token(T::Dot) {
                p.bump();
                p.bump();
            }
            p.expect(T::UpperIdent, "expected uppercase type name");
        });
    }

    // ── 4. FnDecl, PortDecl, UnitDecl, Contracts ─────────────────────────────

    fn parse_fn_sig(&mut self, fn_msg: &str, name_msg: &str) {
        self.expect(T::KwFn, fn_msg);
        self.expect_lower_ident_like(name_msg);
        if self.at(T::Lt) {
            self.parse_type_param_list();
        }
        self.parse_delim_comma_list(T::LParen, T::RParen, S::ParamList, "parameter list", |p| {
            p.node(S::Param, |p| {
                p.parse_typed_binding_tail(
                    "expected parameter name",
                    "expected `:` after parameter name",
                )
            });
        });
        if self.eat(T::Arrow) {
            self.parse_type_expr();
        }
        if self.at(T::KwBy) {
            self.parse_by_clause(S::EffectClause, Self::parse_type_path);
        }
    }
    fn parse_fn_decl(&mut self) {
        self.doc_node(S::FnDecl, |p| {
            p.parse_fn_sig("expected `fn`", "expected function name");
            p.with_loop_depth(0, |p| {
                if p.at(T::LBrace) {
                    p.parse_block();
                } else if p.eat(T::Eq) {
                    p.parse_expr(FULL);
                } else {
                    p.error(None, "expected `{ ... }` or `= expr` for function body");
                }
            });
        });
    }
    fn parse_port_decl(&mut self) {
        self.doc_node(S::PortDecl, |p| {
            p.expect(T::KwPort, "expected `port`");
            p.expect(T::UpperIdent, "expected uppercase port name");
            if p.at(T::Lt) {
                p.parse_type_param_list();
            }
            p.parse_brace_list(BraceSep::Any, "port body", |p| {
                p.doc_node(S::PortMember, |p| {
                    p.parse_fn_sig(
                        "expected `fn` in port member declaration",
                        "expected port method name",
                    )
                });
            });
        });
    }
    fn parse_unit_decl(&mut self) {
        self.doc_node(S::UnitDecl, |p| {
            p.expect(T::KwUnit, "expected `unit`");
            p.expect(T::UpperIdent, "expected uppercase unit name");
            if p.eat(T::Eq) {
                p.parse_type_expr();
            }
            p.parse_derive_opt();
        });
    }
    fn parse_contract_decl(&mut self, node_kind: SyntaxKind) {
        self.doc_node(node_kind, |p| {
            p.bump();
            if p.at_lower_ident_like() {
                p.bump();
            }
            p.expect(T::Colon, "expected `:` in contract declaration");
            p.parse_expr(FULL);
        });
    }
    fn parse_check_decl(&mut self) {
        self.doc_node(S::CheckDecl, |p| {
            p.expect(T::KwCheck, "expected `check`");
            if p.at_lower_ident_like() {
                p.bump();
            }
            if p.at(T::LBrace) {
                p.parse_block();
            } else if p.eat(T::Colon) {
                p.parse_expr(FULL);
            } else {
                p.error(
                    None,
                    "expected `{ ... }` or `: expr` in `check` declaration",
                );
            }
        });
    }

    // ── 5. Blocks & Statements ───────────────────────────────────────────────

    fn parse_block(&mut self) {
        self.node(S::Block, |p| {
            p.with_recursion((), |p| {
                p.parse_brace_list(BraceSep::Any, "block", Self::parse_block_item)
            })
        });
    }
    fn parse_block_item(&mut self) {
        if self.try_parse_common_item() {
            return;
        }
        if self.at(T::KwBind) {
            self.node(S::LocalBindStmt, |p| {
                p.expect(T::KwBind, "expected `bind`");
                p.parse_pattern();
                p.parse_bind_rhs("expected `=` in `bind` statement");
            });
        } else {
            let m = self.start();
            if self.parse_expr(FULL) {
                self.complete(m, S::ExprStmt);
            } else {
                self.abandon(m);
                self.error(None, "expected statement or expression");
                self.recover_until(BLOCK_SYNC);
            }
        }
    }

    // ── 6. Patterns (Left-Factored LL(1)) ────────────────────────────────────

    fn parse_pattern(&mut self) {
        self.with_recursion((), |p| match p.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                let m = p.start();
                p.bump();
                if p.at(T::Dot) {
                    while p.eat(T::Dot) {
                        if p.at_lower_ident_like() {
                            p.bump();
                        } else if p.at(T::UpperIdent) {
                            p.bump();
                            p.eat_dot_upper_chain();
                            break;
                        } else {
                            p.error(None, "expected identifier after `.` in pattern path");
                            break;
                        }
                    }
                    p.parse_ctor_pat_tail_opt();
                    p.complete(m, S::CtorPat);
                } else {
                    p.complete(m, S::IdentPat);
                }
            }
            Lookahead::Token(T::UpperIdent) => p.node(S::CtorPat, |p| {
                p.bump();
                p.eat_dot_upper_chain();
                p.parse_ctor_pat_tail_opt();
            }),
            Lookahead::Token(T::Underscore) => p.bump_node(S::WildcardPat),
            Lookahead::Token(k) if is_literal_kind(k) => p.bump_node(S::LiteralPat),
            Lookahead::Token(T::Minus)
                if matches!(
                    p.nth(1),
                    Lookahead::Token(T::IntLit | T::DecLit | T::FloatLit | T::UnitLit)
                ) =>
            {
                p.node(S::LiteralPat, |p| {
                    p.bump();
                    p.bump();
                });
            }
            Lookahead::Token(T::LParen) => p.parse_paren_pattern(),
            _ => p.node(S::Error, |p| {
                p.error(None, "expected pattern");
                if !p.at_eof() && !p.at_sync(PAT_SYNC) {
                    p.bump();
                }
            }),
        });
    }
    fn parse_paren_pattern(&mut self) {
        self.parse_delim_comma_list(
            T::LParen,
            T::RParen,
            S::TuplePat,
            "tuple pattern",
            Self::parse_pattern,
        );
    }
    fn parse_ctor_pat_tail(&mut self) {
        if self.at(T::LParen) {
            self.parse_bracketed(
                T::LParen,
                T::RParen,
                "constructor pattern",
                Self::parse_pattern,
            );
        } else if self.at(T::LBrace) {
            self.parse_brace_list(BraceSep::CommaBreak, "record pattern", |p| {
                p.node(S::FieldPat, |p| {
                    p.expect_lower_ident_like("expected field name in record pattern");
                    if p.eat(T::Colon) {
                        p.parse_pattern();
                    }
                });
            });
        }
    }

    // ── 7. Type Expressions (Strict LL(1) with `>>` Splitting) ───────────────

    fn parse_type_expr(&mut self) {
        self.with_recursion((), |p| {
            let cp = p.checkpoint();
            let mut allow_opt = true;
            match p.current() {
                Lookahead::Token(k) if k.is_lower_ident_like() || k == T::UpperIdent => {
                    p.node(S::TypeExpr, |p| {
                        p.parse_type_path();
                        if p.at(T::Lt) {
                            p.parse_type_arg_list();
                        }
                    })
                }
                Lookahead::Token(T::LBracket) => p.node(S::SliceType, |p| {
                    p.bump();
                    p.parse_type_expr();
                    p.expect(T::RBracket, "expected `]` to close slice type");
                }),
                Lookahead::Token(T::LParen) => {
                    let m = p.start();
                    p.parse_bracketed(
                        T::LParen,
                        T::RParen,
                        "type expression",
                        Self::parse_type_expr,
                    );
                    if p.eat(T::Arrow) {
                        if p.at(T::LBrace) {
                            p.parse_bracketed(
                                T::LBrace,
                                T::RBrace,
                                "effect row",
                                Self::parse_type_path,
                            );
                        }
                        p.parse_type_expr();
                        p.complete(m, S::FnType);
                        allow_opt = false;
                    } else {
                        p.complete(m, S::TupleType);
                    }
                }
                _ => {
                    p.node(S::Error, |p| p.error(None, "expected type expression"));
                    allow_opt = false;
                }
            }
            if allow_opt && p.eat(T::Question) {
                p.node_at(cp, S::OptionalType, |_| {});
            }
        });
    }
    fn parse_type_arg_list(&mut self) {
        self.parse_angle_list(
            S::TypeArgList,
            "unexpected token in type argument list",
            Self::parse_type_arg,
        );
    }
    fn parse_type_arg(&mut self) {
        if self.at(T::IntLit) {
            self.bump();
        } else {
            self.parse_type_expr();
        }
    }

    // ── 8. 18-Level Pratt Expression Parser + BreakNoBlock Disambiguation ────

    fn parse_expr(&mut self, full: bool) -> bool {
        self.parse_expr_bp(0, full).is_some()
    }
    fn parse_expr_bp(&mut self, min_bp: u8, full: bool) -> Option<bool> {
        self.with_recursion(None, |p| {
            let cp = p.checkpoint();
            let mut can_struct = p.parse_nud(full)?;
            let mut last_non_assoc_bp: Option<u8> = None;
            loop {
                let before = p.cursor_state();
                let Lookahead::Token(op) = p.current() else { break; };
                if let Some(l_bp) = postfix_binding_power(op) {
                    if l_bp < min_bp { break; }
                    can_struct = p.parse_postfix(cp, can_struct);
                    last_non_assoc_bp = None;
                } else if op == T::LBrace && full && can_struct {
                    if 35 < min_bp { break; }
                    p.node_at(cp, S::StructExpr, |p| {
                        p.parse_brace_list(BraceSep::CommaBreak, "record literal", |p| {
                            p.node(S::StructFieldInit, |p| {
                                p.expect_lower_ident_like("expected field name in record literal");
                                if p.eat(T::Colon) { p.parse_required_expr(FULL, "expected field value expression"); }
                            });
                        });
                    });
                    can_struct = false;
                    last_non_assoc_bp = None;
                } else if op == T::Bang && matches!(p.nth(1), Lookahead::Token(T::LParen | T::LBracket | T::LBrace)) {
                    p.node_at(cp, S::Error, |p| {
                        p.error(Some(DiagCode::ESynNoMacro), "macros (`ident!(...)`) are forbidden in Gift Core v1.0; use `by Path(...)` derives");
                        p.bump();
                        p.skip_balanced_group();
                    });
                    can_struct = false;
                } else if let Some((l_bp, r_bp, assoc, node_kind)) = infix_spec(op) {
                    if l_bp < min_bp { break; }
                    if assoc == Assoc::NonAssoc && last_non_assoc_bp == Some(l_bp) {
                        if l_bp == 2 { p.error(Some(DiagCode::ESynChainAssign), "chained assignment is forbidden in Gift Core v1.0"); }
                        else { p.error(None, "chained non-associative operator is forbidden; add parentheses"); }
                    }
                    p.node_at(cp, node_kind, |p| {
                        p.bump();
                        let rhs_min_bp = if assoc == Assoc::NonAssoc { r_bp.saturating_add(1) } else { r_bp };
                        if p.parse_expr_bp(rhs_min_bp, full).is_none() { p.error(None, "expected expression after operator"); }
                    });
                    can_struct = false;
                    last_non_assoc_bp = (assoc == Assoc::NonAssoc).then_some(l_bp);
                } else {
                    break;
                }
                if p.cursor_state() == before { break; }
            }
            Some(can_struct)
        })
    }
    fn parse_nud(&mut self, full: bool) -> Option<bool> {
        let Lookahead::Token(kind) = self.current() else {
            return None;
        };
        match kind {
            T::PipePipe | T::Pipe => self.parse_lambda_expr(full),
            T::KwBreak => self.parse_loop_ctrl(T::KwBreak, S::BreakExpr, Some(full)),
            T::KwContinue => self.parse_loop_ctrl(T::KwContinue, S::ContinueExpr, None),
            T::Minus | T::Bang | T::Tilde => {
                let r_bp = prefix_binding_power(kind).unwrap_or(33);
                self.node(S::UnaryExpr, |p| {
                    p.bump();
                    if p.parse_expr_bp(r_bp, full).is_none() {
                        p.error(None, "expected expression after unary operator");
                    }
                });
            }
            k if is_literal_kind(k) => self.bump_node(S::LiteralExpr),
            T::StringStart => self.node(S::LiteralExpr, |p| {
                p.bump();
                loop {
                    let before = p.cursor_state();
                    p.parse_required_expr(FULL, "expected expression inside string interpolation");
                    if p.eat(T::StringMid) {
                        if p.cursor_state() == before {
                            break;
                        }
                        continue;
                    }
                    if p.eat(T::StringEnd) {
                        break;
                    }
                    p.error(None, "unterminated string interpolation");
                    break;
                }
            }),
            k if k.is_lower_ident_like() => self.bump_node(S::PathExpr),
            T::UpperIdent => {
                self.bump_node(S::PathExpr);
                return Some(true);
            }
            T::LBrace => {
                return full.then(|| {
                    self.parse_block();
                    false
                });
            }
            T::KwWhen => self.parse_when_expr(),
            T::KwMatch => self.node(S::MatchExpr, |p| {
                p.expect(T::KwMatch, "expected `match`");
                p.parse_required_expr(NO_STRUCT, "expected scrutinee expression after `match`");
                p.parse_brace_list(BraceSep::OptComma, "`match` expression", |p| {
                    p.node(S::MatchArm, |p| {
                        p.parse_pattern();
                        if p.at_vs() && p.nth(1) == Lookahead::Token(T::KwWhen) {
                            p.bump();
                        }
                        if p.eat(T::KwWhen) {
                            p.parse_required_expr(FULL, "expected guard expression after `when`");
                        }
                        p.expect(T::Arrow, "expected `->` in `match` arm");
                        p.parse_required_expr(FULL, "expected body expression in `match` arm");
                    });
                });
            }),
            T::KwFor => self.node(S::ForExpr, |p| {
                p.expect(T::KwFor, "expected `for`");
                p.parse_pattern();
                p.expect(T::KwIn, "expected `in` after `for` loop pattern");
                p.parse_required_expr(NO_STRUCT, "expected iterable expression after `in`");
                let next_depth = p.loop_depth + 1;
                p.with_loop_depth(next_depth, Self::parse_block);
            }),
            T::KwWithin => self.node(S::WithinExpr, |p| {
                p.bump();
                p.parse_required_expr(NO_STRUCT, "expected budget expression after `within`");
                p.parse_block();
            }),
            T::KwDecide => self.node(S::DecideExpr, |p| {
                p.bump();
                let _ = p.eat(T::StringLit);
            }),
            T::LParen => {
                let m = self.start();
                let (count, saw_comma) =
                    self.parse_bracketed(T::LParen, T::RParen, "parenthesized expression", |p| {
                        p.parse_required_expr(FULL, "expected expression");
                    });
                self.complete(
                    m,
                    if count == 1 && !saw_comma {
                        S::ParenExpr
                    } else {
                        S::TupleExpr
                    },
                );
            }
            T::LBracket => self.parse_delim_comma_list(
                T::LBracket,
                T::RBracket,
                S::ArrayExpr,
                "array literal",
                |p| {
                    p.parse_required_expr(FULL, "expected expression in array literal");
                },
            ),
            _ => return None,
        }
        Some(false)
    }
    fn parse_postfix(&mut self, cp: usize, can_struct: bool) -> bool {
        let m = self.start_at(cp);
        match self.current() {
            Lookahead::Token(T::Dot) => {
                self.bump();
                match self.current() {
                    Lookahead::Token(T::Lt) => {
                        self.parse_type_arg_list();
                        self.complete(m, S::TypeAppExpr);
                        can_struct
                    }
                    Lookahead::Token(T::UpperIdent) => {
                        self.bump();
                        self.complete(m, S::FieldExpr);
                        true
                    }
                    Lookahead::Token(k) if k.is_lower_ident_like() || k == T::IntLit => {
                        self.bump();
                        self.complete(m, S::FieldExpr);
                        false
                    }
                    _ => {
                        self.error(None, "expected field name, variant name, tuple index, or `<TypeArgs>` after `.`");
                        self.complete(m, S::FieldExpr);
                        false
                    }
                }
            }
            Lookahead::Token(T::LParen) => {
                self.parse_arg_list();
                self.complete(m, S::CallExpr);
                false
            }
            Lookahead::Token(T::LBracket) => {
                self.bump();
                self.parse_required_expr(FULL, "expected index expression");
                self.expect(T::RBracket, "expected `]` to close index expression");
                self.complete(m, S::IndexExpr);
                false
            }
            Lookahead::Token(T::Question) => {
                self.bump();
                self.complete(m, S::TryExpr);
                false
            }
            _ => {
                self.abandon(m);
                can_struct
            }
        }
    }
    fn parse_arg_list(&mut self) {
        self.parse_delim_comma_list(T::LParen, T::RParen, S::ArgList, "argument list", |p| {
            p.node(S::Arg, |p| {
                if p.at_lower_ident_like() && p.nth(1) == Lookahead::Token(T::Colon) {
                    p.bump();
                    p.bump();
                    p.parse_required_expr(FULL, "expected expression after `:` in named argument");
                } else {
                    p.parse_required_expr(FULL, "expected argument expression");
                }
            });
        });
    }
    fn parse_lambda_expr(&mut self, full: bool) {
        self.node(S::LambdaExpr, |p| {
            if !p.eat(T::PipePipe) {
                p.expect(T::Pipe, "expected `|` to start lambda parameter list");
                p.node(S::LambdaParamList, |p| {
                    p.parse_sep_list(
                        |p| p.at(T::Pipe),
                        "unexpected token in lambda parameter list",
                        |p| {
                            p.node(S::LambdaParam, |p| {
                                p.expect_lower_ident_like("expected lambda parameter name");
                                p.parse_type_annot_opt();
                            });
                        },
                    );
                });
                p.expect(T::Pipe, "expected `|` to close lambda parameter list");
            }
            p.with_loop_depth(0, |p| {
                if p.parse_expr_bp(1, full).is_none() {
                    p.error(None, "expected lambda body expression");
                }
            });
        });
    }
    fn parse_when_expr(&mut self) {
        self.node(S::WhenExpr, |p| {
            p.expect(T::KwWhen, "expected `when`");
            p.parse_required_expr(NO_STRUCT, "expected condition expression after `when`");
            p.parse_block();
            if p.at(T::KwElse) {
                p.node(S::ElseClause, |p| {
                    p.bump();
                    if p.at(T::KwWhen) {
                        p.parse_when_expr();
                    } else {
                        p.parse_block();
                    }
                });
            }
        });
    }
    fn parse_loop_ctrl(&mut self, kw: TokenKind, node: SyntaxKind, mode: Option<bool>) {
        self.node(node, |p| {
            if p.loop_depth == 0 {
                p.error(
                    Some(DiagCode::ESynLoopCtrlOutside),
                    "loop control (`break`/`continue`) is only allowed inside a `for` loop body",
                );
            }
            p.expect(kw, "expected loop control keyword");
            if let Some(expr_full) = mode
                && p.can_start_expr(expr_full)
            {
                let _ = p.parse_expr_bp(1, expr_full);
            }
        });
    }
    fn can_start_expr(&self, full: bool) -> bool {
        match self.current() {
            Lookahead::Token(k) if is_literal_kind(k) || k.is_lower_ident_like() => true,
            Lookahead::Token(
                T::StringStart
                | T::UpperIdent
                | T::KwWhen
                | T::KwMatch
                | T::KwFor
                | T::KwWithin
                | T::KwDecide
                | T::KwBreak
                | T::KwContinue
                | T::LParen
                | T::LBracket
                | T::PipePipe
                | T::Pipe
                | T::Minus
                | T::Bang
                | T::Tilde,
            ) => true,
            Lookahead::Token(T::LBrace) => full,
            _ => false,
        }
    }
    fn skip_balanced_group(&mut self) {
        let Some((open, close)) = DELIM_PAIRS.iter().copied().find(|&(o, _)| self.at(o)) else {
            return;
        };
        let mut nest = 0usize;
        while !self.at_eof() {
            let before = self.cursor_state();
            if self.at(open) {
                nest += 1;
                self.bump();
            } else if self.at(close) {
                self.bump();
                nest = nest.saturating_sub(1);
                if nest == 0 {
                    break;
                }
            } else {
                self.bump();
            }
            if self.cursor_state() == before {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_ok_lossless(src: &str) -> ParseResult {
        let res = parse(src);
        assert!(
            res.is_ok(),
            "expected zero errors, got diags={:?} lex={:?}",
            res.diagnostics,
            res.lex_errors
        );
        assert_eq!(res.cst.text(), src);
        res
    }
    fn assert_diag_count(src: &str, code: DiagCode, expected: usize) {
        let res = parse(src);
        let actual = res
            .diagnostics
            .iter()
            .filter(|d| d.code == Some(code))
            .count();
        assert_eq!(
            actual, expected,
            "expected {expected} {code:?} errors: {:?}",
            res.diagnostics
        );
        assert_eq!(res.cst.text(), src);
    }

    #[test]
    fn parses_spec_end_to_end_example_losslessly() {
        let res = assert_ok_lossless(
            "//! Order settlement module.\n\
             /// Order lifecycle state machine.\n\
             type OrderState = {\n  | #1 Pending\n  | #2 Paid(Decimal<2>)\n  | #3 : _\n} by Eq, Codec\n\n\
             port Ledger {\n  fn commit(s: OrderState) -> Outcome4\n}\n\n\
             unit Millis = Int by Eq\n\n\
             fn settle(s: OrderState, cap: Ledger) -> Outcome4 by Ledger {\n\
               always chk: s != OrderState.Pending\n\
               within GasBudget(1000) {\n    cap.commit(s)\n  }\n}\n",
        );
        assert_eq!(res.cst.kind(), SyntaxKind::SourceFile);
    }

    #[test]
    fn pratt_18_level_precedence_and_non_assoc_chain_assign() {
        assert_ok_lossless(
            "fn f(a: Int, b: Int) -> Int {\n\
               bind x = 0..10 |> sum ?? 42\n\
               bind y = -a.b(1, k: 2)[0]? + 3 * 4\n\
               bind z = |v: Int| v + 1\n\
               bind w = || 99\n\
               always p: a == b ==> a <= b\n\
               x + y + z(w())\n}\n",
        );
        assert_diag_count("fn bad() {\n  a = b = c\n}\n", DiagCode::ESynChainAssign, 1);
    }

    #[test]
    fn break_no_block_and_expr_no_struct_disambiguation() {
        assert_ok_lossless(
            "fn loops(items: [Int], cond: Bool) -> Int? {\n\
               for x in items {\n    when cond {\n      break x\n    } else {\n      continue\n    }\n  }\n\
               for x in items {\n    when break {\n      x\n    }\n  }\n\
               match Status {\n    Status.Ok(v) when v > 0 -> v\n    _ -> decide \"handle remaining\"\n  }\n}\n",
        );
    }

    #[test]
    fn loop_control_outside_for_emits_diagnostic() {
        assert_diag_count(
            "fn outside() {\n  break 1\n  continue\n}\n",
            DiagCode::ESynLoopCtrlOutside,
            2,
        );
    }

    #[test]
    fn generic_shr_splitting_stays_lossless() {
        assert_ok_lossless(
            "type Nested = Map<Str, Vec<Option<Array<U8, 32>>>>\n\
             fn g(x: Int) -> Int = x.<Vec<Option<Int>>>()\n",
        );
    }

    #[test]
    fn wildcard_import_rejected_and_lossless() {
        assert_diag_count(
            "bind std.io.*\nbind std.fmt.{ Display, * }\n",
            DiagCode::ESynWildcardImport,
            2,
        );
    }

    #[test]
    fn adversarial_garbage_never_panics_or_loops_and_is_lossless() {
        for src in [
            "",
            "   \n\n  ",
            ")))))))",
            "{{{{{{{{",
            "fn (((( == == ==",
            "type = = = | # | # :",
            "bind a.b.c = = ! @ ; /* */ ?.",
            "match { when { for { within {",
            "\"unterminated { 1 + 2",
            "a = b = c = d = e",
            "x >> >> >>= >= <<<<",
        ] {
            assert_eq!(
                parse(src).cst.text(),
                src,
                "lossless roundtrip failed on: {src:?}"
            );
        }
    }

    #[test]
    fn parses_multiline_binary_exprs_and_preserves_uncoded_ir_diagnostics() {
        assert_ok_lossless(
            "fn calc(a: Int, b: Int, c: Int) -> Bool {\n\
               bind x = a\n    + b\n    * c\n    - 1\n    / 2\n    % 3\n\
               bind y = x\n    & 7\n    | 8\n    ^ 1\n    << 2\n    >> 1\n\
               y\n    == 0\n}\n",
        );
        let broken = parse("fn broken( -> Int { }\n");
        assert!(!broken.diagnostics.is_empty());
        assert!(broken.diagnostics.iter().any(|d| d.code.is_none()));
        assert_eq!(broken.to_ir_diagnostics().len(), broken.diagnostics.len());
    }
}
