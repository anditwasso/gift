//! Lossless LL(1) + 18-level Pratt parser for Gift Core v1.0 (`gift-syntax`).
//!
//! Pure Rust `std` (plus workspace `gift-ir`), zero external crates, `#![forbid(unsafe_code)]`.
//!
//! Implements `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md` and `spec/machine/grammar_21word.ebnf`:
//! - All 21 frozen keywords (`17 global + 2 contextual (in, by) + 2 loop-only (break, continue)`).
//! - Complete 18-level Pratt expression parser (binding powers `1..=36`) with explicit
//!   non-associativity enforcement (`E-SYN-CHAIN-ASSIGN` on chained assignment).
//! - `BreakNoBlock` and `ExprNoStruct` LL(1) disambiguation so `{` unambiguously starts
//!   the block body in `when`, `match`, `for`, and `within` headers.
//! - Logical `>>` / `>>=` / `>=` byte-splitting when closing nested generic `<...>` lists
//!   while preserving 100% byte-for-byte lossless CST text reconstruction (`cst.text() == src`).
//! - Panic-mode recovery with explicit cursor-progress and recursion-depth guards so
//!   `parse(src)` never panics or infinite-loops on any byte sequence.

use gift_ir::diag::{DiagCode, DiagSeverity, Diagnostic};
use gift_ir::span::DebugSpan;

use crate::asi::{AsiAction, AsiClass, AsiError, AsiMachine, DelimKind};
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
    /// Left-associative infix operator (`l_bp < r_bp`).
    Left,
    /// Right-associative infix operator (`l_bp > r_bp`).
    Right,
    /// Non-associative infix operator (`l_bp == r_bp`); chaining is rejected.
    NonAssoc,
}

/// Structured syntax diagnostic emitted by the parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDiagnostic {
    /// Optional canonical Gift Core v1.0 diagnostic code (`E-SYN-*`).
    pub code: Option<DiagCode>,
    /// Diagnostic severity (`Error`).
    pub severity: DiagSeverity,
    /// Human-readable message.
    pub message: String,
    /// Source byte span `[start, end)`.
    pub span: DebugSpan,
}

impl ParseDiagnostic {
    /// Converts this diagnostic into a `gift_ir::Diagnostic` when a canonical `DiagCode` is set.
    #[must_use]
    pub fn to_ir_diagnostic(&self) -> Option<Diagnostic> {
        let code = self.code?;
        Some(Diagnostic::new(code, self.span, self.message.clone()))
    }
}

/// Complete lossless parse output returned by [`parse`].
#[derive(Debug, Clone)]
pub struct ParseResult {
    /// Lossless concrete syntax tree (`cst.text() == src` byte-for-byte).
    pub cst: CstNode,
    /// Linear `ParseEvent` stream usable by both `CstSink` and `UpqSink`.
    pub events: Vec<ParseEvent>,
    /// Parser diagnostics (including `E-SYN-*` errors and ASI delimiter errors).
    pub diagnostics: Vec<ParseDiagnostic>,
    /// Sink-level syntax diagnostics captured during CST replay.
    pub sink_diagnostics: Vec<SyntaxDiagnostic>,
    /// Lexer errors forwarded from `crate::lexer::lex`.
    pub lex_errors: Vec<LexError>,
}

impl ParseResult {
    /// Returns `true` if the lexer or parser reported any errors.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        !self.diagnostics.is_empty() || !self.lex_errors.is_empty()
    }

    /// Returns `true` if lexing and parsing succeeded with zero errors.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        !self.has_errors()
    }

    /// Collects all parser diagnostics carrying a canonical `gift_ir::DiagCode`.
    #[must_use]
    pub fn to_ir_diagnostics(&self) -> Vec<Diagnostic> {
        self.diagnostics
            .iter()
            .filter_map(ParseDiagnostic::to_ir_diagnostic)
            .collect()
    }

    /// Replays `self.events` into a fresh [`UpqSink`] for fast-path structural lowering.
    #[must_use]
    pub fn replay_upq(&self, src: &str) -> UpqSink {
        let mut sink = UpqSink::new();
        replay_events(&self.events, src, &mut sink);
        sink
    }
}

/// Parses a Gift Core v1.0 source string into a lossless CST, event stream, and diagnostics.
///
/// Guarantees:
/// - Never panics or infinite-loops on any UTF-8 input.
/// - `result.cst.text() == src` byte-for-byte (100% lossless roundtrip).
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

/// Returns `(l_bp, r_bp, assoc)` for infix operators in the 18-level Pratt table
/// (`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md` §4, binding powers `1..=36`).
#[must_use]
pub const fn infix_binding_power(kind: TokenKind) -> Option<(u8, u8, Assoc)> {
    match kind {
        // Level 2: Assignment & compound assignment (non-associative, (2, 2))
        TokenKind::Eq
        | TokenKind::PlusEq
        | TokenKind::MinusEq
        | TokenKind::StarEq
        | TokenKind::SlashEq
        | TokenKind::PercentEq
        | TokenKind::AmpEq
        | TokenKind::PipeEq
        | TokenKind::CaretEq
        | TokenKind::ShlEq
        | TokenKind::ShrEq => Some((2, 2, Assoc::NonAssoc)),

        // Level 3: Null-coalescing `??` (right-associative, (6, 5))
        TokenKind::QuestionQuestion => Some((6, 5, Assoc::Right)),

        // Level 4: Spec logical implication `==>`, `<==>` (right-associative, (8, 7))
        TokenKind::Implies | TokenKind::Iff => Some((8, 7, Assoc::Right)),

        // Level 5: Logical OR `||` (left-associative, (9, 10))
        TokenKind::PipePipe => Some((9, 10, Assoc::Left)),

        // Level 6: Logical AND `&&` (left-associative, (11, 12))
        TokenKind::AmpAmp => Some((11, 12, Assoc::Left)),

        // Level 7: Equality comparison `==`, `!=` (non-associative, (13, 13))
        TokenKind::EqEq | TokenKind::BangEq => Some((13, 13, Assoc::NonAssoc)),

        // Level 8: Relational comparison `<`, `<=`, `>`, `>=` (non-associative, (15, 15))
        TokenKind::Lt | TokenKind::LtEq | TokenKind::Gt | TokenKind::GtEq => {
            Some((15, 15, Assoc::NonAssoc))
        }

        // Level 9: Pipe application `|>` (left-associative, (17, 18))
        TokenKind::PipeGt => Some((17, 18, Assoc::Left)),

        // Level 10: Range construction `..`, `..=` (non-associative, (19, 19))
        TokenKind::DotDot | TokenKind::DotDotEq => Some((19, 19, Assoc::NonAssoc)),

        // Level 11: Bitwise OR `|` (left-associative, (21, 22))
        TokenKind::Pipe => Some((21, 22, Assoc::Left)),

        // Level 12: Bitwise XOR `^` (left-associative, (23, 24))
        TokenKind::Caret => Some((23, 24, Assoc::Left)),

        // Level 13: Bitwise AND `&` (left-associative, (25, 26))
        TokenKind::Amp => Some((25, 26, Assoc::Left)),

        // Level 14: Shift `<<`, `>>` (left-associative, (27, 28))
        TokenKind::Shl | TokenKind::Shr => Some((27, 28, Assoc::Left)),

        // Level 15: Additive `+`, `-` (left-associative, (29, 30))
        TokenKind::Plus | TokenKind::Minus => Some((29, 30, Assoc::Left)),

        // Level 16: Multiplicative `*`, `/`, `%` (left-associative, (31, 32))
        TokenKind::Star | TokenKind::Slash | TokenKind::Percent => Some((31, 32, Assoc::Left)),

        _ => None,
    }
}

/// Returns the right binding power `r_bp` for prefix operators in the 18-level Pratt table.
#[must_use]
pub const fn prefix_binding_power(kind: TokenKind) -> Option<u8> {
    match kind {
        // Level 1: Lambda (`||`, `|...|`) and `break` prefix nud (`(_, 1)`)
        TokenKind::PipePipe | TokenKind::Pipe | TokenKind::KwBreak => Some(1),
        // Level 17: Prefix unary `-`, `!`, `~` (`(_, 33)`)
        TokenKind::Minus | TokenKind::Bang | TokenKind::Tilde => Some(33),
        _ => None,
    }
}

/// Returns the left binding power `l_bp` for postfix operators in the 18-level Pratt table.
#[must_use]
pub const fn postfix_binding_power(kind: TokenKind) -> Option<u8> {
    match kind {
        // Level 18: Postfix chain `.field`, `.UpperIdent`, `.0`, `.<T>`, `(args)`, `[idx]`, `?` (`(35, _)`)
        TokenKind::Dot | TokenKind::LParen | TokenKind::LBracket | TokenKind::Question => Some(35),
        _ => None,
    }
}

/// Maps a concrete lexer [`TokenKind`] to its CST [`SyntaxKind`].
#[must_use]
pub const fn token_to_syntax_kind(kind: TokenKind) -> SyntaxKind {
    match kind {
        TokenKind::KwType => SyntaxKind::KwType,
        TokenKind::KwFn => SyntaxKind::KwFn,
        TokenKind::KwPort => SyntaxKind::KwPort,
        TokenKind::KwUnit => SyntaxKind::KwUnit,
        TokenKind::KwBind => SyntaxKind::KwBind,
        TokenKind::KwAlways => SyntaxKind::KwAlways,
        TokenKind::KwKeep => SyntaxKind::KwKeep,
        TokenKind::KwNever => SyntaxKind::KwNever,
        TokenKind::KwWhen => SyntaxKind::KwWhen,
        TokenKind::KwElse => SyntaxKind::KwElse,
        TokenKind::KwCheck => SyntaxKind::KwCheck,
        TokenKind::KwMatch => SyntaxKind::KwMatch,
        TokenKind::KwFor => SyntaxKind::KwFor,
        TokenKind::KwDecide => SyntaxKind::KwDecide,
        TokenKind::KwTrue => SyntaxKind::KwTrue,
        TokenKind::KwFalse => SyntaxKind::KwFalse,
        TokenKind::KwWithin => SyntaxKind::KwWithin,
        TokenKind::KwIn => SyntaxKind::KwIn,
        TokenKind::KwBy => SyntaxKind::KwBy,
        TokenKind::KwBreak => SyntaxKind::KwBreak,
        TokenKind::KwContinue => SyntaxKind::KwContinue,
        TokenKind::LowerIdent => SyntaxKind::LowerIdent,
        TokenKind::UpperIdent => SyntaxKind::UpperIdent,
        TokenKind::Underscore => SyntaxKind::Underscore,
        TokenKind::IntLit => SyntaxKind::IntLit,
        TokenKind::DecLit | TokenKind::FloatLit => SyntaxKind::DecLit,
        TokenKind::UnitLit => SyntaxKind::UnitLit,
        TokenKind::StringLit
        | TokenKind::StringStart
        | TokenKind::StringMid
        | TokenKind::StringEnd => SyntaxKind::StringLit,
        TokenKind::LParen => SyntaxKind::LParen,
        TokenKind::RParen => SyntaxKind::RParen,
        TokenKind::LBracket => SyntaxKind::LBracket,
        TokenKind::RBracket => SyntaxKind::RBracket,
        TokenKind::LBrace => SyntaxKind::LBrace,
        TokenKind::RBrace => SyntaxKind::RBrace,
        TokenKind::Comma => SyntaxKind::Comma,
        TokenKind::Colon => SyntaxKind::Colon,
        TokenKind::Dot => SyntaxKind::Dot,
        TokenKind::DotDot => SyntaxKind::DotDot,
        TokenKind::DotDotEq => SyntaxKind::DotDotEq,
        TokenKind::Hash => SyntaxKind::Hash,
        TokenKind::Question => SyntaxKind::Question,
        TokenKind::QuestionQuestion => SyntaxKind::QuestionQuestion,
        TokenKind::Arrow => SyntaxKind::Arrow,
        TokenKind::PipeGt => SyntaxKind::PipeGt,
        TokenKind::Implies => SyntaxKind::FatImplies,
        TokenKind::Iff => SyntaxKind::FatIff,
        TokenKind::Plus => SyntaxKind::Plus,
        TokenKind::PlusEq => SyntaxKind::PlusEq,
        TokenKind::Minus => SyntaxKind::Minus,
        TokenKind::MinusEq => SyntaxKind::MinusEq,
        TokenKind::Star => SyntaxKind::Star,
        TokenKind::StarEq => SyntaxKind::StarEq,
        TokenKind::Slash => SyntaxKind::Slash,
        TokenKind::SlashEq => SyntaxKind::SlashEq,
        TokenKind::Percent => SyntaxKind::Percent,
        TokenKind::PercentEq => SyntaxKind::PercentEq,
        TokenKind::Amp => SyntaxKind::Amp,
        TokenKind::AmpAmp => SyntaxKind::AmpAmp,
        TokenKind::AmpEq => SyntaxKind::AmpEq,
        TokenKind::Pipe => SyntaxKind::Pipe,
        TokenKind::PipePipe => SyntaxKind::PipePipe,
        TokenKind::PipeEq => SyntaxKind::PipeEq,
        TokenKind::Caret => SyntaxKind::Caret,
        TokenKind::CaretEq => SyntaxKind::CaretEq,
        TokenKind::Tilde => SyntaxKind::Tilde,
        TokenKind::Bang => SyntaxKind::Bang,
        TokenKind::BangEq => SyntaxKind::BangEq,
        TokenKind::Eq => SyntaxKind::Eq,
        TokenKind::EqEq => SyntaxKind::EqEq,
        TokenKind::Lt => SyntaxKind::Lt,
        TokenKind::LtEq => SyntaxKind::LtEq,
        TokenKind::Shl => SyntaxKind::Shl,
        TokenKind::ShlEq => SyntaxKind::ShlEq,
        TokenKind::Gt => SyntaxKind::Gt,
        TokenKind::GtEq => SyntaxKind::GtEq,
        TokenKind::Shr => SyntaxKind::Shr,
        TokenKind::ShrEq => SyntaxKind::ShrEq,
        TokenKind::Whitespace => SyntaxKind::Whitespace,
        TokenKind::Newline => SyntaxKind::Newline,
        TokenKind::LineComment => SyntaxKind::LineComment,
        TokenKind::OuterDocComment => SyntaxKind::OuterDocComment,
        TokenKind::InnerDocComment => SyntaxKind::InnerDocComment,
        TokenKind::Error => SyntaxKind::Error,
        TokenKind::Eof => SyntaxKind::Eof,
    }
}

/// Classifies a lexer [`TokenKind`] for the ASI Mealy state machine (`crate::asi`).
#[must_use]
pub const fn token_to_asi_class(kind: TokenKind) -> AsiClass {
    match kind {
        TokenKind::Whitespace
        | TokenKind::LineComment
        | TokenKind::OuterDocComment
        | TokenKind::InnerDocComment => AsiClass::Trivia,
        TokenKind::Newline => AsiClass::Newline,
        TokenKind::Eof => AsiClass::Eof,

        TokenKind::LParen => AsiClass::OpenDelim(DelimKind::Paren),
        TokenKind::RParen => AsiClass::CloseDelim(DelimKind::Paren),
        TokenKind::LBracket => AsiClass::OpenDelim(DelimKind::Bracket),
        TokenKind::RBracket => AsiClass::CloseDelim(DelimKind::Bracket),
        TokenKind::LBrace => AsiClass::OpenDelim(DelimKind::Brace),
        TokenKind::RBrace => AsiClass::CloseDelim(DelimKind::Brace),

        // Spec T_cont (`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md` §5):
        // `.`, `|>`, `??`, `else`, `by`, `->`, `||`, `&&`, `==>`, `<==>`
        TokenKind::Dot
        | TokenKind::PipeGt
        | TokenKind::QuestionQuestion
        | TokenKind::KwElse
        | TokenKind::KwBy
        | TokenKind::Arrow
        | TokenKind::PipePipe
        | TokenKind::AmpAmp
        | TokenKind::Implies
        | TokenKind::Iff => AsiClass::BinaryContinuation,

        // Spec T_end: identifiers, `_`, literals, `true`, `false`, `break`, `continue`,
        // `decide`, `?`, and `>` (also handles generic closing `>` / `>>`).
        TokenKind::LowerIdent
        | TokenKind::UpperIdent
        | TokenKind::Underscore
        | TokenKind::KwIn
        | TokenKind::IntLit
        | TokenKind::DecLit
        | TokenKind::FloatLit
        | TokenKind::UnitLit
        | TokenKind::StringLit
        | TokenKind::StringEnd
        | TokenKind::KwTrue
        | TokenKind::KwFalse
        | TokenKind::KwBreak
        | TokenKind::KwContinue
        | TokenKind::KwDecide
        | TokenKind::Question
        | TokenKind::Gt
        | TokenKind::Shr => AsiClass::CanEndStmt,

        // All remaining keywords, punctuation, prefix/infix operators, and `Error`.
        _ => AsiClass::LinePrefix,
    }
}

/// Internal token entry in the ASI-augmented stream consumed by [`Parser`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputToken {
    /// Original lexer token with exact byte span.
    Real(Token),
    /// Zero-width synthetic statement terminator emitted by `AsiMachine` at `offset`.
    VirtualSemi { offset: u32 },
}

impl InputToken {
    const fn is_trivia(self) -> bool {
        match self {
            Self::Real(tok) => tok.kind.is_trivia(),
            Self::VirtualSemi { .. } => false,
        }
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

/// Runs [`AsiMachine`] over `raw_tokens`, inserting zero-width `VirtualSemi` tokens
/// while recovering cleanly from any delimiter or nesting-depth errors.
fn build_asi_stream(raw_tokens: &[Token]) -> (Vec<InputToken>, Vec<ParseDiagnostic>) {
    let mut machine = AsiMachine::new();
    let mut out = Vec::with_capacity(raw_tokens.len() + raw_tokens.len() / 8);
    let mut diags = Vec::new();

    for (idx, &tok) in raw_tokens.iter().enumerate() {
        let class = token_to_asi_class(tok.kind);
        let next_non_trivia = if class == AsiClass::Newline {
            raw_tokens[idx + 1..]
                .iter()
                .map(|t| token_to_asi_class(t.kind))
                .find(|c| !matches!(c, AsiClass::Trivia | AsiClass::Newline))
                .unwrap_or(AsiClass::Eof)
        } else {
            AsiClass::Eof
        };

        match machine.step(class, next_non_trivia) {
            Ok(AsiAction::VirtualSemi) => {
                out.push(InputToken::VirtualSemi { offset: tok.start });
            }
            Ok(AsiAction::Continue) => {}
            Err(err) => {
                let span = DebugSpan {
                    start: tok.start,
                    end: tok.end(),
                };
                diags.push(asi_error_to_diag(&err, span));
            }
        }
        out.push(InputToken::Real(tok));
    }

    (out, diags)
}

fn asi_error_to_diag(err: &AsiError, span: DebugSpan) -> ParseDiagnostic {
    ParseDiagnostic {
        code: None,
        severity: DiagSeverity::Error,
        message: err.to_string(),
        span,
    }
}

/// Expression parsing restrictions for `ExprNoStruct` and `BreakNoBlock` LL(1) disambiguation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExprMode {
    /// When `false`, `{` cannot start a struct/record literal (`Point { ... }`).
    allow_struct_lit: bool,
    /// When `false`, `{` cannot start a block expression as a `break` operand (`BreakNoBlock`).
    allow_block_expr: bool,
}

impl ExprMode {
    const FULL: Self = Self {
        allow_struct_lit: true,
        allow_block_expr: true,
    };

    /// `ExprNoStruct` mode used in `when`, `match`, `for`, and `within` headers.
    const NO_STRUCT: Self = Self {
        allow_struct_lit: false,
        allow_block_expr: false,
    };
}

/// Marker referencing a tentative `StartNode` slot in `Parser::events`.
#[derive(Debug, Clone, Copy)]
struct Marker {
    pos: usize,
}

/// Completed node marker that can be retroactively wrapped via `forward_parent`.
#[derive(Debug, Clone, Copy)]
struct CompletedMarker;

/// Outcome of parsing an expression, tracking whether `{` may follow as a `StructExpr`.
#[derive(Debug, Clone, Copy)]
struct ExprOutcome {
    marker: CompletedMarker,
    can_precede_struct_lit: bool,
}

/// Lookahead token kind in the parser (combining `TokenKind` and `VirtualSemi`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lookahead {
    Token(TokenKind),
    VirtualSemi,
}

/// Core LL(1) + 18-level Pratt parser driving `Vec<ParseEvent>`.
struct Parser<'a> {
    src: &'a str,
    tokens: &'a [InputToken],
    pos: usize,
    /// Remaining synthetic token `(kind, byte_len)` after logically splitting `>>`, `>>=`, or `>=`.
    pending_split: Option<(TokenKind, u32)>,
    events: Vec<ParseEvent>,
    diagnostics: Vec<ParseDiagnostic>,
    /// Active `for` loop nesting depth (reset to `0` across `fn` and lambda boundaries).
    loop_depth: usize,
    /// Current recursion depth for stack-overflow protection.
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

    // -------------------------------------------------------------------------
    // Cursor, Lookahead, Trivia, and Event Primitives
    // -------------------------------------------------------------------------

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
        if let Some((kind, _)) = self.pending_split {
            return Lookahead::Token(kind);
        }
        let idx = self.next_non_trivia_index(self.pos);
        match self.tokens.get(idx).copied() {
            Some(InputToken::Real(tok)) => Lookahead::Token(tok.kind),
            Some(InputToken::VirtualSemi { .. }) => Lookahead::VirtualSemi,
            None => Lookahead::Token(TokenKind::Eof),
        }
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
                return Lookahead::Token(TokenKind::Eof);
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
        let idx = self.next_non_trivia_index(self.pos);
        if let Some(item) = self.tokens.get(idx) {
            item.span()
        } else {
            let end = u32::try_from(self.src.len()).unwrap_or(u32::MAX);
            DebugSpan { start: end, end }
        }
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.current() == Lookahead::Token(kind)
    }

    fn at_vs(&self) -> bool {
        self.current() == Lookahead::VirtualSemi
    }

    fn at_eof(&self) -> bool {
        self.current() == Lookahead::Token(TokenKind::Eof)
    }

    /// Returns `true` if the current token is a lowercase identifier or contextual keyword (`in`/`by`).
    fn at_lower_ident_like(&self) -> bool {
        matches!(self.current(), Lookahead::Token(k) if k.is_lower_ident_like())
    }

    fn eat_trivia(&mut self) {
        if self.pending_split.is_some() {
            return;
        }
        while self.pos < self.tokens.len() && self.tokens[self.pos].is_trivia() {
            if let InputToken::Real(tok) = self.tokens[self.pos] {
                self.events.push(ParseEvent::Token {
                    kind: token_to_syntax_kind(tok.kind),
                    text_len: tok.len,
                });
            }
            self.pos += 1;
        }
    }

    fn eat_non_doc_trivia(&mut self) {
        if self.pending_split.is_some() {
            return;
        }
        while self.pos < self.tokens.len() {
            match self.tokens[self.pos] {
                InputToken::Real(tok)
                    if matches!(
                        tok.kind,
                        TokenKind::Whitespace | TokenKind::Newline | TokenKind::LineComment
                    ) =>
                {
                    self.events.push(ParseEvent::Token {
                        kind: token_to_syntax_kind(tok.kind),
                        text_len: tok.len,
                    });
                    self.pos += 1;
                }
                _ => break,
            }
        }
    }

    fn at_outer_doc(&self) -> bool {
        if self.pending_split.is_some() {
            return false;
        }
        let mut idx = self.pos;
        while idx < self.tokens.len() {
            match self.tokens[idx] {
                InputToken::Real(tok)
                    if matches!(
                        tok.kind,
                        TokenKind::Whitespace | TokenKind::Newline | TokenKind::LineComment
                    ) =>
                {
                    idx += 1;
                }
                InputToken::Real(tok) if tok.kind == TokenKind::OuterDocComment => return true,
                _ => return false,
            }
        }
        false
    }

    fn at_inner_doc(&self) -> bool {
        if self.pending_split.is_some() {
            return false;
        }
        let mut idx = self.pos;
        while idx < self.tokens.len() {
            match self.tokens[idx] {
                InputToken::Real(tok)
                    if matches!(
                        tok.kind,
                        TokenKind::Whitespace | TokenKind::Newline | TokenKind::LineComment
                    ) =>
                {
                    idx += 1;
                }
                InputToken::Real(tok) if tok.kind == TokenKind::InnerDocComment => return true,
                _ => return false,
            }
        }
        false
    }

    fn eat_outer_docs(&mut self) {
        while self.at_outer_doc() {
            self.eat_non_doc_trivia();
            if let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied()
                && tok.kind == TokenKind::OuterDocComment
            {
                self.events.push(ParseEvent::Token {
                    kind: SyntaxKind::OuterDocComment,
                    text_len: tok.len,
                });
                self.pos += 1;
                continue;
            }
            break;
        }
    }

    fn eat_inner_docs(&mut self) {
        while self.at_inner_doc() {
            self.eat_non_doc_trivia();
            if let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied()
                && tok.kind == TokenKind::InnerDocComment
            {
                self.events.push(ParseEvent::Token {
                    kind: SyntaxKind::InnerDocComment,
                    text_len: tok.len,
                });
                self.pos += 1;
                continue;
            }
            break;
        }
    }

    fn start(&mut self) -> Marker {
        self.eat_trivia();
        self.start_raw()
    }

    fn start_with_docs(&mut self) -> Marker {
        self.eat_non_doc_trivia();
        let m = self.start_raw();
        self.eat_outer_docs();
        m
    }

    fn start_raw(&mut self) -> Marker {
        let pos = self.events.len();
        self.events.push(ParseEvent::StartNode {
            kind: SyntaxKind::Tombstone,
            forward_parent: None,
        });
        Marker { pos }
    }

    fn checkpoint(&mut self) -> usize {
        self.eat_trivia();
        self.events.len()
    }

    fn start_at(&mut self, checkpoint: usize) -> Marker {
        let pos = self.events.len();
        self.events.push(ParseEvent::StartNode {
            kind: SyntaxKind::Tombstone,
            forward_parent: None,
        });
        if let Some(ParseEvent::StartNode { forward_parent, .. }) = self.events.get_mut(checkpoint)
        {
            // Walk to the end of any existing forward_parent chain at `checkpoint`.
            if forward_parent.is_none() {
                *forward_parent = u32::try_from(pos - checkpoint).ok();
            } else {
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
                if let Some(ParseEvent::StartNode {
                    forward_parent: fp, ..
                }) = self.events.get_mut(cur)
                {
                    *fp = u32::try_from(pos - cur).ok();
                }
            }
        }
        Marker { pos }
    }

    fn complete(&mut self, m: Marker, kind: SyntaxKind) -> CompletedMarker {
        if let Some(ParseEvent::StartNode { kind: slot, .. }) = self.events.get_mut(m.pos) {
            *slot = kind;
        }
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
            self.events.push(ParseEvent::Token {
                kind: token_to_syntax_kind(kind),
                text_len: len,
            });
            return;
        }
        self.eat_trivia();
        if let Some(item) = self.tokens.get(self.pos).copied() {
            match item {
                InputToken::Real(tok) => {
                    if tok.kind != TokenKind::Eof {
                        self.events.push(ParseEvent::Token {
                            kind: token_to_syntax_kind(tok.kind),
                            text_len: tok.len,
                        });
                        self.pos += 1;
                    }
                }
                InputToken::VirtualSemi { .. } => {
                    self.events.push(ParseEvent::Token {
                        kind: SyntaxKind::VirtualSemi,
                        text_len: 0,
                    });
                    self.pos += 1;
                }
            }
        }
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eat_lower_ident_like(&mut self) -> bool {
        if self.at_lower_ident_like() {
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
        if self.eat_lower_ident_like() {
            true
        } else {
            self.error(None, msg);
            false
        }
    }

    fn eat_virtual_semis(&mut self) -> bool {
        let mut ate = false;
        while self.at_vs() {
            self.bump();
            ate = true;
        }
        ate
    }

    /// Consumes a closing `>` for generic parameter/argument lists, logically splitting
    /// `>>`, `>>=`, or `>=` with exact byte lengths so `cst.text() == src` stays 100% lossless.
    fn expect_gt_closing(&mut self) -> bool {
        if let Some((split_kind, split_len)) = self.pending_split {
            match split_kind {
                TokenKind::Gt => {
                    self.pending_split = None;
                    self.events.push(ParseEvent::Token {
                        kind: SyntaxKind::Gt,
                        text_len: split_len,
                    });
                    return true;
                }
                TokenKind::GtEq if split_len >= 2 => {
                    self.pending_split = Some((TokenKind::Eq, split_len - 1));
                    self.events.push(ParseEvent::Token {
                        kind: SyntaxKind::Gt,
                        text_len: 1,
                    });
                    return true;
                }
                _ => {}
            }
        }

        match self.current() {
            Lookahead::Token(TokenKind::Gt) => {
                self.bump();
                true
            }
            Lookahead::Token(TokenKind::Shr) => {
                self.eat_trivia();
                if let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied() {
                    let rem = tok.len.saturating_sub(1);
                    self.events.push(ParseEvent::Token {
                        kind: SyntaxKind::Gt,
                        text_len: tok.len.min(1),
                    });
                    self.pos += 1;
                    if rem > 0 {
                        self.pending_split = Some((TokenKind::Gt, rem));
                    }
                    true
                } else {
                    false
                }
            }
            Lookahead::Token(TokenKind::ShrEq) => {
                self.eat_trivia();
                if let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied() {
                    let rem = tok.len.saturating_sub(1);
                    self.events.push(ParseEvent::Token {
                        kind: SyntaxKind::Gt,
                        text_len: tok.len.min(1),
                    });
                    self.pos += 1;
                    if rem > 0 {
                        self.pending_split = Some((TokenKind::GtEq, rem));
                    }
                    true
                } else {
                    false
                }
            }
            Lookahead::Token(TokenKind::GtEq) => {
                self.eat_trivia();
                if let Some(InputToken::Real(tok)) = self.tokens.get(self.pos).copied() {
                    let rem = tok.len.saturating_sub(1);
                    self.events.push(ParseEvent::Token {
                        kind: SyntaxKind::Gt,
                        text_len: tok.len.min(1),
                    });
                    self.pos += 1;
                    if rem > 0 {
                        self.pending_split = Some((TokenKind::Eq, rem));
                    }
                    true
                } else {
                    false
                }
            }
            _ => {
                self.error(None, "expected `>` to close generic list");
                false
            }
        }
    }

    fn at_gt_closing(&self) -> bool {
        matches!(
            self.current(),
            Lookahead::Token(TokenKind::Gt | TokenKind::Shr | TokenKind::ShrEq | TokenKind::GtEq)
        )
    }

    fn error(&mut self, code: Option<DiagCode>, message: impl Into<String>) {
        let span = self.current_span();
        self.error_at(code, message, span);
    }

    fn error_at(&mut self, code: Option<DiagCode>, message: impl Into<String>, span: DebugSpan) {
        let msg = message.into();
        self.diagnostics.push(ParseDiagnostic {
            code,
            severity: DiagSeverity::Error,
            message: msg.clone(),
            span,
        });
        self.events.push(ParseEvent::Error { msg });
    }

    fn bump_error_token(&mut self, msg: &str) {
        if self.at_eof() {
            return;
        }
        let m = self.start();
        self.error(None, msg);
        self.bump();
        self.complete(m, SyntaxKind::Error);
    }

    fn recover_to_top_item(&mut self) {
        if self.at_eof() || self.is_top_item_sync() {
            return;
        }
        let m = self.start();
        while !self.at_eof() && !self.is_top_item_sync() {
            let before = self.cursor_state();
            self.bump();
            if self.cursor_state() == before {
                break;
            }
        }
        self.complete(m, SyntaxKind::Error);
    }

    fn recover_to_block_item(&mut self) {
        if self.at_eof() || self.is_block_item_sync() {
            return;
        }
        let m = self.start();
        while !self.at_eof() && !self.is_block_item_sync() {
            let before = self.cursor_state();
            self.bump();
            if self.cursor_state() == before {
                break;
            }
        }
        self.complete(m, SyntaxKind::Error);
    }

    fn is_top_item_sync(&self) -> bool {
        matches!(
            self.current(),
            Lookahead::VirtualSemi
                | Lookahead::Token(
                    TokenKind::Eof
                        | TokenKind::RBrace
                        | TokenKind::KwBind
                        | TokenKind::KwType
                        | TokenKind::KwFn
                        | TokenKind::KwPort
                        | TokenKind::KwUnit
                        | TokenKind::KwAlways
                        | TokenKind::KwKeep
                        | TokenKind::KwNever
                        | TokenKind::KwCheck
                )
        )
    }

    fn is_block_item_sync(&self) -> bool {
        matches!(
            self.current(),
            Lookahead::VirtualSemi
                | Lookahead::Token(
                    TokenKind::Eof
                        | TokenKind::RBrace
                        | TokenKind::KwBind
                        | TokenKind::KwFn
                        | TokenKind::KwAlways
                        | TokenKind::KwKeep
                        | TokenKind::KwNever
                        | TokenKind::KwCheck
                        | TokenKind::KwWhen
                        | TokenKind::KwMatch
                        | TokenKind::KwFor
                        | TokenKind::KwWithin
                        | TokenKind::KwBreak
                        | TokenKind::KwContinue
                )
        )
    }

    fn enter_recursion(&mut self) -> bool {
        if self.depth >= MAX_RECURSION_DEPTH {
            self.error(None, "maximum syntax nesting depth exceeded");
            return false;
        }
        self.depth += 1;
        true
    }

    fn leave_recursion(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    // -------------------------------------------------------------------------
    // 1. Compilation Unit & Top-Level Items
    // -------------------------------------------------------------------------

    /// `SourceFile ::= InnerDoc* TopItemList? EOF`
    fn parse_source_file(&mut self) {
        let m = self.start_raw();
        self.eat_inner_docs();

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

        // Flush any pending split remainder and all remaining trivia/EOF losslessly.
        if let Some((kind, len)) = self.pending_split.take() {
            self.events.push(ParseEvent::Token {
                kind: token_to_syntax_kind(kind),
                text_len: len,
            });
        }
        while self.pos < self.tokens.len() {
            match self.tokens[self.pos] {
                InputToken::Real(tok) => {
                    self.events.push(ParseEvent::Token {
                        kind: token_to_syntax_kind(tok.kind),
                        text_len: tok.len,
                    });
                }
                InputToken::VirtualSemi { .. } => {
                    self.events.push(ParseEvent::Token {
                        kind: SyntaxKind::VirtualSemi,
                        text_len: 0,
                    });
                }
            }
            self.pos += 1;
        }
        self.complete(m, SyntaxKind::SourceFile);
    }

    /// `TopItem ::= OuterDoc* (TopBindDecl | TypeDecl | FnDecl | PortDecl | UnitDecl | AlwaysDecl | KeepDecl | NeverDecl | CheckDecl)`
    fn parse_top_item(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::KwBind) => self.parse_top_bind_decl(),
            Lookahead::Token(TokenKind::KwType) => self.parse_type_decl(),
            Lookahead::Token(TokenKind::KwFn) => self.parse_fn_decl(),
            Lookahead::Token(TokenKind::KwPort) => self.parse_port_decl(),
            Lookahead::Token(TokenKind::KwUnit) => self.parse_unit_decl(),
            Lookahead::Token(TokenKind::KwAlways) => {
                self.parse_contract_decl(SyntaxKind::AlwaysDecl);
            }
            Lookahead::Token(TokenKind::KwKeep) => self.parse_contract_decl(SyntaxKind::KeepDecl),
            Lookahead::Token(TokenKind::KwNever) => {
                self.parse_contract_decl(SyntaxKind::NeverDecl);
            }
            Lookahead::Token(TokenKind::KwCheck) => self.parse_check_decl(),
            _ => {
                let m = self.start_with_docs();
                self.error(
                    None,
                    "expected top-level declaration (`bind`, `type`, `fn`, `port`, `unit`, `always`, `keep`, `never`, or `check`)",
                );
                self.bump();
                self.recover_to_top_item();
                self.complete(m, SyntaxKind::Error);
            }
        }
    }

    // -------------------------------------------------------------------------
    // 2. Left-Factored TopBindDecl (Imports & Top-Level Bindings)
    // -------------------------------------------------------------------------

    /// `TopBindDecl ::= 'bind' (LowerIdent TopBindIdentTail | UpperIdent TopBindBareUpperTail | '_' ... | Literal ... | '(' PatternList? ')' ...)`
    fn parse_top_bind_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwBind, "expected `bind`");

        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                self.bump();
                self.parse_top_bind_ident_tail();
            }
            Lookahead::Token(TokenKind::UpperIdent) => {
                self.bump();
                self.parse_top_bind_bare_upper_tail();
            }
            Lookahead::Token(TokenKind::Underscore) => {
                self.bump();
                self.parse_type_annot_opt();
                self.expect(TokenKind::Eq, "expected `=` in `bind` declaration");
                self.parse_expr(ExprMode::FULL);
            }
            Lookahead::Token(k) if is_literal_kind(k) => {
                self.bump();
                self.parse_type_annot_opt();
                self.expect(TokenKind::Eq, "expected `=` in `bind` declaration");
                self.parse_expr(ExprMode::FULL);
            }
            Lookahead::Token(TokenKind::LParen) => {
                self.parse_paren_pattern();
                self.parse_type_annot_opt();
                self.expect(TokenKind::Eq, "expected `=` in `bind` declaration");
                self.parse_expr(ExprMode::FULL);
            }
            _ => {
                self.error(None, "expected identifier, pattern, or import path after `bind`");
                self.recover_to_top_item();
            }
        }

        self.complete(m, SyntaxKind::TopBindDecl);
    }

    /// `TopBindIdentTail ::= ':' TypeExpr '=' Expr | '=' Expr | '.' TopBindPathTail`
    fn parse_top_bind_ident_tail(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::Colon) => {
                self.bump();
                self.parse_type_expr();
                self.expect(TokenKind::Eq, "expected `=` after type annotation in `bind`");
                self.parse_expr(ExprMode::FULL);
            }
            Lookahead::Token(TokenKind::Eq) => {
                self.bump();
                self.parse_expr(ExprMode::FULL);
            }
            Lookahead::Token(TokenKind::Dot) => {
                self.bump();
                self.parse_top_bind_path_tail();
            }
            _ => {
                self.error(
                    None,
                    "expected `:`, `=`, or `.` after identifier in top-level `bind`",
                );
            }
        }
    }

    /// `TopBindPathTail ::= LowerIdent TopBindSubTail? | UpperIdent TopBindPathUpperTail? | '{' ImportItemList '}'`
    fn parse_top_bind_path_tail(&mut self) {
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                self.bump();
                self.parse_top_bind_sub_tail();
            }
            Lookahead::Token(TokenKind::UpperIdent) => {
                self.bump();
                self.parse_top_bind_path_upper_tail();
            }
            Lookahead::Token(TokenKind::LBrace) => {
                self.parse_import_item_list();
            }
            Lookahead::Token(TokenKind::Star) => {
                self.error(
                    Some(DiagCode::ESynWildcardImport),
                    "wildcard imports (`*`) are forbidden in Gift Core v1.0; list explicit names",
                );
                self.bump();
            }
            _ => {
                self.error(None, "expected module/item name or `{ ... }` after `.` in `bind`");
            }
        }
    }

    /// `TopBindSubTail ::= '.' TopBindPathTail | ':' LowerIdent | ε`
    fn parse_top_bind_sub_tail(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::Dot) => {
                self.bump();
                self.parse_top_bind_path_tail();
            }
            Lookahead::Token(TokenKind::Colon) => {
                self.bump();
                self.expect_lower_ident_like("expected lowercase alias after `:`");
            }
            _ => {}
        }
    }

    /// `TopBindBareUpperTail ::= ('.' UpperIdent)* CtorPatTail? TypeAnnotOpt '=' Expr`
    fn parse_top_bind_bare_upper_tail(&mut self) {
        while self.at(TokenKind::Dot) && self.nth(1) == Lookahead::Token(TokenKind::UpperIdent) {
            self.bump();
            self.bump();
        }
        if matches!(
            self.current(),
            Lookahead::Token(TokenKind::LParen | TokenKind::LBrace)
        ) {
            self.parse_ctor_pat_tail();
        }
        self.parse_type_annot_opt();
        self.expect(TokenKind::Eq, "expected `=` in top-level pattern `bind`");
        self.parse_expr(ExprMode::FULL);
    }

    /// `TopBindPathUpperTail ::= '.' UpperIdent ('.' UpperIdent)* CtorPatTail? TypeAnnotOpt '=' Expr | CtorPatTail TypeAnnotOpt '=' Expr | '=' Expr | ':' TypeExpr ('=' Expr)? | ε`
    fn parse_top_bind_path_upper_tail(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::Dot) => {
                while self.at(TokenKind::Dot) {
                    self.bump();
                    if self.at(TokenKind::Star) {
                        self.error(
                            Some(DiagCode::ESynWildcardImport),
                            "wildcard imports (`*`) are forbidden in Gift Core v1.0",
                        );
                        self.bump();
                        return;
                    }
                    self.expect(
                        TokenKind::UpperIdent,
                        "expected uppercase variant or type name",
                    );
                }
                if matches!(
                    self.current(),
                    Lookahead::Token(TokenKind::LParen | TokenKind::LBrace)
                ) {
                    self.parse_ctor_pat_tail();
                }
                self.parse_type_annot_opt();
                if self.eat(TokenKind::Eq) {
                    self.parse_expr(ExprMode::FULL);
                }
            }
            Lookahead::Token(TokenKind::LParen | TokenKind::LBrace) => {
                self.parse_ctor_pat_tail();
                self.parse_type_annot_opt();
                self.expect(
                    TokenKind::Eq,
                    "expected `=` after constructor pattern in `bind`",
                );
                self.parse_expr(ExprMode::FULL);
            }
            Lookahead::Token(TokenKind::Eq) => {
                self.bump();
                self.parse_expr(ExprMode::FULL);
            }
            Lookahead::Token(TokenKind::Colon) => {
                self.bump();
                self.parse_type_expr();
                if self.eat(TokenKind::Eq) {
                    self.parse_expr(ExprMode::FULL);
                }
            }
            _ => {}
        }
    }

    /// `'{' ImportItemList '}'`
    fn parse_import_item_list(&mut self) {
        let m = self.start();
        self.expect(TokenKind::LBrace, "expected `{`");
        while !self.at(TokenKind::RBrace) && !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at(TokenKind::RBrace) || self.at_eof() {
                break;
            }
            self.parse_import_item();
            if !self.eat(TokenKind::Comma) {
                self.eat_virtual_semis();
                if !self.at(TokenKind::RBrace) && !self.at_eof() {
                    self.error(None, "expected `,` or `}` in import list");
                }
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in import list");
            }
        }
        self.expect(TokenKind::RBrace, "expected `}` to close import list");
        self.complete(m, SyntaxKind::ImportList);
    }

    /// `ImportItem ::= LowerIdent (':' LowerIdent)? | UpperIdent (':' UpperIdent)?`
    fn parse_import_item(&mut self) {
        let m = self.start();
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                self.bump();
                if self.eat(TokenKind::Colon) {
                    self.expect_lower_ident_like("expected lowercase alias after `:`");
                }
            }
            Lookahead::Token(TokenKind::UpperIdent) => {
                self.bump();
                if self.eat(TokenKind::Colon) {
                    self.expect(TokenKind::UpperIdent, "expected uppercase alias after `:`");
                }
            }
            Lookahead::Token(TokenKind::Star) => {
                self.error(
                    Some(DiagCode::ESynWildcardImport),
                    "wildcard imports (`*`) are forbidden in Gift Core v1.0",
                );
                self.bump();
            }
            _ => {
                self.error(None, "expected import item identifier");
                if !self.at(TokenKind::Comma) && !self.at(TokenKind::RBrace) {
                    self.bump();
                }
            }
        }
        self.complete(m, SyntaxKind::ImportItem);
    }

    fn parse_type_annot_opt(&mut self) {
        if self.eat(TokenKind::Colon) {
            self.parse_type_expr();
        }
    }

    // -------------------------------------------------------------------------
    // 3. TypeDecl, RecordBody, SumBody, WireTag, DeriveClause
    // -------------------------------------------------------------------------

    /// `TypeDecl ::= 'type' UpperIdent TypeParamList? ('=' TypeBody | RecordBody) DeriveClause?`
    fn parse_type_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwType, "expected `type`");
        self.expect(TokenKind::UpperIdent, "expected uppercase type name");
        if self.at(TokenKind::Lt) {
            self.parse_type_param_list();
        }
        if self.eat(TokenKind::Eq) {
            self.parse_type_body();
        } else if self.at(TokenKind::LBrace) {
            self.parse_record_body();
        } else {
            self.error(None, "expected `=` or `{` in `type` declaration");
        }
        if self.at(TokenKind::KwBy) {
            self.parse_derive_clause();
        }
        self.complete(m, SyntaxKind::TypeDecl);
    }

    /// `TypeParamList ::= '<' TypeParam (',' TypeParam)* ','? '>'`
    fn parse_type_param_list(&mut self) {
        let m = self.start();
        self.expect(TokenKind::Lt, "expected `<`");
        while !self.at_gt_closing() && !self.at_eof() {
            let before = self.cursor_state();
            self.parse_type_param();
            if !self.eat(TokenKind::Comma) {
                break;
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in type parameter list");
            }
        }
        self.expect_gt_closing();
        self.complete(m, SyntaxKind::TypeParamList);
    }

    /// `TypeParam ::= UpperIdent TypeParamBound? ('=' TypeArg)?`
    fn parse_type_param(&mut self) {
        let m = self.start();
        self.expect(TokenKind::UpperIdent, "expected uppercase type parameter name");
        if self.eat(TokenKind::Colon) {
            self.parse_type_expr();
        } else if self.eat(TokenKind::KwBy) {
            self.parse_type_path();
            while self.eat(TokenKind::Plus) {
                self.parse_type_path();
            }
        }
        if self.eat(TokenKind::Eq) {
            self.parse_type_arg();
        }
        self.complete(m, SyntaxKind::TypeParam);
    }

    /// `TypeBody ::= '|' VariantItem ('|' VariantItem)* | '{' SumBody '}' | TypeExpr`
    fn parse_type_body(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::Pipe) => {
                let m = self.start();
                while self.eat(TokenKind::Pipe) {
                    let before = self.cursor_state();
                    self.parse_variant_item();
                    if self.cursor_state() == before {
                        break;
                    }
                }
                self.complete(m, SyntaxKind::SumBody);
            }
            Lookahead::Token(TokenKind::LBrace) => {
                self.parse_sum_body();
            }
            _ => {
                self.parse_type_expr();
            }
        }
    }

    /// `'{' SumBody '}'` where `SumBody ::= VS? '|' VariantItem SumBodyTail`
    fn parse_sum_body(&mut self) {
        let m = self.start();
        self.expect(TokenKind::LBrace, "expected `{`");
        self.eat_virtual_semis();
        while !self.at(TokenKind::RBrace) && !self.at_eof() {
            let before = self.cursor_state();
            if self.eat(TokenKind::Pipe) {
                self.parse_variant_item();
                self.eat_virtual_semis();
            } else {
                self.error(None, "expected `|` before sum type variant");
                self.bump();
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in sum type body");
            }
        }
        self.expect(TokenKind::RBrace, "expected `}` to close sum type body");
        self.complete(m, SyntaxKind::SumBody);
    }

    /// `RecordBody ::= '{' FieldList? '}'`
    fn parse_record_body(&mut self) {
        let m = self.start();
        self.expect(TokenKind::LBrace, "expected `{`");
        while !self.at(TokenKind::RBrace) && !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at(TokenKind::RBrace) || self.at_eof() {
                break;
            }
            self.parse_field_or_tombstone();
            let _ = self.eat(TokenKind::Comma);
            self.eat_virtual_semis();
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in record body");
            }
        }
        self.expect(TokenKind::RBrace, "expected `}` to close record body");
        self.complete(m, SyntaxKind::RecordBody);
    }

    /// `FieldOrTombstone ::= OuterDoc* (WireTag FieldAfterTag | LowerIdent ':' TypeExpr ('=' Expr)?)`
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
        if self.eat(TokenKind::Eq) {
            self.parse_expr(ExprMode::FULL);
        }
        self.complete(m, SyntaxKind::FieldDecl);
    }

    /// `VariantItem ::= OuterDoc* (WireTag VariantAfterTag | VariantPayload)`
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
            if self.eat(TokenKind::Underscore) {
                self.complete(m, SyntaxKind::VariantTombstone);
                return;
            }
        }
        self.expect(
            TokenKind::UpperIdent,
            "expected uppercase variant constructor name",
        );
        if self.at(TokenKind::LParen) {
            self.bump();
            self.parse_type_expr_list(TokenKind::RParen);
            self.expect(TokenKind::RParen, "expected `)` after variant payload types");
        } else if self.at(TokenKind::LBrace) {
            self.parse_record_body();
        }
        self.complete(m, SyntaxKind::VariantDecl);
    }

    /// `WireTag ::= '#' IntLit`
    fn parse_wire_tag(&mut self) {
        let m = self.start();
        self.expect(TokenKind::Hash, "expected `#`");
        self.expect(TokenKind::IntLit, "expected integer wire tag after `#`");
        self.complete(m, SyntaxKind::WireTag);
    }

    /// `DeriveClause ::= 'by' DeriveItem (',' DeriveItem)*`
    fn parse_derive_clause(&mut self) {
        let m = self.start();
        self.expect(TokenKind::KwBy, "expected `by`");
        self.parse_derive_item();
        while self.eat(TokenKind::Comma) {
            let before = self.cursor_state();
            self.parse_derive_item();
            if self.cursor_state() == before {
                break;
            }
        }
        self.complete(m, SyntaxKind::DeriveClause);
    }

    /// `DeriveItem ::= TypePath ('(' ArgList? ')')?`
    fn parse_derive_item(&mut self) {
        let m = self.start();
        self.parse_type_path();
        if self.at(TokenKind::LParen) {
            self.parse_arg_list();
        }
        self.complete(m, SyntaxKind::DeriveItem);
    }

    /// `TypePath ::= (LowerIdent '.')* UpperIdent`
    fn parse_type_path(&mut self) {
        let m = self.start();
        while self.at_lower_ident_like() && self.nth(1) == Lookahead::Token(TokenKind::Dot) {
            self.bump();
            self.bump();
        }
        self.expect(TokenKind::UpperIdent, "expected uppercase type name");
        self.complete(m, SyntaxKind::TypePath);
    }

    // -------------------------------------------------------------------------
    // 4. FnDecl, PortDecl, UnitDecl, Contracts (always / keep / never / check)
    // -------------------------------------------------------------------------

    /// `FnDecl ::= 'fn' LowerIdent TypeParamList? '(' ParamList? ')' ('->' TypeExpr)? EffectClause? (Block | '=' Expr)`
    fn parse_fn_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwFn, "expected `fn`");
        self.expect_lower_ident_like("expected function name");
        if self.at(TokenKind::Lt) {
            self.parse_type_param_list();
        }
        self.parse_param_list();
        if self.eat(TokenKind::Arrow) {
            self.parse_type_expr();
        }
        if self.at(TokenKind::KwBy) {
            self.parse_effect_clause();
        }
        // `break` / `continue` cannot cross a function boundary.
        let saved_loop_depth = self.loop_depth;
        self.loop_depth = 0;
        if self.at(TokenKind::LBrace) {
            self.parse_block();
        } else if self.eat(TokenKind::Eq) {
            self.parse_expr(ExprMode::FULL);
        } else {
            self.error(None, "expected `{ ... }` or `= expr` for function body");
        }
        self.loop_depth = saved_loop_depth;
        self.complete(m, SyntaxKind::FnDecl);
    }

    /// `'(' ParamList? ')'`
    fn parse_param_list(&mut self) {
        let m = self.start();
        self.expect(TokenKind::LParen, "expected `(` for parameter list");
        while !self.at(TokenKind::RParen) && !self.at_eof() {
            let before = self.cursor_state();
            self.parse_param();
            if !self.eat(TokenKind::Comma) {
                break;
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in parameter list");
            }
        }
        self.expect(TokenKind::RParen, "expected `)` to close parameter list");
        self.complete(m, SyntaxKind::ParamList);
    }

    /// `Param ::= LowerIdent ':' TypeExpr ('=' Expr)?`
    fn parse_param(&mut self) {
        let m = self.start();
        self.expect_lower_ident_like("expected parameter name");
        self.expect(TokenKind::Colon, "expected `:` after parameter name");
        self.parse_type_expr();
        if self.eat(TokenKind::Eq) {
            self.parse_expr(ExprMode::FULL);
        }
        self.complete(m, SyntaxKind::Param);
    }

    /// `EffectClause ::= 'by' TypePath (',' TypePath)*`
    fn parse_effect_clause(&mut self) {
        let m = self.start();
        self.expect(TokenKind::KwBy, "expected `by`");
        self.parse_type_path();
        while self.eat(TokenKind::Comma) {
            let before = self.cursor_state();
            self.parse_type_path();
            if self.cursor_state() == before {
                break;
            }
        }
        self.complete(m, SyntaxKind::EffectClause);
    }

    /// `PortDecl ::= 'port' UpperIdent TypeParamList? '{' PortMemberList? '}'`
    fn parse_port_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwPort, "expected `port`");
        self.expect(TokenKind::UpperIdent, "expected uppercase port name");
        if self.at(TokenKind::Lt) {
            self.parse_type_param_list();
        }
        self.expect(TokenKind::LBrace, "expected `{` for port body");
        while !self.at(TokenKind::RBrace) && !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at(TokenKind::RBrace) || self.at_eof() {
                break;
            }
            self.parse_port_member();
            self.eat_virtual_semis();
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in port body");
            }
        }
        self.expect(TokenKind::RBrace, "expected `}` to close port body");
        self.complete(m, SyntaxKind::PortDecl);
    }

    /// `PortMember ::= OuterDoc* 'fn' LowerIdent TypeParamList? '(' ParamList? ')' ('->' TypeExpr)? EffectClause?`
    fn parse_port_member(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwFn, "expected `fn` in port member declaration");
        self.expect_lower_ident_like("expected port method name");
        if self.at(TokenKind::Lt) {
            self.parse_type_param_list();
        }
        self.parse_param_list();
        if self.eat(TokenKind::Arrow) {
            self.parse_type_expr();
        }
        if self.at(TokenKind::KwBy) {
            self.parse_effect_clause();
        }
        self.complete(m, SyntaxKind::PortMember);
    }

    /// `UnitDecl ::= 'unit' UpperIdent ('=' TypeExpr)? DeriveClause?`
    fn parse_unit_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwUnit, "expected `unit`");
        self.expect(TokenKind::UpperIdent, "expected uppercase unit name");
        if self.eat(TokenKind::Eq) {
            self.parse_type_expr();
        }
        if self.at(TokenKind::KwBy) {
            self.parse_derive_clause();
        }
        self.complete(m, SyntaxKind::UnitDecl);
    }

    /// `AlwaysDecl | KeepDecl | NeverDecl ::= ('always' | 'keep' | 'never') LowerIdent? ':' Expr`
    fn parse_contract_decl(&mut self, node_kind: SyntaxKind) {
        let m = self.start_with_docs();
        self.bump();
        if self.at_lower_ident_like() {
            self.bump();
        }
        self.expect(TokenKind::Colon, "expected `:` in contract declaration");
        self.parse_expr(ExprMode::FULL);
        self.complete(m, node_kind);
    }

    /// `CheckDecl ::= 'check' LowerIdent? (Block | ':' Expr)`
    fn parse_check_decl(&mut self) {
        let m = self.start_with_docs();
        self.expect(TokenKind::KwCheck, "expected `check`");
        if self.at_lower_ident_like() {
            self.bump();
        }
        if self.at(TokenKind::LBrace) {
            self.parse_block();
        } else if self.eat(TokenKind::Colon) {
            self.parse_expr(ExprMode::FULL);
        } else {
            self.error(None, "expected `{ ... }` or `: expr` in `check` declaration");
        }
        self.complete(m, SyntaxKind::CheckDecl);
    }

    // -------------------------------------------------------------------------
    // 5. Blocks & Statements
    // -------------------------------------------------------------------------

    /// `Block ::= '{' BlockItemList? '}'`
    fn parse_block(&mut self) -> CompletedMarker {
        let m = self.start();
        if !self.enter_recursion() {
            return self.complete(m, SyntaxKind::Block);
        }
        self.expect(TokenKind::LBrace, "expected `{`");
        while !self.at(TokenKind::RBrace) && !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at(TokenKind::RBrace) || self.at_eof() {
                break;
            }
            self.parse_block_item();
            self.eat_virtual_semis();
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in block");
            }
        }
        self.expect(TokenKind::RBrace, "expected `}` to close block");
        self.leave_recursion();
        self.complete(m, SyntaxKind::Block)
    }

    /// `BlockItem ::= LocalBindStmt | FnDecl | AlwaysDecl | KeepDecl | NeverDecl | CheckDecl | ExprStmt`
    fn parse_block_item(&mut self) {
        match self.current() {
            Lookahead::Token(TokenKind::KwBind) => self.parse_local_bind_stmt(),
            Lookahead::Token(TokenKind::KwFn) => self.parse_fn_decl(),
            Lookahead::Token(TokenKind::KwAlways) => {
                self.parse_contract_decl(SyntaxKind::AlwaysDecl);
            }
            Lookahead::Token(TokenKind::KwKeep) => self.parse_contract_decl(SyntaxKind::KeepDecl),
            Lookahead::Token(TokenKind::KwNever) => {
                self.parse_contract_decl(SyntaxKind::NeverDecl);
            }
            Lookahead::Token(TokenKind::KwCheck) => self.parse_check_decl(),
            _ => {
                let m = self.start();
                if self.parse_expr(ExprMode::FULL).is_some() {
                    self.complete(m, SyntaxKind::ExprStmt);
                } else {
                    self.abandon(m);
                    self.error(None, "expected statement or expression");
                    self.recover_to_block_item();
                }
            }
        }
    }

    /// `LocalBindStmt ::= 'bind' Pattern TypeAnnotOpt '=' Expr`
    fn parse_local_bind_stmt(&mut self) {
        let m = self.start();
        self.expect(TokenKind::KwBind, "expected `bind`");
        self.parse_pattern();
        self.parse_type_annot_opt();
        self.expect(TokenKind::Eq, "expected `=` in `bind` statement");
        self.parse_expr(ExprMode::FULL);
        self.complete(m, SyntaxKind::LocalBindStmt);
    }

    // -------------------------------------------------------------------------
    // 6. Patterns (Left-Factored LL(1))
    // -------------------------------------------------------------------------

    /// `Pattern ::= LowerIdent PatternIdentTail? | UpperIdent ('.' UpperIdent)* CtorPatTail? | '_' | Literal | '(' PatternList? ')'`
    fn parse_pattern(&mut self) {
        if !self.enter_recursion() {
            return;
        }
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() => {
                let m = self.start();
                self.bump();
                if self.at(TokenKind::Dot) {
                    while self.eat(TokenKind::Dot) {
                        if self.at_lower_ident_like() {
                            self.bump();
                        } else if self.at(TokenKind::UpperIdent) {
                            self.bump();
                            while self.at(TokenKind::Dot)
                                && self.nth(1) == Lookahead::Token(TokenKind::UpperIdent)
                            {
                                self.bump();
                                self.bump();
                            }
                            break;
                        } else {
                            self.error(None, "expected identifier after `.` in pattern path");
                            break;
                        }
                    }
                    if matches!(
                        self.current(),
                        Lookahead::Token(TokenKind::LParen | TokenKind::LBrace)
                    ) {
                        self.parse_ctor_pat_tail();
                    }
                    self.complete(m, SyntaxKind::CtorPat);
                } else {
                    self.complete(m, SyntaxKind::IdentPat);
                }
            }
            Lookahead::Token(TokenKind::UpperIdent) => {
                let m = self.start();
                self.bump();
                while self.at(TokenKind::Dot)
                    && self.nth(1) == Lookahead::Token(TokenKind::UpperIdent)
                {
                    self.bump();
                    self.bump();
                }
                if matches!(
                    self.current(),
                    Lookahead::Token(TokenKind::LParen | TokenKind::LBrace)
                ) {
                    self.parse_ctor_pat_tail();
                }
                self.complete(m, SyntaxKind::CtorPat);
            }
            Lookahead::Token(TokenKind::Underscore) => {
                let m = self.start();
                self.bump();
                self.complete(m, SyntaxKind::WildcardPat);
            }
            Lookahead::Token(k) if is_literal_kind(k) => {
                let m = self.start();
                self.bump();
                self.complete(m, SyntaxKind::LiteralPat);
            }
            Lookahead::Token(TokenKind::Minus)
                if matches!(
                    self.nth(1),
                    Lookahead::Token(
                        TokenKind::IntLit
                            | TokenKind::DecLit
                            | TokenKind::FloatLit
                            | TokenKind::UnitLit
                    )
                ) =>
            {
                let m = self.start();
                self.bump();
                self.bump();
                self.complete(m, SyntaxKind::LiteralPat);
            }
            Lookahead::Token(TokenKind::LParen) => {
                self.parse_paren_pattern();
            }
            _ => {
                let m = self.start();
                self.error(None, "expected pattern");
                if !self.at_eof()
                    && !matches!(
                        self.current(),
                        Lookahead::VirtualSemi
                            | Lookahead::Token(
                                TokenKind::Eq
                                    | TokenKind::Arrow
                                    | TokenKind::Comma
                                    | TokenKind::RParen
                                    | TokenKind::RBrace
                                    | TokenKind::KwIn
                            )
                    )
                {
                    self.bump();
                }
                self.complete(m, SyntaxKind::Error);
            }
        }
        self.leave_recursion();
    }

    fn parse_paren_pattern(&mut self) {
        let m = self.start();
        self.expect(TokenKind::LParen, "expected `(`");
        while !self.at(TokenKind::RParen) && !self.at_eof() {
            let before = self.cursor_state();
            self.parse_pattern();
            if !self.eat(TokenKind::Comma) {
                break;
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in tuple pattern");
            }
        }
        self.expect(TokenKind::RParen, "expected `)` to close tuple pattern");
        self.complete(m, SyntaxKind::TuplePat);
    }

    /// `CtorPatTail ::= '(' PatternList? ')' | '{' FieldPatList? '}'`
    fn parse_ctor_pat_tail(&mut self) {
        if self.eat(TokenKind::LParen) {
            while !self.at(TokenKind::RParen) && !self.at_eof() {
                let before = self.cursor_state();
                self.parse_pattern();
                if !self.eat(TokenKind::Comma) {
                    break;
                }
                if self.cursor_state() == before {
                    self.bump_error_token("unexpected token in constructor pattern");
                }
            }
            self.expect(TokenKind::RParen, "expected `)` to close constructor pattern");
        } else if self.eat(TokenKind::LBrace) {
            while !self.at(TokenKind::RBrace) && !self.at_eof() {
                let before = self.cursor_state();
                self.eat_virtual_semis();
                if self.at(TokenKind::RBrace) || self.at_eof() {
                    break;
                }
                self.parse_field_pat();
                if !self.eat(TokenKind::Comma) {
                    self.eat_virtual_semis();
                    if !self.at(TokenKind::RBrace) {
                        break;
                    }
                }
                if self.cursor_state() == before {
                    self.bump_error_token("unexpected token in record pattern");
                }
            }
            self.expect(TokenKind::RBrace, "expected `}` to close record pattern");
        }
    }

    /// `FieldPat ::= LowerIdent (':' Pattern)?`
    fn parse_field_pat(&mut self) {
        let m = self.start();
        self.expect_lower_ident_like("expected field name in record pattern");
        if self.eat(TokenKind::Colon) {
            self.parse_pattern();
        }
        self.complete(m, SyntaxKind::FieldPat);
    }

    // -------------------------------------------------------------------------
    // 7. Type Expressions (Strict LL(1) with `>>` Splitting)
    // -------------------------------------------------------------------------

    /// `TypeExpr ::= TypePath ('<' TypeArgList '>')? '?'? | '[' TypeExpr ']' '?'? | '(' TypeExprList? ')' TypeParenTail`
    fn parse_type_expr(&mut self) {
        if !self.enter_recursion() {
            return;
        }
        let cp = self.checkpoint();
        match self.current() {
            Lookahead::Token(k) if k.is_lower_ident_like() || k == TokenKind::UpperIdent => {
                let m = self.start();
                self.parse_type_path();
                if self.at(TokenKind::Lt) {
                    self.parse_type_arg_list();
                }
                self.complete(m, SyntaxKind::TypeExpr);
                if self.eat(TokenKind::Question) {
                    let opt = self.start_at(cp);
                    self.complete(opt, SyntaxKind::OptionalType);
                }
            }
            Lookahead::Token(TokenKind::LBracket) => {
                let m = self.start();
                self.bump();
                self.parse_type_expr();
                self.expect(TokenKind::RBracket, "expected `]` to close slice type");
                self.complete(m, SyntaxKind::SliceType);
                if self.eat(TokenKind::Question) {
                    let opt = self.start_at(cp);
                    self.complete(opt, SyntaxKind::OptionalType);
                }
            }
            Lookahead::Token(TokenKind::LParen) => {
                let m = self.start();
                self.bump();
                self.parse_type_expr_list(TokenKind::RParen);
                self.expect(TokenKind::RParen, "expected `)` in type expression");
                if self.eat(TokenKind::Arrow) {
                    if self.eat(TokenKind::LBrace) {
                        self.parse_type_path_list(TokenKind::RBrace);
                        self.expect(TokenKind::RBrace, "expected `}` to close effect row");
                    }
                    self.parse_type_expr();
                    self.complete(m, SyntaxKind::FnType);
                } else {
                    self.complete(m, SyntaxKind::TupleType);
                    if self.eat(TokenKind::Question) {
                        let opt = self.start_at(cp);
                        self.complete(opt, SyntaxKind::OptionalType);
                    }
                }
            }
            _ => {
                let m = self.start();
                self.error(None, "expected type expression");
                self.complete(m, SyntaxKind::Error);
            }
        }
        self.leave_recursion();
    }

    fn parse_type_expr_list(&mut self, closing: TokenKind) {
        while !self.at(closing) && !self.at_eof() {
            let before = self.cursor_state();
            self.parse_type_expr();
            if !self.eat(TokenKind::Comma) {
                break;
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in type list");
            }
        }
    }

    fn parse_type_path_list(&mut self, closing: TokenKind) {
        while !self.at(closing) && !self.at_eof() {
            let before = self.cursor_state();
            self.parse_type_path();
            if !self.eat(TokenKind::Comma) {
                break;
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in effect type path list");
            }
        }
    }

    /// `'<' TypeArgList '>'`
    fn parse_type_arg_list(&mut self) {
        let m = self.start();
        self.expect(TokenKind::Lt, "expected `<`");
        while !self.at_gt_closing() && !self.at_eof() {
            let before = self.cursor_state();
            self.parse_type_arg();
            if !self.eat(TokenKind::Comma) {
                break;
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in type argument list");
            }
        }
        self.expect_gt_closing();
        self.complete(m, SyntaxKind::TypeArgList);
    }

    /// `TypeArg ::= TypeExpr | IntLit`
    fn parse_type_arg(&mut self) {
        if self.at(TokenKind::IntLit) {
            self.bump();
        } else {
            self.parse_type_expr();
        }
    }

    // -------------------------------------------------------------------------
    // 8. 18-Level Pratt Expression Parser + BreakNoBlock Disambiguation
    // -------------------------------------------------------------------------

    fn parse_expr(&mut self, mode: ExprMode) -> Option<CompletedMarker> {
        self.parse_expr_bp(0, mode).map(|o| o.marker)
    }

    /// Core 18-level Pratt expression loop (binding powers `1..=36`).
    fn parse_expr_bp(&mut self, min_bp: u8, mode: ExprMode) -> Option<ExprOutcome> {
        if !self.enter_recursion() {
            return None;
        }

        let cp = self.checkpoint();
        let Some(mut lhs) = self.parse_nud(mode) else {
            self.leave_recursion();
            return None;
        };

        // Track the binding power of the immediately preceding non-associative operator
        // at this loop level so `a = b = c`, `a == b == c`, `a < b < c`, `a..b..c` are
        // rejected deterministically while preserving lossless recovery.
        let mut last_non_assoc_bp: Option<u8> = None;

        loop {
            let before = self.cursor_state();
            let Lookahead::Token(op) = self.current() else {
                break;
            };

            // Level 18: Postfix operators (`.`, `(`, `[`, `?`).
            if let Some(l_bp) = postfix_binding_power(op) {
                if l_bp < min_bp {
                    break;
                }
                lhs = self.parse_postfix(cp, lhs);
                last_non_assoc_bp = None;
                if self.cursor_state() == before {
                    break;
                }
                continue;
            }

            // Record/struct literal postfix `UpperPath { field: expr, ... }`
            // strictly suppressed when `!mode.allow_struct_lit` (`ExprNoStruct`).
            if op == TokenKind::LBrace && mode.allow_struct_lit && lhs.can_precede_struct_lit {
                if 35 < min_bp {
                    break;
                }
                lhs = self.parse_struct_expr_postfix(cp);
                last_non_assoc_bp = None;
                if self.cursor_state() == before {
                    break;
                }
                continue;
            }

            // Zero-surface-debt check: macro invocation `ident!(...)` / `ident![...]` / `ident!{...}`.
            if op == TokenKind::Bang
                && matches!(
                    self.nth(1),
                    Lookahead::Token(TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace)
                )
            {
                let m = self.start_at(cp);
                self.error(
                    Some(DiagCode::ESynNoMacro),
                    "macros (`ident!(...)`) are forbidden in Gift Core v1.0; use `by Path(...)` derives",
                );
                self.bump();
                self.skip_balanced_group();
                lhs = ExprOutcome {
                    marker: self.complete(m, SyntaxKind::Error),
                    can_precede_struct_lit: false,
                };
                if self.cursor_state() == before {
                    break;
                }
                continue;
            }

            // Levels 2..=16: Infix binary / assignment / pipe / range / coalesce operators.
            let Some((l_bp, r_bp, assoc)) = infix_binding_power(op) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }

            if assoc == Assoc::NonAssoc && last_non_assoc_bp == Some(l_bp) {
                if l_bp == 2 {
                    self.error(
                        Some(DiagCode::ESynChainAssign),
                        "chained assignment is forbidden in Gift Core v1.0",
                    );
                } else {
                    self.error(
                        None,
                        "chained non-associative operator is forbidden; add parentheses",
                    );
                }
            }

            let m = self.start_at(cp);
            self.bump();

            let rhs_min_bp = match assoc {
                Assoc::NonAssoc => r_bp.saturating_add(1),
                Assoc::Left | Assoc::Right => r_bp,
            };

            if self.parse_expr_bp(rhs_min_bp, mode).is_none() {
                self.error(None, "expected expression after operator");
            }

            let node_kind = match op {
                TokenKind::Eq
                | TokenKind::PlusEq
                | TokenKind::MinusEq
                | TokenKind::StarEq
                | TokenKind::SlashEq
                | TokenKind::PercentEq
                | TokenKind::AmpEq
                | TokenKind::PipeEq
                | TokenKind::CaretEq
                | TokenKind::ShlEq
                | TokenKind::ShrEq => SyntaxKind::AssignExpr,
                TokenKind::PipeGt => SyntaxKind::PipeExpr,
                TokenKind::DotDot | TokenKind::DotDotEq => SyntaxKind::RangeExpr,
                TokenKind::QuestionQuestion => SyntaxKind::CoalesceExpr,
                _ => SyntaxKind::BinaryExpr,
            };

            lhs = ExprOutcome {
                marker: self.complete(m, node_kind),
                can_precede_struct_lit: false,
            };
            last_non_assoc_bp = if assoc == Assoc::NonAssoc {
                Some(l_bp)
            } else {
                None
            };

            if self.cursor_state() == before {
                break;
            }
        }

        self.leave_recursion();
        Some(lhs)
    }

    /// Parses prefix (`nud`) and primary expressions.
    fn parse_nud(&mut self, mode: ExprMode) -> Option<ExprOutcome> {
        let Lookahead::Token(kind) = self.current() else {
            return None;
        };

        match kind {
            // Level 1 prefix: LambdaExpr (`|| Expr` or `|params| Expr`)
            TokenKind::PipePipe | TokenKind::Pipe => Some(ExprOutcome {
                marker: self.parse_lambda_expr(mode),
                can_precede_struct_lit: false,
            }),

            // Level 1 prefix: BreakExpr / BreakNoBlock
            TokenKind::KwBreak => Some(ExprOutcome {
                marker: self.parse_break_expr(mode),
                can_precede_struct_lit: false,
            }),

            // Level 17 prefix unary: `-`, `!`, `~` (`(_, 33)`)
            TokenKind::Minus | TokenKind::Bang | TokenKind::Tilde => {
                let m = self.start();
                self.bump();
                if self.parse_expr_bp(33, mode).is_none() {
                    self.error(None, "expected expression after unary operator");
                }
                Some(ExprOutcome {
                    marker: self.complete(m, SyntaxKind::UnaryExpr),
                    can_precede_struct_lit: false,
                })
            }

            // Plain literals
            k if is_literal_kind(k) => {
                let m = self.start();
                self.bump();
                Some(ExprOutcome {
                    marker: self.complete(m, SyntaxKind::LiteralExpr),
                    can_precede_struct_lit: false,
                })
            }

            // Interpolated string `"hello {expr} world {expr2}!"`
            TokenKind::StringStart => Some(ExprOutcome {
                marker: self.parse_interpolated_string(),
                can_precede_struct_lit: false,
            }),

            // LowerIdent (and contextual keywords `in`, `by` used as ordinary identifiers)
            k if k.is_lower_ident_like() => {
                let m = self.start();
                self.bump();
                Some(ExprOutcome {
                    marker: self.complete(m, SyntaxKind::PathExpr),
                    can_precede_struct_lit: false,
                })
            }

            // UpperIdent (can precede a struct/record literal `Point { x: 1 }`)
            TokenKind::UpperIdent => {
                let m = self.start();
                self.bump();
                Some(ExprOutcome {
                    marker: self.complete(m, SyntaxKind::PathExpr),
                    can_precede_struct_lit: true,
                })
            }

            // Block expression (disallowed directly as `BreakNoBlock` operand when `!mode.allow_block_expr`)
            TokenKind::LBrace => {
                if !mode.allow_block_expr {
                    return None;
                }
                Some(ExprOutcome {
                    marker: self.parse_block(),
                    can_precede_struct_lit: false,
                })
            }

            // Control-flow & domain expressions
            TokenKind::KwWhen => Some(ExprOutcome {
                marker: self.parse_when_expr(),
                can_precede_struct_lit: false,
            }),
            TokenKind::KwMatch => Some(ExprOutcome {
                marker: self.parse_match_expr(),
                can_precede_struct_lit: false,
            }),
            TokenKind::KwFor => Some(ExprOutcome {
                marker: self.parse_for_expr(),
                can_precede_struct_lit: false,
            }),
            TokenKind::KwWithin => Some(ExprOutcome {
                marker: self.parse_within_expr(),
                can_precede_struct_lit: false,
            }),
            TokenKind::KwDecide => Some(ExprOutcome {
                marker: self.parse_decide_expr(),
                can_precede_struct_lit: false,
            }),
            TokenKind::KwContinue => Some(ExprOutcome {
                marker: self.parse_continue_expr(),
                can_precede_struct_lit: false,
            }),

            // Grouping / Tuple `'(' ExprList? ')'` (resets ExprMode to FULL)
            TokenKind::LParen => Some(ExprOutcome {
                marker: self.parse_paren_or_tuple_expr(),
                can_precede_struct_lit: false,
            }),

            // Array literal `'[' ExprList? ']'` (resets ExprMode to FULL)
            TokenKind::LBracket => Some(ExprOutcome {
                marker: self.parse_array_expr(),
                can_precede_struct_lit: false,
            }),

            _ => None,
        }
    }

    /// Parses an interpolated string sequence: `StringStart Expr (StringMid Expr)* StringEnd`.
    fn parse_interpolated_string(&mut self) -> CompletedMarker {
        let m = self.start();
        self.bump(); // StringStart
        loop {
            let before = self.cursor_state();
            if self.parse_expr(ExprMode::FULL).is_none() {
                self.error(None, "expected expression inside string interpolation");
            }
            if self.eat(TokenKind::StringMid) {
                if self.cursor_state() == before {
                    break;
                }
                continue;
            }
            if self.eat(TokenKind::StringEnd) {
                break;
            }
            self.error(None, "unterminated string interpolation");
            break;
        }
        self.complete(m, SyntaxKind::LiteralExpr)
    }

    /// Parses a Level-18 postfix operation (`.field`, `.UpperIdent`, `.0`, `.<T>`, `(args)`, `[idx]`, `?`).
    fn parse_postfix(&mut self, cp: usize, lhs: ExprOutcome) -> ExprOutcome {
        let m = self.start_at(cp);
        match self.current() {
            Lookahead::Token(TokenKind::Dot) => {
                self.bump();
                match self.current() {
                    Lookahead::Token(TokenKind::Lt) => {
                        self.parse_type_arg_list();
                        ExprOutcome {
                            marker: self.complete(m, SyntaxKind::TypeAppExpr),
                            can_precede_struct_lit: lhs.can_precede_struct_lit,
                        }
                    }
                    Lookahead::Token(k) if k.is_lower_ident_like() => {
                        self.bump();
                        ExprOutcome {
                            marker: self.complete(m, SyntaxKind::FieldExpr),
                            can_precede_struct_lit: false,
                        }
                    }
                    Lookahead::Token(TokenKind::UpperIdent) => {
                        self.bump();
                        ExprOutcome {
                            marker: self.complete(m, SyntaxKind::FieldExpr),
                            can_precede_struct_lit: true,
                        }
                    }
                    Lookahead::Token(TokenKind::IntLit) => {
                        self.bump();
                        ExprOutcome {
                            marker: self.complete(m, SyntaxKind::FieldExpr),
                            can_precede_struct_lit: false,
                        }
                    }
                    _ => {
                        self.error(
                            None,
                            "expected field name, variant name, tuple index, or `<TypeArgs>` after `.`",
                        );
                        ExprOutcome {
                            marker: self.complete(m, SyntaxKind::FieldExpr),
                            can_precede_struct_lit: false,
                        }
                    }
                }
            }
            Lookahead::Token(TokenKind::LParen) => {
                self.parse_arg_list();
                ExprOutcome {
                    marker: self.complete(m, SyntaxKind::CallExpr),
                    can_precede_struct_lit: false,
                }
            }
            Lookahead::Token(TokenKind::LBracket) => {
                self.bump();
                if self.parse_expr(ExprMode::FULL).is_none() {
                    self.error(None, "expected index expression");
                }
                self.expect(
                    TokenKind::RBracket,
                    "expected `]` to close index expression",
                );
                ExprOutcome {
                    marker: self.complete(m, SyntaxKind::IndexExpr),
                    can_precede_struct_lit: false,
                }
            }
            Lookahead::Token(TokenKind::Question) => {
                self.bump();
                ExprOutcome {
                    marker: self.complete(m, SyntaxKind::TryExpr),
                    can_precede_struct_lit: false,
                }
            }
            _ => {
                self.abandon(m);
                lhs
            }
        }
    }

    /// Parses a record/struct literal postfix `{ field: expr, ... }` when `allow_struct_lit` is enabled.
    fn parse_struct_expr_postfix(&mut self, cp: usize) -> ExprOutcome {
        let m = self.start_at(cp);
        self.expect(TokenKind::LBrace, "expected `{`");
        while !self.at(TokenKind::RBrace) && !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at(TokenKind::RBrace) || self.at_eof() {
                break;
            }
            let fm = self.start();
            self.expect_lower_ident_like("expected field name in record literal");
            if self.eat(TokenKind::Colon) && self.parse_expr(ExprMode::FULL).is_none() {
                self.error(None, "expected field value expression");
            }
            self.complete(fm, SyntaxKind::StructFieldInit);
            if !self.eat(TokenKind::Comma) {
                self.eat_virtual_semis();
                if !self.at(TokenKind::RBrace) {
                    break;
                }
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in record literal");
            }
        }
        self.expect(TokenKind::RBrace, "expected `}` to close record literal");
        ExprOutcome {
            marker: self.complete(m, SyntaxKind::StructExpr),
            can_precede_struct_lit: false,
        }
    }

    /// `'(' ArgList? ')'` with left-factored named arg (`LowerIdent ':' Expr`) vs positional `Expr`.
    fn parse_arg_list(&mut self) {
        let m = self.start();
        self.expect(TokenKind::LParen, "expected `(`");
        while !self.at(TokenKind::RParen) && !self.at_eof() {
            let before = self.cursor_state();
            let am = self.start();
            if self.at_lower_ident_like() && self.nth(1) == Lookahead::Token(TokenKind::Colon) {
                self.bump();
                self.bump();
                if self.parse_expr(ExprMode::FULL).is_none() {
                    self.error(None, "expected expression after `:` in named argument");
                }
            } else if self.parse_expr(ExprMode::FULL).is_none() {
                self.error(None, "expected argument expression");
            }
            self.complete(am, SyntaxKind::Arg);
            if !self.eat(TokenKind::Comma) {
                break;
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in argument list");
            }
        }
        self.expect(TokenKind::RParen, "expected `)` to close argument list");
        self.complete(m, SyntaxKind::ArgList);
    }

    /// `LambdaExpr ::= '||' Expr | '|' LambdaParamList? '|' Expr`
    fn parse_lambda_expr(&mut self, mode: ExprMode) -> CompletedMarker {
        let m = self.start();
        if self.eat(TokenKind::PipePipe) {
            // Zero-parameter lambda `|| expr`.
        } else {
            self.expect(TokenKind::Pipe, "expected `|` to start lambda parameter list");
            let pm = self.start();
            while !self.at(TokenKind::Pipe) && !self.at_eof() {
                let before = self.cursor_state();
                let lm = self.start();
                self.expect_lower_ident_like("expected lambda parameter name");
                if self.eat(TokenKind::Colon) {
                    self.parse_type_expr();
                }
                self.complete(lm, SyntaxKind::LambdaParam);
                if !self.eat(TokenKind::Comma) {
                    break;
                }
                if self.cursor_state() == before {
                    self.bump_error_token("unexpected token in lambda parameter list");
                }
            }
            self.complete(pm, SyntaxKind::LambdaParamList);
            self.expect(TokenKind::Pipe, "expected `|` to close lambda parameter list");
        }
        // `break` / `continue` cannot cross a closure boundary.
        let saved_loop_depth = self.loop_depth;
        self.loop_depth = 0;
        if self.parse_expr_bp(1, mode).is_none() {
            self.error(None, "expected lambda body expression");
        }
        self.loop_depth = saved_loop_depth;
        self.complete(m, SyntaxKind::LambdaExpr)
    }

    /// `WhenExpr ::= 'when' ExprNoStruct Block ('else' (WhenExpr | Block))?`
    fn parse_when_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::KwWhen, "expected `when`");
        if self.parse_expr(ExprMode::NO_STRUCT).is_none() {
            self.error(None, "expected condition expression after `when`");
        }
        self.parse_block();
        if self.at(TokenKind::KwElse) {
            let em = self.start();
            self.bump();
            if self.at(TokenKind::KwWhen) {
                self.parse_when_expr();
            } else {
                self.parse_block();
            }
            self.complete(em, SyntaxKind::ElseClause);
        }
        self.complete(m, SyntaxKind::WhenExpr)
    }

    /// `MatchExpr ::= 'match' ExprNoStruct '{' MatchArmList? '}'`
    fn parse_match_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::KwMatch, "expected `match`");
        if self.parse_expr(ExprMode::NO_STRUCT).is_none() {
            self.error(None, "expected scrutinee expression after `match`");
        }
        self.expect(TokenKind::LBrace, "expected `{` for `match` arms");
        while !self.at(TokenKind::RBrace) && !self.at_eof() {
            let before = self.cursor_state();
            self.eat_virtual_semis();
            if self.at(TokenKind::RBrace) || self.at_eof() {
                break;
            }
            self.parse_match_arm();
            let _ = self.eat(TokenKind::Comma);
            self.eat_virtual_semis();
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in `match` expression");
            }
        }
        self.expect(TokenKind::RBrace, "expected `}` to close `match` expression");
        self.complete(m, SyntaxKind::MatchExpr)
    }

    /// `MatchArm ::= Pattern (VS? 'when' Expr)? '->' Expr`
    fn parse_match_arm(&mut self) {
        let m = self.start();
        self.parse_pattern();
        if self.at_vs() && self.nth(1) == Lookahead::Token(TokenKind::KwWhen) {
            self.bump();
        }
        if self.eat(TokenKind::KwWhen) && self.parse_expr(ExprMode::FULL).is_none() {
            self.error(None, "expected guard expression after `when`");
        }
        self.expect(TokenKind::Arrow, "expected `->` in `match` arm");
        if self.parse_expr(ExprMode::FULL).is_none() {
            self.error(None, "expected body expression in `match` arm");
        }
        self.complete(m, SyntaxKind::MatchArm);
    }

    /// `ForExpr ::= 'for' Pattern 'in' ExprNoStruct Block`
    fn parse_for_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::KwFor, "expected `for`");
        self.parse_pattern();
        self.expect(TokenKind::KwIn, "expected `in` after `for` loop pattern");
        if self.parse_expr(ExprMode::NO_STRUCT).is_none() {
            self.error(None, "expected iterable expression after `in`");
        }
        self.loop_depth += 1;
        self.parse_block();
        self.loop_depth = self.loop_depth.saturating_sub(1);
        self.complete(m, SyntaxKind::ForExpr)
    }

    /// `WithinExpr ::= 'within' ExprNoStruct Block`
    fn parse_within_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::KwWithin, "expected `within`");
        if self.parse_expr(ExprMode::NO_STRUCT).is_none() {
            self.error(None, "expected budget expression after `within`");
        }
        self.parse_block();
        self.complete(m, SyntaxKind::WithinExpr)
    }

    /// `DecideExpr ::= 'decide' StringLit?`
    fn parse_decide_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::KwDecide, "expected `decide`");
        let _ = self.eat(TokenKind::StringLit);
        self.complete(m, SyntaxKind::DecideExpr)
    }

    /// `BreakExpr ::= 'break' Expr?` / `BreakNoBlock ::= 'break' ExprNoBlock?`
    fn parse_break_expr(&mut self, mode: ExprMode) -> CompletedMarker {
        let m = self.start();
        if self.loop_depth == 0 {
            self.error(
                Some(DiagCode::ESynLoopCtrlOutside),
                "`break` is only allowed inside a `for` loop body",
            );
        }
        self.expect(TokenKind::KwBreak, "expected `break`");
        if self.can_start_expr(mode) {
            let _ = self.parse_expr_bp(1, mode);
        }
        self.complete(m, SyntaxKind::BreakExpr)
    }

    /// `ContinueExpr ::= 'continue'`
    fn parse_continue_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        if self.loop_depth == 0 {
            self.error(
                Some(DiagCode::ESynLoopCtrlOutside),
                "`continue` is only allowed inside a `for` loop body",
            );
        }
        self.expect(TokenKind::KwContinue, "expected `continue`");
        self.complete(m, SyntaxKind::ContinueExpr)
    }

    /// `'(' ExprList? ')'` -> `ParenExpr` (single expression without trailing comma) or `TupleExpr`.
    fn parse_paren_or_tuple_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::LParen, "expected `(`");
        let mut count = 0usize;
        let mut saw_comma = false;
        while !self.at(TokenKind::RParen) && !self.at_eof() {
            let before = self.cursor_state();
            if self.parse_expr(ExprMode::FULL).is_none() {
                self.error(None, "expected expression");
            }
            count += 1;
            if self.eat(TokenKind::Comma) {
                saw_comma = true;
            } else {
                break;
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in parenthesized expression");
            }
        }
        self.expect(TokenKind::RParen, "expected `)`");
        let kind = if count == 1 && !saw_comma {
            SyntaxKind::ParenExpr
        } else {
            SyntaxKind::TupleExpr
        };
        self.complete(m, kind)
    }

    /// `'[' ExprList? ']'`
    fn parse_array_expr(&mut self) -> CompletedMarker {
        let m = self.start();
        self.expect(TokenKind::LBracket, "expected `[`");
        while !self.at(TokenKind::RBracket) && !self.at_eof() {
            let before = self.cursor_state();
            if self.parse_expr(ExprMode::FULL).is_none() {
                self.error(None, "expected expression in array literal");
            }
            if !self.eat(TokenKind::Comma) {
                break;
            }
            if self.cursor_state() == before {
                self.bump_error_token("unexpected token in array literal");
            }
        }
        self.expect(TokenKind::RBracket, "expected `]` to close array literal");
        self.complete(m, SyntaxKind::ArrayExpr)
    }

    /// Returns `true` if the current token can start an expression under `mode`.
    /// Enforces `BreakNoBlock` by rejecting `{` when `!mode.allow_block_expr`.
    fn can_start_expr(&self, mode: ExprMode) -> bool {
        match self.current() {
            Lookahead::Token(
                TokenKind::IntLit
                | TokenKind::DecLit
                | TokenKind::FloatLit
                | TokenKind::UnitLit
                | TokenKind::StringLit
                | TokenKind::StringStart
                | TokenKind::KwTrue
                | TokenKind::KwFalse
                | TokenKind::LowerIdent
                | TokenKind::KwIn
                | TokenKind::KwBy
                | TokenKind::UpperIdent
                | TokenKind::KwWhen
                | TokenKind::KwMatch
                | TokenKind::KwFor
                | TokenKind::KwWithin
                | TokenKind::KwDecide
                | TokenKind::KwBreak
                | TokenKind::KwContinue
                | TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::PipePipe
                | TokenKind::Pipe
                | TokenKind::Minus
                | TokenKind::Bang
                | TokenKind::Tilde,
            ) => true,
            Lookahead::Token(TokenKind::LBrace) => mode.allow_block_expr,
            _ => false,
        }
    }

    /// Skips a balanced `(...)`, `[...]`, or `{...}` group during macro error recovery.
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

/// Returns `true` for non-interpolated literal token kinds.
const fn is_literal_kind(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::IntLit
            | TokenKind::DecLit
            | TokenKind::FloatLit
            | TokenKind::UnitLit
            | TokenKind::StringLit
            | TokenKind::KwTrue
            | TokenKind::KwFalse
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spec_end_to_end_example_losslessly() {
        let src = r#"//! Order settlement module.
/// Order lifecycle state machine.
type OrderState = {
  | #1 Pending
  | #2 Paid(Decimal<2>)
  | #3 : _
} by Eq, Codec

port Ledger {
  fn commit(s: OrderState) -> Outcome4
}

unit Millis = Int by Eq

fn settle(s: OrderState, cap: Ledger) -> Outcome4 by Ledger {
  always chk: s != OrderState.Pending
  within GasBudget(1000) {
    cap.commit(s)
  }
}
"#;
        let res = parse(src);
        assert!(
            res.is_ok(),
            "expected zero errors, got diags={:?} lex={:?}",
            res.diagnostics,
            res.lex_errors
        );
        assert_eq!(res.cst.text(), src);
        assert_eq!(res.cst.kind(), SyntaxKind::SourceFile);
    }

    #[test]
    fn pratt_18_level_precedence_and_non_assoc_chain_assign() {
        // Pipe binds tighter than `??`, range binds tighter than pipe, unary tighter than mul, postfix tighter than unary.
        let src = r#"fn f(a: Int, b: Int) -> Int {
  bind x = 0..10 |> sum ?? 42
  bind y = -a.b(1, k: 2)[0]? + 3 * 4
  bind z = |v: Int| v + 1
  bind w = || 99
  always p: a == b ==> a <= b
  x + y + z(w())
}
"#;
        let res = parse(src);
        assert!(
            res.is_ok(),
            "unexpected errors: diags={:?} lex={:?}",
            res.diagnostics,
            res.lex_errors
        );
        assert_eq!(res.cst.text(), src);

        // Chained assignment MUST trigger E-SYN-CHAIN-ASSIGN.
        let chain = "fn bad() {\n  a = b = c\n}\n";
        let res_chain = parse(chain);
        assert!(
            res_chain
                .diagnostics
                .iter()
                .any(|d| d.code == Some(DiagCode::ESynChainAssign)),
            "expected E-SYN-CHAIN-ASSIGN, got {:?}",
            res_chain.diagnostics
        );
        assert_eq!(res_chain.cst.text(), chain);
    }

    #[test]
    fn break_no_block_and_expr_no_struct_disambiguation() {
        let src = r#"fn loops(items: [Int], cond: Bool) -> Int? {
  for x in items {
    when cond {
      break x
    } else {
      continue
    }
  }
  for x in items {
    when break {
      x
    }
  }
  match Status {
    Status.Ok(v) when v > 0 -> v
    _ -> decide "handle remaining"
  }
}
"#;
        let res = parse(src);
        assert!(
            res.is_ok(),
            "unexpected errors: diags={:?} lex={:?}",
            res.diagnostics,
            res.lex_errors
        );
        assert_eq!(res.cst.text(), src);
    }

    #[test]
    fn loop_control_outside_for_emits_diagnostic() {
        let src = "fn outside() {\n  break 1\n  continue\n}\n";
        let res = parse(src);
        let loop_errs = res
            .diagnostics
            .iter()
            .filter(|d| d.code == Some(DiagCode::ESynLoopCtrlOutside))
            .count();
        assert_eq!(loop_errs, 2, "expected 2 loop-outside errors: {:?}", res.diagnostics);
        assert_eq!(res.cst.text(), src);
    }

    #[test]
    fn generic_shr_splitting_stays_lossless() {
        let src = "type Nested = Map<Str, Vec<Option<Array<U8, 32>>>>\nfn g(x: Int) -> Int = x.<Vec<Option<Int>>>()\n";
        let res = parse(src);
        assert!(
            res.is_ok(),
            "unexpected errors on nested generics: diags={:?} lex={:?}",
            res.diagnostics,
            res.lex_errors
        );
        assert_eq!(res.cst.text(), src);
    }

    #[test]
    fn wildcard_import_rejected_and_lossless() {
        let src = "bind std.io.*\nbind std.fmt.{ Display, * }\n";
        let res = parse(src);
        let wildcard_errs = res
            .diagnostics
            .iter()
            .filter(|d| d.code == Some(DiagCode::ESynWildcardImport))
            .count();
        assert_eq!(wildcard_errs, 2, "expected 2 wildcard errors: {:?}", res.diagnostics);
        assert_eq!(res.cst.text(), src);
    }

    #[test]
    fn adversarial_garbage_never_panics_or_loops_and_is_lossless() {
        let cases = [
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
        ];
        for src in cases {
            let res = parse(src);
            assert_eq!(
                res.cst.text(),
                src,
                "lossless roundtrip failed on adversarial input: {src:?}"
            );
        }
    }
}
