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
        self.diagnostics.iter().filter_map(ParseDiagnostic::to_ir_diagnostic).collect()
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
    ParseResult { cst, events: parser.events, diagnostics: parser.diagnostics, sink_diagnostics, lex_errors }
}

// ── Table-Driven 18-Level Pratt Precedence & Token Dispatch ──────────────────

macro_rules! infix_table {
    ($(($l:expr, $r:expr, $a:ident, $n:ident => $($t:ident),+);)*) => {
        &[$($((TokenKind::$t, $l, $r, Assoc::$a, SyntaxKind::$n),)+)*]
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

const PREFIX_TABLE: &[(TokenKind, u8)] = &[
    (TokenKind::PipePipe, 1), (TokenKind::Pipe, 1), (TokenKind::KwBreak, 1),
    (TokenKind::Minus, 33), (TokenKind::Bang, 33), (TokenKind::Tilde, 33),
];

const POSTFIX_TABLE: &[(TokenKind, u8)] = &[
    (TokenKind::Dot, 35), (TokenKind::LParen, 35), (TokenKind::LBracket, 35), (TokenKind::Question, 35),
];

const fn infix_spec(kind: TokenKind) -> Option<(u8, u8, Assoc, SyntaxKind)> {
    let mut i = 0;
    while i < INFIX_TABLE.len() {
        let (tok, l_bp, r_bp, assoc, node) = INFIX_TABLE[i];
        if tok as u8 == kind as u8 { return Some((l_bp, r_bp, assoc, node)); }
        i += 1;
    }
    None
}

const fn lookup_bp(table: &[(TokenKind, u8)], kind: TokenKind) -> Option<u8> {
    let mut i = 0;
    while i < table.len() {
        if table[i].0 as u8 == kind as u8 { return Some(table[i].1); }
        i += 1;
    }
    None
}

/// Returns `(l_bp, r_bp, assoc)` for infix operators in the 18-level Pratt table.
#[must_use]
pub const fn infix_binding_power(kind: TokenKind) -> Option<(u8, u8, Assoc)> {
    match infix_spec(kind) {
        Some((l_bp, r_bp, assoc, _)) => Some((l_bp, r_bp, assoc)),
        None => None,
    }
}

/// Returns the right binding power `r_bp` for prefix operators in the 18-level Pratt table.
#[must_use]
pub const fn prefix_binding_power(kind: TokenKind) -> Option<u8> { lookup_bp(PREFIX_TABLE, kind) }

/// Returns the left binding power `l_bp` for postfix operators in the 18-level Pratt table.
#[must_use]
pub const fn postfix_binding_power(kind: TokenKind) -> Option<u8> { lookup_bp(POSTFIX_TABLE, kind) }

macro_rules! map_token_to_syntax {
    ($kind:expr, [$($same:ident),* $(,)?], {$($pat:pat => $out:expr),* $(,)?}) => {
        match $kind { $(TokenKind::$same => SyntaxKind::$same,)* $($pat => $out,)* }
    };
}

/// Maps a concrete lexer [`TokenKind`] to its CST [`SyntaxKind`].
#[must_use]
pub const fn token_to_syntax_kind(kind: TokenKind) -> SyntaxKind {
    map_token_to_syntax!(
        kind,
        [
            KwType, KwFn, KwPort, KwUnit, KwBind, KwAlways, KwKeep, KwNever, KwWhen, KwElse,
            KwCheck, KwMatch, KwFor, KwDecide, KwTrue, KwFalse, KwWithin, KwIn, KwBy, KwBreak,
            KwContinue, LowerIdent, UpperIdent, Underscore, IntLit, UnitLit, LParen, RParen,
            LBracket, RBracket, LBrace, RBrace, Comma, Colon, Dot, DotDot, DotDotEq, Hash,
            Question, QuestionQuestion, Arrow, PipeGt, Plus, PlusEq, Minus, MinusEq, Star, StarEq,
            Slash, SlashEq, Percent, PercentEq, Amp, AmpAmp, AmpEq, Pipe, PipePipe, PipeEq, Caret,
            CaretEq, Tilde, Bang, BangEq, Eq, EqEq, Lt, LtEq, Shl, ShlEq, Gt, GtEq, Shr, ShrEq,
            Whitespace, Newline, LineComment, OuterDocComment, InnerDocComment, Error, Eof,
        ],
        {
            TokenKind::DecLit | TokenKind::FloatLit => SyntaxKind::DecLit,
            TokenKind::StringLit | TokenKind::StringStart | TokenKind::StringMid | TokenKind::StringEnd => SyntaxKind::StringLit,
            TokenKind::Implies => SyntaxKind::FatImplies,
            TokenKind::Iff => SyntaxKind::FatIff,
        }
    )
}

/// Classifies a lexer [`TokenKind`] for the ASI Mealy state machine (`crate::asi`).
#[must_use]
pub const fn token_to_asi_class(kind: TokenKind) -> AsiClass {
    use TokenKind as T;
    match kind {
        T::Whitespace | T::LineComment | T::OuterDocComment | T::InnerDocComment => AsiClass::Trivia,
        T::Newline => AsiClass::Newline,
        T::Eof => AsiClass::Eof,
        T::LParen => AsiClass::OpenDelim(DelimKind::Paren),
        T::RParen => AsiClass::CloseDelim(DelimKind::Paren),
        T::LBracket => AsiClass::OpenDelim(DelimKind::Bracket),
        T::RBracket => AsiClass::CloseDelim(DelimKind::Bracket),
        T::LBrace => AsiClass::OpenDelim(DelimKind::Brace),
        T::RBrace => AsiClass::CloseDelim(DelimKind::Brace),
        T::Dot | T::PipeGt | T::QuestionQuestion | T::KwElse | T::KwBy | T::Arrow
        | T::PipePipe | T::AmpAmp | T::Implies | T::Iff
        | T::Plus | T::Minus | T::Star | T::Slash | T::Percent
        | T::EqEq | T::BangEq | T::Lt | T::LtEq | T::GtEq
        | T::DotDot | T::DotDotEq | T::Pipe | T::Caret | T::Amp | T::Shl | T::Shr => AsiClass::BinaryContinuation,
        T::LowerIdent | T::UpperIdent | T::Underscore | T::KwIn | T::IntLit | T::DecLit
        | T::FloatLit | T::UnitLit | T::StringLit | T::StringEnd | T::KwTrue | T::KwFalse
        | T::KwBreak | T::KwContinue | T::KwDecide | T::Question | T::Gt => AsiClass::CanEndStmt,
        _ => AsiClass::LinePrefix,
    }
}

const fn is_non_doc_trivia(kind: TokenKind) -> bool {
    matches!(kind, TokenKind::Whitespace | TokenKind::Newline | TokenKind::LineComment)
}

const fn is_literal_kind(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::IntLit | TokenKind::DecLit | TokenKind::FloatLit | TokenKind::UnitLit
        | TokenKind::StringLit | TokenKind::KwTrue | TokenKind::KwFalse
    )
}

// ── ASI Stream & Parser State Types ──────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputToken { Real(Token), VirtualSemi { offset: u32 } }

impl InputToken {
    const fn is_trivia(self) -> bool { matches!(self, Self::Real(tok) if tok.kind.is_trivia()) }
    const fn span(self) -> DebugSpan {
        match self {
            Self::Real(tok) => DebugSpan { start: tok.start, end: tok.end() },
            Self::VirtualSemi { offset } => DebugSpan { start: offset, end: offset },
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
                span: DebugSpan { start: tok.start, end: tok.end() },
            }),
        }
        out.push(InputToken::Real(tok));
    }
    (out, diags)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExprMode { allow_struct_lit: bool, allow_block_expr: bool }
impl ExprMode {
    const FULL: Self = Self { allow_struct_lit: true, allow_block_expr: true };
    const NO_STRUCT: Self = Self { allow_struct_lit: false, allow_block_expr: false };
}

#[derive(Debug, Clone, Copy)]
struct Marker { pos: usize }
#[derive(Debug, Clone, Copy)]
struct CompletedMarker;

#[derive(Debug, Clone, Copy)]
struct ExprOutcome { marker: CompletedMarker, can_precede_struct_lit: bool }
impl ExprOutcome {
    const fn plain(marker: CompletedMarker) -> Self { Self { marker, can_precede_struct_lit: false } }
    const fn struct_head(marker: CompletedMarker) -> Self { Self { marker, can_precede_struct_lit: true } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lookahead { Token(TokenKind), VirtualSemi }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BraceSep { Any, OptComma, CommaBreak, CommaError }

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
            src, tokens, pos: 0, pending_split: None,
            events: Vec::with_capacity(tokens.len().saturating_mul(2)),
            diagnostics: Vec::new(), loop_depth: 0, depth: 0,
        }
    }

    // ── Cursor, Lookahead, Trivia, Docs, Events & Recovery ───────────────────

    fn cursor_state(&self) -> (usize, Option<(TokenKind, u32)>) { (self.pos, self.pending_split) }
    fn next_non_trivia_index(&self, mut idx: usize) -> usize {
        while idx < self.tokens.len() && self.tokens[idx].is_trivia() { idx += 1; }
        idx
    }
    fn current(&self) -> Lookahead {
        if let Some((kind, _)) = self.pending_split { return Lookahead::Token(kind); }
        match self.tokens.get(self.next_non_trivia_index(self.pos)).copied() {
            Some(InputToken::Real(tok)) => Lookahead::Token(tok.kind),
            Some(InputToken::VirtualSemi { .. }) => Lookahead::VirtualSemi,
            None => Lookahead::Token(TokenKind::Eof),
        }
    }
    fn nth(&self, mut n: usize) -> Lookahead {
        if let Some((kind, _)) = self.pending_split {
            if n == 0 { return Lookahead::Token(kind); }
            n -= 1;
        }
        let mut idx = self.pos;
        loop {
            idx = self.next_non_trivia_index(idx);
            let Some(item) = self.tokens.get(idx).copied() else { return Lookahead::Token(TokenKind::Eof); };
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
        if let Some(item) = self.tokens.get(self.next_non_trivia_index(self.pos)) {
            item.span()
        } else {
            let end = u32::try_from(self.src.len()).unwrap_or(u32::MAX);
            DebugSpan { start: end, end }
        }
    }
    fn at(&self, kind: TokenKind) -> bool { self.current() == Lookahead::Token(kind) }
    fn at_vs(&self) -> bool { self.current() == Lookahead::VirtualSemi }
    fn at_eof(&self) -> bool { self.current() == Lookahead::Token(TokenKind::Eof) }
    fn at_lower_ident_like(&self) -> bool { matches!(self.current(), Lookahead::Token(k) if k.is_lower_ident_like()) }
    fn at_gt_closing(&self) -> bool {
        matches!(self.current(), Lookahead::Token(TokenKind::Gt | TokenKind::Shr | TokenKind::ShrEq | TokenKind::GtEq))
    }
    fn push_token(&mut self, kind: SyntaxKind, text_len: u32) { self.events.push(ParseEvent::Token { kind, text_len }); }
    fn emit_input_token(&mut self, item: InputToken) {
        match item {
            InputToken::Real(tok) => self.push_token(token_to_syntax_kind(tok.kind), tok.len),
            InputToken::VirtualSemi { .. } => self.push_token(SyntaxKind::VirtualSemi, 0),
        }
    }
    fn eat_trivia_where(&mut self, pred: fn(TokenKind) -> bool) {
        if self.pending_split.is_some() { return; }
        while let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied() {
            if !pred(tok.kind) { break; }
            self.push_token(token_to_syntax_kind(tok.kind), tok.len);
            self.pos += 1;
        }
    }
    fn eat_trivia(&mut self) { self.eat_trivia_where(TokenKind::is_trivia); }
    fn eat_non_doc_trivia(&mut self) { self.eat_trivia_where(is_non_doc_trivia); }
    fn at_doc(&self, target: TokenKind) -> bool {
        if self.pending_split.is_some() { return false; }
        let mut idx = self.pos;
        while let Some(InputToken::Real(tok)) = self.tokens.get(idx).copied() {
            if is_non_doc_trivia(tok.kind) { idx += 1; } else { return tok.kind == target; }
        }
        false
    }
    fn eat_docs(&mut self, target: TokenKind) {
        while self.at_doc(target) {
            self.eat_non_doc_trivia();
            if let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied() && tok.kind == target {
                self.push_token(token_to_syntax_kind(target), tok.len);
                self.pos += 1;
                continue;
            }
            break;
        }
    }
    fn start(&mut self) -> Marker { self.eat_trivia(); self.start_raw() }
    fn start_with_docs(&mut self) -> Marker {
        self.eat_non_doc_trivia();
        let m = self.start_raw();
        self.eat_docs(TokenKind::OuterDocComment);
        m
    }
    fn start_raw(&mut self) -> Marker {
        let pos = self.events.len();
        self.events.push(ParseEvent::StartNode { kind: SyntaxKind::Tombstone, forward_parent: None });
        Marker { pos }
    }
    fn checkpoint(&mut self) -> usize { self.eat_trivia(); self.events.len() }
    fn start_at(&mut self, checkpoint: usize) -> Marker {
        let pos = self.events.len();
        self.events.push(ParseEvent::StartNode { kind: SyntaxKind::Tombstone, forward_parent: None });
        let mut cur = checkpoint;
        while let Some(ParseEvent::StartNode { forward_parent: Some(delta), .. }) = self.events.get(cur) {
            let next = cur.saturating_add(*delta as usize);
            if next <= cur || next >= self.events.len() { break; }
            cur = next;
        }
        if let Some(ParseEvent::StartNode { forward_parent, .. }) = self.events.get_mut(cur) {
            *forward_parent = u32::try_from(pos - cur).ok();
        }
        Marker { pos }
    }
    fn complete(&mut self, m: Marker, kind: SyntaxKind) -> CompletedMarker {
        if let Some(ParseEvent::StartNode { kind: slot, .. }) = self.events.get_mut(m.pos) { *slot = kind; }
        self.events.push(ParseEvent::FinishNode);
        CompletedMarker
    }
    fn abandon(&mut self, m: Marker) {
        if m.pos == self.events.len().saturating_sub(1) {
            self.events.pop();
        } else if let Some(ParseEvent::StartNode { kind, .. }) = self.events.get_mut(m.pos) {
            *kind = SyntaxKind::Tombstone;
        }
    }
    fn bump(&mut self) {
        if let Some((kind, len)) = self.pending_split.take() {
            self.push_token(token_to_syntax_kind(kind), len);
            return;
        }
        self.eat_trivia();
        if let Some(item) = self.tokens.get(self.pos).copied() {
            if matches!(item, InputToken::Real(tok) if tok.kind == TokenKind::Eof) { return; }
            self.emit_input_token(item);
            self.pos += 1;
        }
    }
    fn bump_node(&mut self, kind: SyntaxKind) -> CompletedMarker {
        let m = self.start();
        self.bump();
        self.complete(m, kind)
    }
    fn eat(&mut self, kind: TokenKind) -> bool { if self.at(kind) { self.bump(); true } else { false } }
    fn expect(&mut self, kind: TokenKind, msg: &str) -> bool { if self.eat(kind) { true } else { self.error(None, msg); false } }
    fn expect_lower_ident_like(&mut self, msg: &str) -> bool {
        if self.at_lower_ident_like() { self.bump(); true } else { self.error(None, msg); false }
    }
    fn eat_virtual_semis(&mut self) { while self.at_vs() { self.bump(); } }

    fn expect_gt_closing(&mut self) -> bool {
        if let Some((split_kind, split_len)) = self.pending_split {
            match split_kind {
                TokenKind::Gt => { self.pending_split = None; self.push_token(SyntaxKind::Gt, split_len); return true; }
                TokenKind::GtEq if split_len >= 2 => {
                    self.pending_split = Some((TokenKind::Eq, split_len - 1));
                    self.push_token(SyntaxKind::Gt, 1);
                    return true;
                }
                _ => {}
            }
        }
        let rem_kind = match self.current() {
            Lookahead::Token(TokenKind::Gt) => { self.bump(); return true; }
            Lookahead::Token(TokenKind::Shr) => TokenKind::Gt,
            Lookahead::Token(TokenKind::ShrEq) => TokenKind::GtEq,
            Lookahead::Token(TokenKind::GtEq) => TokenKind::Eq,
            _ => { self.error(None, "expected `>` to close generic list"); return false; }
        };
        self.eat_trivia();
        if let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied() {
            let rem = tok.len.saturating_sub(1);
            self.push_token(SyntaxKind::Gt, tok.len.min(1));
            self.pos += 1;
            if rem > 0 { self.pending_split = Some((rem_kind, rem)); }
            true
        } else {
            false
        }
    }

    fn error(&mut self, code: Option<DiagCode>, message: impl Into<String>) {
        let span = self.current_span();
        let msg = message.into();
        self.diagnostics.push(ParseDiagnostic { code, severity: DiagSeverity::Error, message: msg.clone(), span });
        self.events.push(ParseEvent::Error { msg });
    }
    fn error_wildcard_import(&mut self) {
        self.error(Some(DiagCode::ESynWildcardImport), "wildcard imports (`*`) are forbidden in Gift Core v1.0");
        self.bump();
    }
    fn bump_error_token(&mut self, msg: &str) {
        if self.at_eof() { return; }
        let m = self.start();
        self.error(None, msg);
        self.bump();
        self.complete(m, SyntaxKind::Error);
    }
    fn recover_until(&mut self, is_sync: fn(&Self) -> bool) {
        if self.at_eof() || is_sync(self) { return; }
        let m = self.start();
        while !self.at_eof() && !is_sync(self) {
            let before = self.cursor_state();
            self.bump();
            if self.cursor_state() == before { break; }
        }
        self.complete(m, SyntaxKind::Error);
    }
    fn is_top_item_sync(&self) -> bool {
        use TokenKind as T;
        matches!(self.current(), Lookahead::VirtualSemi | Lookahead::Token(
            T::Eof | T::RBrace | T::KwBind | T::KwType | T::KwFn | T::KwPort
            | T::KwUnit | T::KwAlways | T::KwKeep | T::KwNever | T::KwCheck
        ))
    }
    fn is_block_item_sync(&self) -> bool {
        use TokenKind as T;
        matches!(self.current(), Lookahead::VirtualSemi | Lookahead::Token(
            T::Eof | T::RBrace | T::KwBind | T::KwFn | T::KwAlways | T::KwKeep
            | T::KwNever | T::KwCheck | T::KwWhen | T::KwMatch | T::KwFor
            | T::KwWithin | T::KwBreak | T::KwContinue
        ))
    }
    fn enter_recursion(&mut self) -> bool {
        if self.depth >= MAX_RECURSION_DEPTH { self.error(None, "maximum syntax nesting depth exceeded"); return false; }
        self.depth += 1;
        true
    }
    fn leave_recursion(&mut self) { self.depth = self.depth.saturating_sub(1); }
    fn with_loop_depth(&mut self, depth: usize, f: impl FnOnce(&mut Self)) {
        let saved = self.loop_depth;
        self.loop_depth = depth;
        f(self);
        self.loop_depth = saved;
    }

    // ── Shared Delimited-List, Brace-Block, Clause & Path Helpers ────────────

    fn parse_sep_list(&mut self, done: impl Fn(&Self) -> bool, err_msg: &str, mut elem: impl FnMut(&mut Self)) -> (usize, bool) {
        let (mut count, mut saw_comma) = (0usize, false);
        while !done(self) && !self.at_eof() {
            let before = self.cursor_state();
            elem(self);
            count += 1;
            if self.eat(TokenKind::Comma) { saw_comma = true; } else { break; }
            if self.cursor_state() == before { self.bump_error_token(err_msg); }
        }
        (count, saw_comma)
    }
    fn parse_delim_comma_list(&mut self, delim: (TokenKind, TokenKind), node: SyntaxKind, label: &str, elem: impl FnMut(&mut Self)) -> CompletedMarker {
        let m = self.start();
        if !self.eat(delim.0) { self.error(None, format!("expected opening delimiter for {label}")); }
        self.parse_sep_list(|p| p.at(delim.1), label, elem);
        if !self.eat(delim.1) { self.error(None, format!("expected closing delimiter for {label}")); }
        self.complete(m, node)
    }
    fn parse_angle_list(&mut self, node: SyntaxKind, err_msg: &str, elem: impl FnMut(&mut Self)) {
        let m = self.start();
        self.expect(TokenKind::Lt, "expected `<`");
        self.parse_sep_list(Self::at_gt_closing, err_msg, elem);
        self.expect_gt_closing();
        self.complete(m, node);
    }
    fn parse_brace_list(&mut self, sep: BraceSep, label: &str, mut item: impl FnMut(&mut Self)) {
        if !self.eat(TokenKind::LBrace) { self.error(None, format!("expected `{{` for {label}")); }
        while !self.at(TokenKind::RBrace) && !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at(TokenKind::RBrace) || self.at_eof() { break; }
            item(self);
            match sep {
                BraceSep::Any => self.eat_virtual_semis(),
                BraceSep::OptComma => { let _ = self.eat(TokenKind::Comma); self.eat_virtual_semis(); }
                BraceSep::CommaBreak => if !self.eat(TokenKind::Comma) {
                    self.eat_virtual_semis();
                    if !self.at(TokenKind::RBrace) { break; }
                },
                BraceSep::CommaError => if !self.eat(TokenKind::Comma) {
                    self.eat_virtual_semis();
                    if !self.at(TokenKind::RBrace) && !self.at_eof() {
                        self.error(None, format!("expected `,` or `}}` in {label}"));
                    }
                },
            }
            if self.cursor_state() == before { self.bump_error_token(label); }
        }
        if !self.eat(TokenKind::RBrace) { self.error(None, format!("expected `}}` to close {label}")); }
    }
    fn parse_by_clause(&mut self, node: SyntaxKind, mut item: impl FnMut(&mut Self)) {
        let m = self.start();
        self.expect(TokenKind::KwBy, "expected `by`");
        item(self);
        while self.eat(TokenKind::Comma) {
            let before = self.cursor_state();
            item(self);
            if self.cursor_state() == before { break; }
        }
        self.complete(m, node);
    }
    fn eat_dot_upper_chain(&mut self) {
        while self.at(TokenKind::Dot) && self.nth(1) == Lookahead::Token(TokenKind::UpperIdent) {
            self.bump();
            self.bump();
        }
    }
    fn parse_ctor_pat_tail_opt(&mut self) {
        if matches!(self.current(), Lookahead::Token(TokenKind::LParen | TokenKind::LBrace)) {
            self.parse_ctor_pat_tail();
        }
    }
    fn parse_type_annot_opt(&mut self) { if self.eat(TokenKind::Colon) { self.parse_type_expr(); } }
    fn parse_bind_rhs(&mut self, eq_msg: &str) {
        self.parse_type_annot_opt();
        self.expect(TokenKind::Eq, eq_msg);
        self.parse_expr(ExprMode::FULL);
    }
    fn parse_required_expr(&mut self, mode: ExprMode, msg: &str) {
        if self.parse_expr(mode).is_none() { self.error(None, msg); }
    }

    // ── 1. Compilation Unit & Top-Level Items ────────────────────────────────

    fn parse_source_file(&mut self) {
        let m = self.start_raw();
        self.eat_docs(TokenKind::InnerDocComment);
        while !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at_eof() { break; }
            self.parse_top_item();
            self.eat_virtual_semis();
            if self.cursor_state() == before { self.bump_error_token("unexpected token at top level"); }
        }
        if let Some((kind, len)) = self.pending_split.take() {
            self.push_token(token_to_syntax_kind(kind), len);
        }
        while self.pos < self.tokens.len() {
            self.emit_input_token(self.tokens[self.pos]);
            self.pos += 1;
        }
        self.complete(m, SyntaxKind::SourceFile);
    }

    fn parse_top_item(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::KwBind) => self.parse_top_bind_decl(),
            Lookahead::Token(TokenKind::KwType) => self.parse_type_decl(),
            Lookahead::Token(TokenKind::KwFn) => self.parse_fn_decl(),
            Lookahead::Token(TokenKind::KwPort) => self.parse_port_decl(),
            Lookahead::Token(TokenKind::KwUnit) => self.parse_unit_decl(),
            Lookahead::Token(TokenKind::KwCheck) => self.parse_check_decl(),
            Lookahead::Token(TokenKind::KwAlways) => self.parse_contract_decl(SyntaxKind::AlwaysDecl),
            Lookahead::Token(TokenKind::KwKeep) => self.parse_contract_decl(SyntaxKind::KeepDecl),
            Lookahead::Token(TokenKind::KwNever) => self.parse_contract_decl(SyntaxKind::NeverDecl),
            _ => {
                let m = self.start_with_docs();
                self.error(None, "expected top-level declaration (`bind`, `type`, `fn`, `port`, `unit`, `always`, `keep`, `never`, or `check`)");
                self.bump();
                self.recover_until(Self::is_top_item_sync);
                self.complete(m, SyntaxKind::Error);
            }
        }
    }

    // ── 2. Left-Factored TopBindDecl (Imports & Top-Level Bindings) ──────────

    fn parse_top_bind_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwBind, "expected `bind`");
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => { self.bump(); self.parse_top_bind_ident_tail(); }
            Lookahead::Token(TokenKind::UpperIdent) => {
                self.bump();
                self.eat_dot_upper_chain();
                self.parse_ctor_pat_tail_opt();
                self.parse_bind_rhs("expected `=` in top-level pattern `bind`");
            }
            Lookahead::Token(k) if k == TokenKind::Underscore || is_literal_kind(k) => {
                self.bump();
                self.parse_bind_rhs("expected `=` in `bind` declaration");
            }
            Lookahead::Token(TokenKind::LParen) => {
                self.parse_paren_pattern();
                self.parse_bind_rhs("expected `=` in `bind` declaration");
            }
            _ => {
                self.error(None, "expected identifier, pattern, or import path after `bind`");
                self.recover_until(Self::is_top_item_sync);
            }
        }
        self.complete(m, SyntaxKind::TopBindDecl);
    }

    fn parse_top_bind_ident_tail(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::Colon) => self.parse_bind_rhs("expected `=` after type annotation in `bind`"),
            Lookahead::Token(TokenKind::Eq) => { self.bump(); self.parse_expr(ExprMode::FULL); }
            Lookahead::Token(TokenKind::Dot) => { self.bump(); self.parse_top_bind_path_tail(); }
            _ => self.error(None, "expected `:`, `=`, or `.` after identifier in top-level `bind`"),
        }
    }

    fn parse_top_bind_path_tail(&mut self) {
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                self.bump();
                if self.eat(TokenKind::Dot) {
                    self.parse_top_bind_path_tail();
                } else if self.eat(TokenKind::Colon) {
                    self.expect_lower_ident_like("expected lowercase alias after `:`");
                }
            }
            Lookahead::Token(TokenKind::UpperIdent) => { self.bump(); self.parse_top_bind_path_upper_tail(); }
            Lookahead::Token(TokenKind::LBrace) => {
                let m = self.start();
                self.parse_brace_list(BraceSep::CommaError, "import list", Self::parse_import_item);
                self.complete(m, SyntaxKind::ImportList);
            }
            Lookahead::Token(TokenKind::Star) => self.error_wildcard_import(),
            _ => self.error(None, "expected module/item name or `{ ... }` after `.` in `bind`"),
        }
    }

    fn parse_top_bind_path_upper_tail(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::Dot) => {
                while self.eat(TokenKind::Dot) {
                    if self.at(TokenKind::Star) { self.error_wildcard_import(); return; }
                    self.expect(TokenKind::UpperIdent, "expected uppercase variant or type name");
                }
                self.parse_ctor_pat_tail_opt();
                self.parse_type_annot_opt();
                if self.eat(TokenKind::Eq) { self.parse_expr(ExprMode::FULL); }
            }
            Lookahead::Token(TokenKind::LParen | TokenKind::LBrace) => {
                self.parse_ctor_pat_tail();
                self.parse_bind_rhs("expected `=` after constructor pattern in `bind`");
            }
            Lookahead::Token(TokenKind::Eq) => { self.bump(); self.parse_expr(ExprMode::FULL); }
            Lookahead::Token(TokenKind::Colon) => {
                self.bump();
                self.parse_type_expr();
                if self.eat(TokenKind::Eq) { self.parse_expr(ExprMode::FULL); }
            }
            _ => {}
        }
    }

    fn parse_import_item(&mut self) {
        let m = self.start();
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                self.bump();
                if self.eat(TokenKind::Colon) { self.expect_lower_ident_like("expected lowercase alias after `:`"); }
            }
            Lookahead::Token(TokenKind::UpperIdent) => {
                self.bump();
                if self.eat(TokenKind::Colon) { self.expect(TokenKind::UpperIdent, "expected uppercase alias after `:`"); }
            }
            Lookahead::Token(TokenKind::Star) => self.error_wildcard_import(),
            _ => {
                self.error(None, "expected import item identifier");
                if !self.at(TokenKind::Comma) && !self.at(TokenKind::RBrace) { self.bump(); }
            }
        }
        self.complete(m, SyntaxKind::ImportItem);
    }

    // ── 3. TypeDecl, RecordBody, SumBody, WireTag, DeriveClause ──────────────

    fn parse_type_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwType, "expected `type`");
        self.expect(TokenKind::UpperIdent, "expected uppercase type name");
        if self.at(TokenKind::Lt) { self.parse_type_param_list(); }
        if self.eat(TokenKind::Eq) {
            self.parse_type_body();
        } else if self.at(TokenKind::LBrace) {
            self.parse_record_body();
        } else {
            self.error(None, "expected `=` or `{` in `type` declaration");
        }
        if self.at(TokenKind::KwBy) { self.parse_by_clause(SyntaxKind::DeriveClause, Self::parse_derive_item); }
        self.complete(m, SyntaxKind::TypeDecl);
    }

    fn parse_type_param_list(&mut self) {
        self.parse_angle_list(SyntaxKind::TypeParamList, "unexpected token in type parameter list", Self::parse_type_param);
    }

    fn parse_type_param(&mut self) {
        let m = self.start();
        self.expect(TokenKind::UpperIdent, "expected uppercase type parameter name");
        if self.eat(TokenKind::Colon) {
            self.parse_type_expr();
        } else if self.eat(TokenKind::KwBy) {
            self.parse_type_path();
            while self.eat(TokenKind::Plus) { self.parse_type_path(); }
        }
        if self.eat(TokenKind::Eq) { self.parse_type_arg(); }
        self.complete(m, SyntaxKind::TypeParam);
    }

    fn parse_type_body(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::Pipe) => {
                let m = self.start();
                while self.eat(TokenKind::Pipe) {
                    let before = self.cursor_state();
                    self.parse_variant_item();
                    if self.cursor_state() == before { break; }
                }
                self.complete(m, SyntaxKind::SumBody);
            }
            Lookahead::Token(TokenKind::LBrace) => {
                let m = self.start();
                self.parse_brace_list(BraceSep::Any, "sum type body", |p| {
                    if p.eat(TokenKind::Pipe) { p.parse_variant_item(); }
                    else { p.error(None, "expected `|` before sum type variant"); p.bump(); }
                });
                self.complete(m, SyntaxKind::SumBody);
            }
            _ => self.parse_type_expr(),
        }
    }

    fn parse_record_body(&mut self) {
        let m = self.start();
        self.parse_brace_list(BraceSep::OptComma, "record body", Self::parse_field_or_tombstone);
        self.complete(m, SyntaxKind::RecordBody);
    }

    fn parse_field_or_tombstone(&mut self) {
        let m = self.start_with_docs();
        if self.at(TokenKind::Hash) {
            self.parse_wire_tag();
            if self.eat(TokenKind::Colon) {
                self.expect(TokenKind::Underscore, "expected `_` for field tombstone");
                self.complete(m, SyntaxKind::FieldTombstone);
                return;
            }
        }
        self.expect_lower_ident_like("expected field name");
        self.expect(TokenKind::Colon, "expected `:` after field name");
        self.parse_type_expr();
        if self.eat(TokenKind::Eq) { self.parse_expr(ExprMode::FULL); }
        self.complete(m, SyntaxKind::FieldDecl);
    }

    fn parse_variant_item(&mut self) {
        let m = self.start_with_docs();
        if self.at(TokenKind::Hash) {
            self.parse_wire_tag();
            if self.at(TokenKind::Colon) && self.nth(1) == Lookahead::Token(TokenKind::Underscore) {
                self.bump();
                self.bump();
                self.complete(m, SyntaxKind::VariantTombstone);
                return;
            }
            if self.eat(TokenKind::Underscore) { self.complete(m, SyntaxKind::VariantTombstone); return; }
        }
        self.expect(TokenKind::UpperIdent, "expected uppercase variant constructor name");
        if self.eat(TokenKind::LParen) {
            self.parse_sep_list(|p| p.at(TokenKind::RParen), "unexpected token in type list", Self::parse_type_expr);
            self.expect(TokenKind::RParen, "expected `)` after variant payload types");
        } else if self.at(TokenKind::LBrace) {
            self.parse_record_body();
        }
        self.complete(m, SyntaxKind::VariantDecl);
    }

    fn parse_wire_tag(&mut self) {
        let m = self.start();
        self.expect(TokenKind::Hash, "expected `#`");
        self.expect(TokenKind::IntLit, "expected integer wire tag after `#`");
        self.complete(m, SyntaxKind::WireTag);
    }

    fn parse_derive_item(&mut self) {
        let m = self.start();
        self.parse_type_path();
        if self.at(TokenKind::LParen) { self.parse_arg_list(); }
        self.complete(m, SyntaxKind::DeriveItem);
    }

    fn parse_type_path(&mut self) {
        let m = self.start();
        while self.at_lower_ident_like() && self.nth(1) == Lookahead::Token(TokenKind::Dot) {
            self.bump();
            self.bump();
        }
        self.expect(TokenKind::UpperIdent, "expected uppercase type name");
        self.complete(m, SyntaxKind::TypePath);
    }

    // ── 4. FnDecl, PortDecl, UnitDecl, Contracts ─────────────────────────────

    fn parse_fn_sig(&mut self, fn_msg: &str, name_msg: &str) {
        self.expect(TokenKind::KwFn, fn_msg);
        self.expect_lower_ident_like(name_msg);
        if self.at(TokenKind::Lt) { self.parse_type_param_list(); }
        self.parse_delim_comma_list((TokenKind::LParen, TokenKind::RParen), SyntaxKind::ParamList, "parameter list", Self::parse_param);
        if self.eat(TokenKind::Arrow) { self.parse_type_expr(); }
        if self.at(TokenKind::KwBy) { self.parse_by_clause(SyntaxKind::EffectClause, Self::parse_type_path); }
    }

    fn parse_fn_decl(&mut self) {
        let m = self.start_with_docs();
        self.parse_fn_sig("expected `fn`", "expected function name");
        self.with_loop_depth(0, |p| {
            if p.at(TokenKind::LBrace) { p.parse_block(); }
            else if p.eat(TokenKind::Eq) { p.parse_expr(ExprMode::FULL); }
            else { p.error(None, "expected `{ ... }` or `= expr` for function body"); }
        });
        self.complete(m, SyntaxKind::FnDecl);
    }

    fn parse_param(&mut self) {
        let m = self.start();
        self.expect_lower_ident_like("expected parameter name");
        self.expect(TokenKind::Colon, "expected `:` after parameter name");
        self.parse_type_expr();
        if self.eat(TokenKind::Eq) { self.parse_expr(ExprMode::FULL); }
        self.complete(m, SyntaxKind::Param);
    }

    fn parse_port_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwPort, "expected `port`");
        self.expect(TokenKind::UpperIdent, "expected uppercase port name");
        if self.at(TokenKind::Lt) { self.parse_type_param_list(); }
        self.parse_brace_list(BraceSep::Any, "port body", |p| {
            let pm = p.start_with_docs();
            p.parse_fn_sig("expected `fn` in port member declaration", "expected port method name");
            p.complete(pm, SyntaxKind::PortMember);
        });
        self.complete(m, SyntaxKind::PortDecl);
    }

    fn parse_unit_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwUnit, "expected `unit`");
        self.expect(TokenKind::UpperIdent, "expected uppercase unit name");
        if self.eat(TokenKind::Eq) { self.parse_type_expr(); }
        if self.at(TokenKind::KwBy) { self.parse_by_clause(SyntaxKind::DeriveClause, Self::parse_derive_item); }
        self.complete(m, SyntaxKind::UnitDecl);
    }

    fn parse_contract_decl(&mut self, node_kind: SyntaxKind) {
        let m = self.start_with_docs();
        self.bump();
        if self.at_lower_ident_like() { self.bump(); }
        self.expect(TokenKind::Colon, "expected `:` in contract declaration");
        self.parse_expr(ExprMode::FULL);
        self.complete(m, node_kind);
    }

    fn parse_check_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwCheck, "expected `check`");
        if self.at_lower_ident_like() { self.bump(); }
        if self.at(TokenKind::LBrace) { self.parse_block(); }
        else if self.eat(TokenKind::Colon) { self.parse_expr(ExprMode::FULL); }
        else { self.error(None, "expected `{ ... }` or `: expr` in `check` declaration"); }
        self.complete(m, SyntaxKind::CheckDecl);
    }

    // ── 5. Blocks & Statements ───────────────────────────────────────────────

    fn parse_block(&mut self) -> CompletedMarker {
        let m = self.start();
        if !self.enter_recursion() { return self.complete(m, SyntaxKind::Block); }
        self.parse_brace_list(BraceSep::Any, "block", Self::parse_block_item);
        self.leave_recursion();
        self.complete(m, SyntaxKind::Block)
    }

    fn parse_block_item(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::KwBind) => {
                let m = self.start();
                self.expect(TokenKind::KwBind, "expected `bind`");
                self.parse_pattern();
                self.parse_bind_rhs("expected `=` in `bind` statement");
                self.complete(m, SyntaxKind::LocalBindStmt);
            }
            Lookahead::Token(TokenKind::KwFn) => self.parse_fn_decl(),
            Lookahead::Token(TokenKind::KwCheck) => self.parse_check_decl(),
            Lookahead::Token(TokenKind::KwAlways) => self.parse_contract_decl(SyntaxKind::AlwaysDecl),
            Lookahead::Token(TokenKind::KwKeep) => self.parse_contract_decl(SyntaxKind::KeepDecl),
            Lookahead::Token(TokenKind::KwNever) => self.parse_contract_decl(SyntaxKind::NeverDecl),
            _ => {
                let m = self.start();
                if self.parse_expr(ExprMode::FULL).is_some() {
                    self.complete(m, SyntaxKind::ExprStmt);
                } else {
                    self.abandon(m);
                    self.error(None, "expected statement or expression");
                    self.recover_until(Self::is_block_item_sync);
                }
            }
        }
    }

    // ── 6. Patterns (Left-Factored LL(1)) ────────────────────────────────────

    fn parse_pattern(&mut self) {
        if !self.enter_recursion() { return; }
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                let m = self.start();
                self.bump();
                if self.at(TokenKind::Dot) {
                    while self.eat(TokenKind::Dot) {
                        if self.at_lower_ident_like() { self.bump(); }
                        else if self.at(TokenKind::UpperIdent) { self.bump(); self.eat_dot_upper_chain(); break; }
                        else { self.error(None, "expected identifier after `.` in pattern path"); break; }
                    }
                    self.parse_ctor_pat_tail_opt();
                    self.complete(m, SyntaxKind::CtorPat);
                } else {
                    self.complete(m, SyntaxKind::IdentPat);
                }
            }
            Lookahead::Token(TokenKind::UpperIdent) => {
                let m = self.start();
                self.bump();
                self.eat_dot_upper_chain();
                self.parse_ctor_pat_tail_opt();
                self.complete(m, SyntaxKind::CtorPat);
            }
            Lookahead::Token(TokenKind::Underscore) => { self.bump_node(SyntaxKind::WildcardPat); }
            Lookahead::Token(k) if is_literal_kind(k) => { self.bump_node(SyntaxKind::LiteralPat); }
            Lookahead::Token(TokenKind::Minus)
                if matches!(self.nth(1), Lookahead::Token(TokenKind::IntLit | TokenKind::DecLit | TokenKind::FloatLit | TokenKind::UnitLit)) =>
            {
                let m = self.start();
                self.bump();
                self.bump();
                self.complete(m, SyntaxKind::LiteralPat);
            }
            Lookahead::Token(TokenKind::LParen) => self.parse_paren_pattern(),
            _ => {
                let m = self.start();
                self.error(None, "expected pattern");
                if !self.at_eof() && !matches!(self.current(), Lookahead::VirtualSemi | Lookahead::Token(
                    TokenKind::Eq | TokenKind::Arrow | TokenKind::Comma | TokenKind::RParen | TokenKind::RBrace | TokenKind::KwIn
                )) {
                    self.bump();
                }
                self.complete(m, SyntaxKind::Error);
            }
        }
        self.leave_recursion();
    }

    fn parse_paren_pattern(&mut self) {
        self.parse_delim_comma_list((TokenKind::LParen, TokenKind::RParen), SyntaxKind::TuplePat, "tuple pattern", Self::parse_pattern);
    }

    fn parse_ctor_pat_tail(&mut self) {
        if self.eat(TokenKind::LParen) {
            self.parse_sep_list(|p| p.at(TokenKind::RParen), "unexpected token in constructor pattern", Self::parse_pattern);
            self.expect(TokenKind::RParen, "expected `)` to close constructor pattern");
        } else if self.at(TokenKind::LBrace) {
            self.parse_brace_list(BraceSep::CommaBreak, "record pattern", |p| {
                let m = p.start();
                p.expect_lower_ident_like("expected field name in record pattern");
                if p.eat(TokenKind::Colon) { p.parse_pattern(); }
                p.complete(m, SyntaxKind::FieldPat);
            });
        }
    }

    // ── 7. Type Expressions (Strict LL(1) with `>>` Splitting) ───────────────

    fn parse_type_expr(&mut self) {
        if !self.enter_recursion() { return; }
        let cp = self.checkpoint();
        let mut allow_opt = true;
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() || k == TokenKind::UpperIdent => {
                let m = self.start();
                self.parse_type_path();
                if self.at(TokenKind::Lt) { self.parse_type_arg_list(); }
                self.complete(m, SyntaxKind::TypeExpr);
            }
            Lookahead::Token(TokenKind::LBracket) => {
                let m = self.start();
                self.bump();
                self.parse_type_expr();
                self.expect(TokenKind::RBracket, "expected `]` to close slice type");
                self.complete(m, SyntaxKind::SliceType);
            }
            Lookahead::Token(TokenKind::LParen) => {
                let m = self.start();
                self.bump();
                self.parse_sep_list(|p| p.at(TokenKind::RParen), "unexpected token in type list", Self::parse_type_expr);
                self.expect(TokenKind::RParen, "expected `)` in type expression");
                if self.eat(TokenKind::Arrow) {
                    if self.eat(TokenKind::LBrace) {
                        self.parse_sep_list(|p| p.at(TokenKind::RBrace), "unexpected token in effect type path list", Self::parse_type_path);
                        self.expect(TokenKind::RBrace, "expected `}` to close effect row");
                    }
                    self.parse_type_expr();
                    self.complete(m, SyntaxKind::FnType);
                    allow_opt = false;
                } else {
                    self.complete(m, SyntaxKind::TupleType);
                }
            }
            _ => {
                let m = self.start();
                self.error(None, "expected type expression");
                self.complete(m, SyntaxKind::Error);
                allow_opt = false;
            }
        }
        if allow_opt && self.eat(TokenKind::Question) {
            let opt = self.start_at(cp);
            self.complete(opt, SyntaxKind::OptionalType);
        }
        self.leave_recursion();
    }

    fn parse_type_arg_list(&mut self) {
        self.parse_angle_list(SyntaxKind::TypeArgList, "unexpected token in type argument list", Self::parse_type_arg);
    }

    fn parse_type_arg(&mut self) {
        if self.at(TokenKind::IntLit) { self.bump(); } else { self.parse_type_expr(); }
    }

    // ── 8. 18-Level Pratt Expression Parser + BreakNoBlock Disambiguation ────

    fn parse_expr(&mut self, mode: ExprMode) -> Option<CompletedMarker> {
        self.parse_expr_bp(0, mode).map(|o| o.marker)
    }

    fn parse_expr_bp(&mut self, min_bp: u8, mode: ExprMode) -> Option<ExprOutcome> {
        if !self.enter_recursion() { return None; }
        let cp = self.checkpoint();
        let Some(mut lhs) = self.parse_nud(mode) else { self.leave_recursion(); return None; };
        let mut last_non_assoc_bp: Option<u8> = None;

        loop {
            let before = self.cursor_state();
            let Lookahead::Token(op) = self.current() else { break; };

            if let Some(l_bp) = postfix_binding_power(op) {
                if l_bp < min_bp { break; }
                lhs = self.parse_postfix(cp, lhs);
                last_non_assoc_bp = None;
            } else if op == TokenKind::LBrace && mode.allow_struct_lit && lhs.can_precede_struct_lit {
                if 35 < min_bp { break; }
                lhs = self.parse_struct_expr_postfix(cp);
                last_non_assoc_bp = None;
            } else if op == TokenKind::Bang
                && matches!(self.nth(1), Lookahead::Token(TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace))
            {
                let m = self.start_at(cp);
                self.error(Some(DiagCode::ESynNoMacro), "macros (`ident!(...)`) are forbidden in Gift Core v1.0; use `by Path(...)` derives");
                self.bump();
                self.skip_balanced_group();
                lhs = ExprOutcome::plain(self.complete(m, SyntaxKind::Error));
            } else if let Some((l_bp, r_bp, assoc, node_kind)) = infix_spec(op) {
                if l_bp < min_bp { break; }
                if assoc == Assoc::NonAssoc && last_non_assoc_bp == Some(l_bp) {
                    if l_bp == 2 {
                        self.error(Some(DiagCode::ESynChainAssign), "chained assignment is forbidden in Gift Core v1.0");
                    } else {
                        self.error(None, "chained non-associative operator is forbidden; add parentheses");
                    }
                }
                let m = self.start_at(cp);
                self.bump();
                let rhs_min_bp = if assoc == Assoc::NonAssoc { r_bp.saturating_add(1) } else { r_bp };
                if self.parse_expr_bp(rhs_min_bp, mode).is_none() {
                    self.error(None, "expected expression after operator");
                }
                lhs = ExprOutcome::plain(self.complete(m, node_kind));
                last_non_assoc_bp = (assoc == Assoc::NonAssoc).then_some(l_bp);
            } else {
                break;
            }

            if self.cursor_state() == before { break; }
        }

        self.leave_recursion();
        Some(lhs)
    }

    fn parse_nud(&mut self, mode: ExprMode) -> Option<ExprOutcome> {
        let Lookahead::Token(kind) = self.current() else { return None; };
        match kind {
            TokenKind::PipePipe | TokenKind::Pipe => Some(ExprOutcome::plain(self.parse_lambda_expr(mode))),
            TokenKind::KwBreak => Some(ExprOutcome::plain(self.parse_loop_ctrl(TokenKind::KwBreak, SyntaxKind::BreakExpr, Some(mode)))),
            TokenKind::KwContinue => Some(ExprOutcome::plain(self.parse_loop_ctrl(TokenKind::KwContinue, SyntaxKind::ContinueExpr, None))),
            TokenKind::Minus | TokenKind::Bang | TokenKind::Tilde => {
                let r_bp = prefix_binding_power(kind).unwrap_or(33);
                let m = self.start();
                self.bump();
                if self.parse_expr_bp(r_bp, mode).is_none() { self.error(None, "expected expression after unary operator"); }
                Some(ExprOutcome::plain(self.complete(m, SyntaxKind::UnaryExpr)))
            }
            k if is_literal_kind(k) => Some(ExprOutcome::plain(self.bump_node(SyntaxKind::LiteralExpr))),
            TokenKind::StringStart => Some(ExprOutcome::plain(self.parse_interpolated_string())),
            k if k.is_lower_ident_like() => Some(ExprOutcome::plain(self.bump_node(SyntaxKind::PathExpr))),
            TokenKind::UpperIdent => Some(ExprOutcome::struct_head(self.bump_node(SyntaxKind::PathExpr))),
            TokenKind::LBrace => mode.allow_block_expr.then(|| ExprOutcome::plain(self.parse_block())),
            TokenKind::KwWhen => Some(ExprOutcome::plain(self.parse_when_expr())),
            TokenKind::KwMatch => Some(ExprOutcome::plain(self.parse_match_expr())),
            TokenKind::KwFor => Some(ExprOutcome::plain(self.parse_for_expr())),
            TokenKind::KwWithin => {
                let m = self.start();
                self.bump();
                self.parse_required_expr(ExprMode::NO_STRUCT, "expected budget expression after `within`");
                self.parse_block();
                Some(ExprOutcome::plain(self.complete(m, SyntaxKind::WithinExpr)))
            }
            TokenKind::KwDecide => {
                let m = self.start();
                self.bump();
                let _ = self.eat(TokenKind::StringLit);
                Some(ExprOutcome::plain(self.complete(m, SyntaxKind::DecideExpr)))
            }
            TokenKind::LParen => Some(ExprOutcome::plain(self.parse_paren_or_tuple_expr())),
            TokenKind::LBracket => Some(ExprOutcome::plain(self.parse_delim_comma_list(
                (TokenKind::LBracket, TokenKind::RBracket),
                SyntaxKind::ArrayExpr,
                "array literal",
                |p| p.parse_required_expr(ExprMode::FULL, "expected expression in array literal"),
            ))),
            _ => None,
        }
    }

    fn parse_interpolated_string(&mut self) -> CompletedMarker {
        let m = self.start();
        self.bump();
        loop {
            let before = self.cursor_state();
            self.parse_required_expr(ExprMode::FULL, "expected expression inside string interpolation");
            if self.eat(TokenKind::StringMid) {
                if self.cursor_state() == before { break; }
                continue;
            }
            if self.eat(TokenKind::StringEnd) { break; }
            self.error(None, "unterminated string interpolation");
            break;
        }
        self.complete(m, SyntaxKind::LiteralExpr)
    }

    fn parse_postfix(&mut self, cp: usize, lhs: ExprOutcome) -> ExprOutcome {
        let m = self.start_at(cp);
        match self.current() {
            Lookahead::Token(TokenKind::Dot) => {
                self.bump();
                match self.current() {
                    Lookahead::Token(TokenKind::Lt) => {
                        self.parse_type_arg_list();
                        ExprOutcome { marker: self.complete(m, SyntaxKind::TypeAppExpr), can_precede_struct_lit: lhs.can_precede_struct_lit }
                    }
                    Lookahead::Token(TokenKind::UpperIdent) => { self.bump(); ExprOutcome::struct_head(self.complete(m, SyntaxKind::FieldExpr)) }
                    Lookahead::Token(k) if k.is_lower_ident_like() || k == TokenKind::IntLit => {
                        self.bump();
                        ExprOutcome::plain(self.complete(m, SyntaxKind::FieldExpr))
                    }
                    _ => {
                        self.error(None, "expected field name, variant name, tuple index, or `<TypeArgs>` after `.`");
                        ExprOutcome::plain(self.complete(m, SyntaxKind::FieldExpr))
                    }
                }
            }
            Lookahead::Token(TokenKind::LParen) => { self.parse_arg_list(); ExprOutcome::plain(self.complete(m, SyntaxKind::CallExpr)) }
            Lookahead::Token(TokenKind::LBracket) => {
                self.bump();
                self.parse_required_expr(ExprMode::FULL, "expected index expression");
                self.expect(TokenKind::RBracket, "expected `]` to close index expression");
                ExprOutcome::plain(self.complete(m, SyntaxKind::IndexExpr))
            }
            Lookahead::Token(TokenKind::Question) => { self.bump(); ExprOutcome::plain(self.complete(m, SyntaxKind::TryExpr)) }
            _ => { self.abandon(m); lhs }
        }
    }

    fn parse_struct_expr_postfix(&mut self, cp: usize) -> ExprOutcome {
        let m = self.start_at(cp);
        self.parse_brace_list(BraceSep::CommaBreak, "record literal", |p| {
            let fm = p.start();
            p.expect_lower_ident_like("expected field name in record literal");
            if p.eat(TokenKind::Colon) { p.parse_required_expr(ExprMode::FULL, "expected field value expression"); }
            p.complete(fm, SyntaxKind::StructFieldInit);
        });
        ExprOutcome::plain(self.complete(m, SyntaxKind::StructExpr))
    }

    fn parse_arg_list(&mut self) {
        self.parse_delim_comma_list((TokenKind::LParen, TokenKind::RParen), SyntaxKind::ArgList, "argument list", |p| {
            let am = p.start();
            if p.at_lower_ident_like() && p.nth(1) == Lookahead::Token(TokenKind::Colon) {
                p.bump();
                p.bump();
                p.parse_required_expr(ExprMode::FULL, "expected expression after `:` in named argument");
            } else {
                p.parse_required_expr(ExprMode::FULL, "expected argument expression");
            }
            p.complete(am, SyntaxKind::Arg);
        });
    }

    fn parse_lambda_expr(&mut self, mode: ExprMode) -> CompletedMarker {
        let m = self.start();
        if !self.eat(TokenKind::PipePipe) {
            self.expect(TokenKind::Pipe, "expected `|` to start lambda parameter list");
            let pm = self.start();
            self.parse_sep_list(|p| p.at(TokenKind::Pipe), "unexpected token in lambda parameter list", |p| {
                let lm = p.start();
                p.expect_lower_ident_like("expected lambda parameter name");
                p.parse_type_annot_opt();
                p.complete(lm, SyntaxKind::LambdaParam);
            });
            self.complete(pm, SyntaxKind::LambdaParamList);
            self.expect(TokenKind::Pipe, "expected `|` to close lambda parameter list");
        }
        self.with_loop_depth(0, |p| {
            if p.parse_expr_bp(1, mode).is_none() { p.error(None, "expected lambda body expression"); }
        });
        self.complete(m, SyntaxKind::LambdaExpr)
    }

    fn parse_when_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::KwWhen, "expected `when`");
        self.parse_required_expr(ExprMode::NO_STRUCT, "expected condition expression after `when`");
        self.parse_block();
        if self.at(TokenKind::KwElse) {
            let em = self.start();
            self.bump();
            if self.at(TokenKind::KwWhen) { self.parse_when_expr(); } else { self.parse_block(); }
            self.complete(em, SyntaxKind::ElseClause);
        }
        self.complete(m, SyntaxKind::WhenExpr)
    }

    fn parse_match_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::KwMatch, "expected `match`");
        self.parse_required_expr(ExprMode::NO_STRUCT, "expected scrutinee expression after `match`");
        self.parse_brace_list(BraceSep::OptComma, "`match` expression", |p| {
            let am = p.start();
            p.parse_pattern();
            if p.at_vs() && p.nth(1) == Lookahead::Token(TokenKind::KwWhen) { p.bump(); }
            if p.eat(TokenKind::KwWhen) { p.parse_required_expr(ExprMode::FULL, "expected guard expression after `when`"); }
            p.expect(TokenKind::Arrow, "expected `->` in `match` arm");
            p.parse_required_expr(ExprMode::FULL, "expected body expression in `match` arm");
            p.complete(am, SyntaxKind::MatchArm);
        });
        self.complete(m, SyntaxKind::MatchExpr)
    }

    fn parse_for_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::KwFor, "expected `for`");
        self.parse_pattern();
        self.expect(TokenKind::KwIn, "expected `in` after `for` loop pattern");
        self.parse_required_expr(ExprMode::NO_STRUCT, "expected iterable expression after `in`");
        let next_depth = self.loop_depth + 1;
        self.with_loop_depth(next_depth, |p| { p.parse_block(); });
        self.complete(m, SyntaxKind::ForExpr)
    }

    fn parse_loop_ctrl(&mut self, kw: TokenKind, node: SyntaxKind, mode: Option<ExprMode>) -> CompletedMarker {
        let m = self.start();
        if self.loop_depth == 0 {
            self.error(Some(DiagCode::ESynLoopCtrlOutside), "loop control (`break`/`continue`) is only allowed inside a `for` loop body");
        }
        self.expect(kw, "expected loop control keyword");
        if let Some(expr_mode) = mode && self.can_start_expr(expr_mode) {
            let _ = self.parse_expr_bp(1, expr_mode);
        }
        self.complete(m, node)
    }

    fn parse_paren_or_tuple_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::LParen, "expected `(`");
        let (count, saw_comma) = self.parse_sep_list(
            |p| p.at(TokenKind::RParen),
            "unexpected token in parenthesized expression",
            |p| p.parse_required_expr(ExprMode::FULL, "expected expression"),
        );
        self.expect(TokenKind::RParen, "expected `)`");
        self.complete(m, if count == 1 && !saw_comma { SyntaxKind::ParenExpr } else { SyntaxKind::TupleExpr })
    }

    fn can_start_expr(&self, mode: ExprMode) -> bool {
        use TokenKind as T;
        match self.current() {
            Lookahead::Token(k) if is_literal_kind(k) || k.is_lower_ident_like() => true,
            Lookahead::Token(
                T::StringStart | T::UpperIdent | T::KwWhen | T::KwMatch | T::KwFor | T::KwWithin
                | T::KwDecide | T::KwBreak | T::KwContinue | T::LParen | T::LBracket
                | T::PipePipe | T::Pipe | T::Minus | T::Bang | T::Tilde,
            ) => true,
            Lookahead::Token(T::LBrace) => mode.allow_block_expr,
            _ => false,
        }
    }

    fn skip_balanced_group(&mut self) {
        let (open, close) = match self.current() {
            Lookahead::Token(TokenKind::LParen) => (TokenKind::LParen, TokenKind::RParen),
            Lookahead::Token(TokenKind::LBracket) => (TokenKind::LBracket, TokenKind::RBracket),
            Lookahead::Token(TokenKind::LBrace) => (TokenKind::LBrace, TokenKind::RBrace),
            _ => return,
        };
        let mut nest = 0usize;
        while !self.at_eof() {
            let before = self.cursor_state();
            if self.at(open) { nest += 1; self.bump(); }
            else if self.at(close) { self.bump(); nest = nest.saturating_sub(1); if nest == 0 { break; } }
            else { self.bump(); }
            if self.cursor_state() == before { break; }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_ok_lossless(src: &str) -> ParseResult {
        let res = parse(src);
        assert!(res.is_ok(), "expected zero errors, got diags={:?} lex={:?}", res.diagnostics, res.lex_errors);
        assert_eq!(res.cst.text(), src);
        res
    }

    fn assert_diag_count(src: &str, code: DiagCode, expected: usize) {
        let res = parse(src);
        let actual = res.diagnostics.iter().filter(|d| d.code == Some(code)).count();
        assert_eq!(actual, expected, "expected {expected} {code:?} errors: {:?}", res.diagnostics);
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
        assert_diag_count("fn outside() {\n  break 1\n  continue\n}\n", DiagCode::ESynLoopCtrlOutside, 2);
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
        assert_diag_count("bind std.io.*\nbind std.fmt.{ Display, * }\n", DiagCode::ESynWildcardImport, 2);
    }

    #[test]
    fn adversarial_garbage_never_panics_or_loops_and_is_lossless() {
        for src in [
            "", "   \n\n  ", ")))))))", "{{{{{{{{", "fn (((( == == ==",
            "type = = = | # | # :", "bind a.b.c = = ! @ ; /* */ ?.",
            "match { when { for { within {", "\"unterminated { 1 + 2",
            "a = b = c = d = e", "x >> >> >>= >= <<<<",
        ] {
            assert_eq!(parse(src).cst.text(), src, "lossless roundtrip failed on: {src:?}");
        }
    }

    #[test]
    fn parses_multiline_binary_exprs_and_preserves_uncoded_ir_diagnostics() {
        let src = concat!(
            "fn calc(a: Int, b: Int, c: Int) -> Bool {\n",
            "  bind x = a\n",
            "    + b\n",
            "    * c\n",
            "    - 1\n",
            "    / 2\n",
            "    % 3\n",
            "  bind y = x\n",
            "    & 7\n",
            "    | 8\n",
            "    ^ 1\n",
            "    << 2\n",
            "    >> 1\n",
            "  y\n",
            "    == 0\n",
            "}\n",
        );
        let res = parse(src);
        assert!(res.is_ok(), "unexpected parse errors: {:?}", res.diagnostics);

        let broken = parse("fn broken( -> Int { }\n");
        assert!(!broken.diagnostics.is_empty());
        assert!(broken.diagnostics.iter().any(|d| d.code.is_none()));
        assert_eq!(broken.to_ir_diagnostics().len(), broken.diagnostics.len());
    }
}
