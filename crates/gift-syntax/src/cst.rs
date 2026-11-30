//! Lossless Concrete Syntax Tree (CST), `SyntaxKind`, event-stream replay, and dual sinks
//! (`CstSink` and `UpqSink`) for Gift Core v1.0 (`gift-syntax`).
//!
//! Implements Section 6 of `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md` in pure safe Rust
//! with zero external crate dependencies:
//! - [`SyntaxKind`]: `#[repr(u16)]` tag covering root, items, statements, expressions,
//!   types, patterns, tokens, trivia, and error/tombstone sentinels.
//! - [`ParseEvent`]: flat event stream supporting `forward_parent` hoisting (Pratt /
//!   postfix / binary expression wrapping without backtracking allocations).
//! - [`SyntaxSink`]: dual-sink trait consumed by both [`CstSink`] and [`UpqSink`].
//! - [`CstNode`] / [`CstElement`] / [`CstToken`] / [`CstSink`]: lossless Rowan-equivalent
//!   tree builder guaranteeing `root.text() == original_source` byte-for-byte.
//! - [`UpqSink`]: fast-path structural lowering collector recording lowered item/stmt/expr
//!   counts, `GFTSPAN1`-compatible `(u32, u32)` spine spans, and diagnostics.

use std::fmt::{self, Write as _};

/// Byte-offset half-open range `[start, end)` within a Gift source file (`GFTSPAN1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TextRange {
    /// Inclusive start byte offset.
    pub start: u32,
    /// Exclusive end byte offset.
    pub end: u32,
}

impl TextRange {
    /// Creates a new byte range `[start, end)`.
    #[must_use]
    pub const fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    /// Creates an empty range at `offset`.
    #[must_use]
    pub const fn empty(offset: u32) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    /// Returns the byte length `end - start`.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` if `start == end`.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }
}

impl fmt::Display for TextRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.start, self.end)
    }
}

/// Complete `#[repr(u16)]` syntax kind table for Gift Core v1.0 tokens and CST nodes.
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyntaxKind {
    // --- Special / Sentinels ---
    /// Recovered syntax error node or invalid token.
    Error = 0,
    /// Placeholder event consumed during `forward_parent` resolution.
    Tombstone = 1,
    /// End-of-file sentinel token.
    Eof = 2,
    /// Zero-width synthetic statement terminator emitted by the ASI machine.
    VirtualSemi = 3,

    // --- Trivia Tokens ---
    /// Horizontal whitespace (` `, `\t`).
    Whitespace = 10,
    /// Line break (`\n` or `\r\n`).
    Newline = 11,
    /// Ordinary line comment (`// ...`).
    LineComment = 12,
    /// Outer doc comment (`/// ...`).
    OuterDocComment = 13,
    /// Inner module doc comment (`//! ...`).
    InnerDocComment = 14,

    // --- Identifiers & Literals ---
    /// `[a-z][A-Za-z0-9_]*` or `_[a-z0-9][A-Za-z0-9_]*`.
    LowerIdent = 20,
    /// `[A-Z][A-Za-z0-9_]*` or `_[A-Z][A-Za-z0-9_]*`.
    UpperIdent = 21,
    /// Single `_` wildcard / discard / wire-tag tombstone.
    Underscore = 22,
    /// Integer literal (`IntLit`).
    IntLit = 23,
    /// Decimal literal (`DecLit`).
    DecLit = 24,
    /// Unit-suffixed numeric literal (`UnitLit`, e.g. `50ms`).
    UnitLit = 25,
    /// String literal (`StringLit`).
    StringLit = 26,

    // --- 17 Global Frozen Keywords ---
    KwType = 40,
    KwFn = 41,
    KwPort = 42,
    KwUnit = 43,
    KwBind = 44,
    KwAlways = 45,
    KwKeep = 46,
    KwNever = 47,
    KwWhen = 48,
    KwElse = 49,
    KwCheck = 50,
    KwMatch = 51,
    KwFor = 52,
    KwDecide = 53,
    KwTrue = 54,
    KwFalse = 55,
    KwWithin = 56,

    // --- 2 Contextual Keywords ---
    KwIn = 57,
    KwBy = 58,

    // --- 2 Loop-Only Keywords ---
    KwBreak = 59,
    KwContinue = 60,

    // --- Delimiters & Punctuation ---
    LParen = 70,
    RParen = 71,
    LBracket = 72,
    RBracket = 73,
    LBrace = 74,
    RBrace = 75,
    Comma = 76,
    Colon = 77,
    Dot = 78,
    DotDot = 79,
    DotDotEq = 80,
    Hash = 81,
    Question = 82,
    QuestionQuestion = 83,
    Arrow = 84,
    PipeGt = 85,
    FatImplies = 86,
    FatIff = 87,

    // --- Operators ---
    Eq = 90,
    EqEq = 91,
    BangEq = 92,
    Lt = 93,
    LtEq = 94,
    Gt = 95,
    GtEq = 96,
    Plus = 97,
    Minus = 98,
    Star = 99,
    Slash = 100,
    Percent = 101,
    Bang = 102,
    Tilde = 103,
    Amp = 104,
    AmpAmp = 105,
    Pipe = 106,
    PipePipe = 107,
    Caret = 108,
    Shl = 109,
    Shr = 110,
    PlusEq = 111,
    MinusEq = 112,
    StarEq = 113,
    SlashEq = 114,
    PercentEq = 115,
    AmpEq = 116,
    PipeEq = 117,
    CaretEq = 118,
    ShlEq = 119,
    ShrEq = 120,

    // --- Root & Top-Level Item Nodes ---
    /// Compilation unit root (`SourceFile`).
    SourceFile = 200,
    TopBindDecl = 201,
    ImportList = 202,
    ImportItem = 203,
    TypeDecl = 204,
    TypeParamList = 205,
    TypeParam = 206,
    RecordBody = 207,
    SumBody = 208,
    FieldDecl = 209,
    FieldTombstone = 210,
    VariantDecl = 211,
    VariantTombstone = 212,
    WireTag = 213,
    DeriveClause = 214,
    DeriveItem = 215,
    FnDecl = 216,
    ParamList = 217,
    Param = 218,
    EffectClause = 219,
    PortDecl = 220,
    PortMember = 221,
    UnitDecl = 222,
    AlwaysDecl = 223,
    KeepDecl = 224,
    NeverDecl = 225,
    CheckDecl = 226,

    // --- Statement & Block Nodes ---
    Block = 250,
    LocalBindStmt = 251,
    ExprStmt = 252,

    // --- Expression Nodes ---
    LiteralExpr = 300,
    PathExpr = 301,
    ParenExpr = 302,
    TupleExpr = 303,
    ArrayExpr = 304,
    StructExpr = 305,
    StructFieldInit = 306,
    UnaryExpr = 307,
    BinaryExpr = 308,
    AssignExpr = 309,
    PipeExpr = 310,
    RangeExpr = 311,
    CoalesceExpr = 312,
    CallExpr = 313,
    ArgList = 314,
    Arg = 315,
    FieldExpr = 316,
    IndexExpr = 317,
    TryExpr = 318,
    TypeAppExpr = 319,
    LambdaExpr = 320,
    LambdaParamList = 321,
    LambdaParam = 322,
    WhenExpr = 323,
    ElseClause = 324,
    MatchExpr = 325,
    MatchArm = 326,
    ForExpr = 327,
    WithinExpr = 328,
    DecideExpr = 329,
    BreakExpr = 330,
    ContinueExpr = 331,

    // --- Type Nodes ---
    TypePath = 400,
    TypeExpr = 401,
    TypeArgList = 402,
    SliceType = 403,
    TupleType = 404,
    FnType = 405,
    OptionalType = 406,

    // --- Pattern Nodes ---
    WildcardPat = 450,
    IdentPat = 451,
    LiteralPat = 452,
    TuplePat = 453,
    CtorPat = 454,
    FieldPat = 455,
}

impl SyntaxKind {
    /// Returns the raw `u16` discriminant.
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self as u16
    }

    /// Returns `true` for trivia tokens (`Whitespace`, `Newline`, and all comment kinds).
    #[must_use]
    pub const fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::Whitespace
                | Self::Newline
                | Self::LineComment
                | Self::OuterDocComment
                | Self::InnerDocComment
        )
    }

    /// Returns `true` for ignorable trivia dropped by [`UpqSink`] (`Whitespace`, `Newline`, `LineComment`).
    #[must_use]
    pub const fn is_ignorable_trivia(self) -> bool {
        matches!(self, Self::Whitespace | Self::Newline | Self::LineComment)
    }

    /// Returns `true` for composite interior CST node kinds (including `Error`).
    #[must_use]
    pub const fn is_node(self) -> bool {
        self.as_u16() >= 200 || matches!(self, Self::Error)
    }

    /// Returns `true` for top-level declaration item kinds.
    #[must_use]
    pub const fn is_item(self) -> bool {
        matches!(
            self,
            Self::TopBindDecl
                | Self::TypeDecl
                | Self::FnDecl
                | Self::PortDecl
                | Self::UnitDecl
                | Self::AlwaysDecl
                | Self::KeepDecl
                | Self::NeverDecl
                | Self::CheckDecl
        )
    }

    /// Returns `true` for statement kinds.
    #[must_use]
    pub const fn is_stmt(self) -> bool {
        matches!(self, Self::LocalBindStmt | Self::ExprStmt)
    }

    /// Returns `true` for expression node kinds.
    #[must_use]
    pub const fn is_expr(self) -> bool {
        let code = self.as_u16();
        code >= 300 && code < 400
    }

    /// Returns `true` for type node kinds.
    #[must_use]
    pub const fn is_type(self) -> bool {
        let code = self.as_u16();
        code >= 400 && code < 450
    }

    /// Returns `true` for pattern node kinds.
    #[must_use]
    pub const fn is_pattern(self) -> bool {
        self.as_u16() >= 450
    }
}

/// Linear event emitted by the event-stream parser to drive [`SyntaxSink`] implementations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseEvent {
    /// Opens a syntax node.
    ///
    /// If `forward_parent` is `Some(offset)` (a positive relative index delta into the
    /// event buffer), the target `StartNode` event at `current_idx + offset` is hoisted
    /// to wrap this node before it starts. Chained `forward_parent` links are supported.
    StartNode {
        /// Node kind to open.
        kind: SyntaxKind,
        /// Optional relative forward offset to a wrapping parent `StartNode`.
        forward_parent: Option<u32>,
    },
    /// Closes the most recently opened syntax node.
    FinishNode,
    /// Emits a token consuming `text_len` bytes from the source cursor.
    Token {
        /// Token kind.
        kind: SyntaxKind,
        /// Byte length of this token in the source text (`0` for `VirtualSemi` / `Eof`).
        text_len: u32,
    },
    /// Records a parse diagnostic at the current source offset.
    Error {
        /// Human-readable diagnostic message.
        msg: String,
    },
}

/// Dual-sink trait driven by [`replay_events`] (implemented by [`CstSink`] and [`UpqSink`]).
pub trait SyntaxSink {
    /// Opens a composite node of `kind`.
    fn start_node(&mut self, kind: SyntaxKind);
    /// Appends a leaf token of `kind` with exact source slice `text`.
    fn token(&mut self, kind: SyntaxKind, text: &str);
    /// Closes the most recently opened composite node.
    fn finish_node(&mut self);
    /// Records a diagnostic message at the current position.
    fn error(&mut self, msg: &str);
}

/// Replays a `ParseEvent` slice against `source` into any [`SyntaxSink`] without mutating
/// the event slice, allowing one event stream to drive both [`CstSink`] and [`UpqSink`].
///
/// Resolves `forward_parent` chains iteratively with bounds and cycle guards so even
/// malformed event streams cannot panic or loop infinitely.
pub fn replay_events<S: SyntaxSink>(events: &[ParseEvent], source: &str, sink: &mut S) {
    let mut consumed = vec![false; events.len()];
    let mut cursor: usize = 0;
    let mut forward_kinds: Vec<SyntaxKind> = Vec::new();

    for idx in 0..events.len() {
        if consumed[idx] {
            continue;
        }
        match &events[idx] {
            ParseEvent::StartNode {
                kind: SyntaxKind::Tombstone,
                ..
            } => {}
            ParseEvent::StartNode {
                kind,
                forward_parent,
            } => {
                forward_kinds.clear();
                forward_kinds.push(*kind);

                let mut cur_idx = idx;
                let mut next_delta = *forward_parent;
                while let Some(delta) = next_delta {
                    if delta == 0 {
                        break;
                    }
                    let Some(target_idx) = cur_idx.checked_add(delta as usize) else {
                        break;
                    };
                    if target_idx >= events.len() || consumed[target_idx] {
                        break;
                    }
                    consumed[target_idx] = true;
                    match &events[target_idx] {
                        ParseEvent::StartNode {
                            kind: parent_kind,
                            forward_parent: parent_fp,
                        } => {
                            if *parent_kind != SyntaxKind::Tombstone {
                                forward_kinds.push(*parent_kind);
                            }
                            cur_idx = target_idx;
                            next_delta = *parent_fp;
                        }
                        _ => break,
                    }
                }

                for &node_kind in forward_kinds.iter().rev() {
                    sink.start_node(node_kind);
                }
            }
            ParseEvent::FinishNode => {
                sink.finish_node();
            }
            ParseEvent::Token { kind, text_len } => {
                let len = *text_len as usize;
                let end = cursor.saturating_add(len).min(source.len());
                let slice = source.get(cursor..end).unwrap_or("");
                cursor = end;
                sink.token(*kind, slice);
            }
            ParseEvent::Error { msg } => {
                sink.error(msg);
            }
        }
    }
}

/// Diagnostic captured by [`CstSink`] or [`UpqSink`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxDiagnostic {
    /// Byte offset in the source file where the diagnostic was emitted.
    pub offset: u32,
    /// Diagnostic message.
    pub message: String,
}

/// Lossless leaf token in a Concrete Syntax Tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstToken {
    kind: SyntaxKind,
    text: String,
    range: TextRange,
}

impl CstToken {
    /// Creates a new `CstToken`.
    #[must_use]
    pub fn new(kind: SyntaxKind, text: impl Into<String>, range: TextRange) -> Self {
        Self {
            kind,
            text: text.into(),
            range,
        }
    }

    /// Returns this token's [`SyntaxKind`].
    #[must_use]
    pub const fn kind(&self) -> SyntaxKind {
        self.kind
    }

    /// Returns this token's exact source text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns this token's byte range in the source file.
    #[must_use]
    pub const fn text_range(&self) -> TextRange {
        self.range
    }
}

/// Child element of a [`CstNode`]: either a nested [`CstNode`] or a leaf [`CstToken`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CstElement {
    /// Interior syntax node.
    Node(CstNode),
    /// Leaf syntax token.
    Token(CstToken),
}

impl CstElement {
    /// Returns the element's [`SyntaxKind`].
    #[must_use]
    pub const fn kind(&self) -> SyntaxKind {
        match self {
            Self::Node(n) => n.kind(),
            Self::Token(t) => t.kind(),
        }
    }

    /// Returns the element's byte range.
    #[must_use]
    pub const fn text_range(&self) -> TextRange {
        match self {
            Self::Node(n) => n.text_range(),
            Self::Token(t) => t.text_range(),
        }
    }

    /// Returns `Some(&CstNode)` if this element is a node.
    #[must_use]
    pub const fn as_node(&self) -> Option<&CstNode> {
        match self {
            Self::Node(n) => Some(n),
            Self::Token(_) => None,
        }
    }

    /// Returns `Some(&CstToken)` if this element is a token.
    #[must_use]
    pub const fn as_token(&self) -> Option<&CstToken> {
        match self {
            Self::Node(_) => None,
            Self::Token(t) => Some(t),
        }
    }
}

/// Lossless interior node in a Concrete Syntax Tree (Rowan-equivalent in pure safe Rust).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstNode {
    kind: SyntaxKind,
    range: TextRange,
    children: Vec<CstElement>,
}

impl CstNode {
    /// Returns this node's [`SyntaxKind`].
    #[must_use]
    pub const fn kind(&self) -> SyntaxKind {
        self.kind
    }

    /// Returns this node's byte range `[start, end)`.
    #[must_use]
    pub const fn text_range(&self) -> TextRange {
        self.range
    }

    /// Returns direct child elements (both nodes and tokens) in source order.
    #[must_use]
    pub fn children(&self) -> &[CstElement] {
        &self.children
    }

    /// Returns an iterator over direct child nodes (skipping direct leaf tokens).
    pub fn child_nodes(&self) -> impl Iterator<Item = &CstNode> {
        self.children.iter().filter_map(CstElement::as_node)
    }

    /// Returns a depth-first preorder iterator over all descendant [`CstToken`]s.
    #[must_use]
    pub fn tokens(&self) -> CstTokenIter<'_> {
        CstTokenIter {
            stack: vec![self.children.as_slice()],
        }
    }

    /// Reconstructs the exact source text covered by this node byte-for-byte.
    #[must_use]
    pub fn text(&self) -> String {
        let mut buf = String::with_capacity(self.range.len() as usize);
        for tok in self.tokens() {
            buf.push_str(tok.text());
        }
        buf
    }

    /// Formats a Rowan-style indented debug dump of the subtree.
    #[must_use]
    pub fn dump_tree(&self) -> String {
        let mut out = String::new();
        self.write_tree(&mut out, 0);
        out
    }

    fn write_tree(&self, out: &mut String, indent: usize) {
        for _ in 0..indent {
            out.push_str("  ");
        }
        let _ = writeln!(out, "{:?}@{}", self.kind, self.range);
        for child in &self.children {
            match child {
                CstElement::Node(node) => node.write_tree(out, indent + 1),
                CstElement::Token(tok) => {
                    for _ in 0..=indent {
                        out.push_str("  ");
                    }
                    let _ = writeln!(out, "{:?}@{} {:?}", tok.kind, tok.range, tok.text);
                }
            }
        }
    }
}

/// Depth-first preorder iterator over all [`CstToken`]s under a [`CstNode`].
#[derive(Debug)]
pub struct CstTokenIter<'a> {
    stack: Vec<&'a [CstElement]>,
}

impl<'a> Iterator for CstTokenIter<'a> {
    type Item = &'a CstToken;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(slice) = self.stack.last_mut() {
            if let Some((first, rest)) = slice.split_first() {
                *slice = rest;
                match first {
                    CstElement::Token(tok) => return Some(tok),
                    CstElement::Node(node) => {
                        if !node.children.is_empty() {
                            self.stack.push(node.children.as_slice());
                        }
                    }
                }
            } else {
                self.stack.pop();
            }
        }
        None
    }
}

#[derive(Debug)]
struct OpenCstNode {
    kind: SyntaxKind,
    start: u32,
    children: Vec<CstElement>,
}

/// Lossless CST builder implementing [`SyntaxSink`].
///
/// Guarantees `root.text() == original_source` byte-for-byte when driven by a complete
/// token stream (including trivia and recovered `SyntaxKind::Error` subtrees).
#[derive(Debug, Default)]
pub struct CstSink {
    stack: Vec<OpenCstNode>,
    completed: Vec<CstElement>,
    offset: u32,
    diagnostics: Vec<SyntaxDiagnostic>,
}

impl CstSink {
    /// Creates an empty `CstSink`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns accumulated syntax diagnostics.
    #[must_use]
    pub fn diagnostics(&self) -> &[SyntaxDiagnostic] {
        &self.diagnostics
    }

    /// Finalizes the CST and returns `(root, diagnostics)`.
    ///
    /// Any unclosed nodes left on the stack (for example after truncated input) are
    /// closed gracefully at the current offset so no tokens are ever lost.
    #[must_use]
    pub fn finish(mut self) -> (CstNode, Vec<SyntaxDiagnostic>) {
        while !self.stack.is_empty() {
            self.finish_node();
        }
        let root = if self.completed.len() == 1 {
            match self.completed.pop() {
                Some(CstElement::Node(node)) => node,
                Some(other) => CstNode {
                    kind: SyntaxKind::SourceFile,
                    range: TextRange::new(0, self.offset),
                    children: vec![other],
                },
                None => CstNode {
                    kind: SyntaxKind::SourceFile,
                    range: TextRange::empty(0),
                    children: Vec::new(),
                },
            }
        } else {
            CstNode {
                kind: SyntaxKind::SourceFile,
                range: TextRange::new(0, self.offset),
                children: self.completed,
            }
        };
        (root, self.diagnostics)
    }

    fn push_element(&mut self, elem: CstElement) {
        if let Some(parent) = self.stack.last_mut() {
            parent.children.push(elem);
        } else {
            self.completed.push(elem);
        }
    }
}

impl SyntaxSink for CstSink {
    fn start_node(&mut self, kind: SyntaxKind) {
        self.stack.push(OpenCstNode {
            kind,
            start: self.offset,
            children: Vec::new(),
        });
    }

    fn token(&mut self, kind: SyntaxKind, text: &str) {
        let start = self.offset;
        let len = u32::try_from(text.len()).unwrap_or(u32::MAX);
        let end = start.saturating_add(len);
        self.offset = end;

        let tok = CstToken::new(kind, text, TextRange::new(start, end));
        self.push_element(CstElement::Token(tok));
    }

    fn finish_node(&mut self) {
        if let Some(open) = self.stack.pop() {
            let node = CstNode {
                kind: open.kind,
                range: TextRange::new(open.start, self.offset),
                children: open.children,
            };
            self.push_element(CstElement::Node(node));
        }
    }

    fn error(&mut self, msg: &str) {
        self.diagnostics.push(SyntaxDiagnostic {
            offset: self.offset,
            message: msg.to_string(),
        });
    }
}

/// Compact 16-byte spine entry recorded by [`UpqSink`] (`GFTSPAN1` byte offsets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpqSpineEntry {
    /// Syntax kind of this lowered node.
    pub kind: SyntaxKind,
    /// Optional index of the parent entry in the spine buffer (`u32::MAX` for root).
    pub parent: u32,
    /// Inclusive start byte offset in source.
    pub start: u32,
    /// Exclusive end byte offset in source.
    pub end: u32,
}

/// Sentinel parent index for root [`UpqSpineEntry`] records.
pub const UPQ_NO_PARENT: u32 = u32::MAX;

/// Aggregate structural lowering counts collected by [`UpqSink`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UpqCounts {
    /// Number of lowered top-level declaration items (`FnDecl`, `TypeDecl`, etc.).
    pub items: usize,
    /// Number of lowered statements (`LocalBindStmt`, `ExprStmt`).
    pub stmts: usize,
    /// Number of lowered expressions (`BinaryExpr`, `CallExpr`, etc.).
    pub exprs: usize,
    /// Number of lowered type nodes.
    pub types: usize,
    /// Number of lowered pattern nodes.
    pub patterns: usize,
    /// Number of non-ignorable tokens observed.
    pub tokens: usize,
    /// Number of `SyntaxKind::Error` nodes observed.
    pub error_nodes: usize,
}

/// Fast-path structural lowering collector implementing [`SyntaxSink`].
///
/// Drops ignorable trivia (`Whitespace`, `Newline`, `LineComment`) from its spine while
/// preserving exact source byte spans, structural counts, and diagnostics alongside [`CstSink`].
#[derive(Debug, Default)]
pub struct UpqSink {
    spine: Vec<UpqSpineEntry>,
    open_indices: Vec<u32>,
    offset: u32,
    counts: UpqCounts,
    diagnostics: Vec<SyntaxDiagnostic>,
}

impl UpqSink {
    /// Creates an empty `UpqSink`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the collected structural counts.
    #[must_use]
    pub const fn counts(&self) -> UpqCounts {
        self.counts
    }

    /// Returns the lowered spine entries.
    #[must_use]
    pub fn spine(&self) -> &[UpqSpineEntry] {
        &self.spine
    }

    /// Returns all diagnostics recorded during lowering.
    #[must_use]
    pub fn diagnostics(&self) -> &[SyntaxDiagnostic] {
        &self.diagnostics
    }
}

impl SyntaxSink for UpqSink {
    fn start_node(&mut self, kind: SyntaxKind) {
        if kind.is_item() {
            self.counts.items += 1;
        } else if kind.is_stmt() {
            self.counts.stmts += 1;
        } else if kind.is_expr() {
            self.counts.exprs += 1;
        } else if kind.is_type() {
            self.counts.types += 1;
        } else if kind.is_pattern() {
            self.counts.patterns += 1;
        } else if kind == SyntaxKind::Error {
            self.counts.error_nodes += 1;
        }

        let parent = self.open_indices.last().copied().unwrap_or(UPQ_NO_PARENT);
        let idx = u32::try_from(self.spine.len()).unwrap_or(u32::MAX);
        self.spine.push(UpqSpineEntry {
            kind,
            parent,
            start: self.offset,
            end: self.offset,
        });
        self.open_indices.push(idx);
    }

    fn token(&mut self, kind: SyntaxKind, text: &str) {
        let len = u32::try_from(text.len()).unwrap_or(u32::MAX);
        self.offset = self.offset.saturating_add(len);
        if !kind.is_ignorable_trivia() && kind != SyntaxKind::Eof {
            self.counts.tokens += 1;
        }
    }

    fn finish_node(&mut self) {
        if let Some(idx) = self.open_indices.pop()
            && let Some(entry) = self.spine.get_mut(idx as usize) {
                entry.end = self.offset;
            }
    }

    fn error(&mut self, msg: &str) {
        self.diagnostics.push(SyntaxDiagnostic {
            offset: self.offset,
            message: msg.to_string(),
        });
    }
}

/// Combinator that forwards every [`SyntaxSink`] call to two underlying sinks in a single pass.
#[derive(Debug)]
pub struct DualSink<'a, A: SyntaxSink, B: SyntaxSink> {
    first: &'a mut A,
    second: &'a mut B,
}

impl<'a, A: SyntaxSink, B: SyntaxSink> DualSink<'a, A, B> {
    /// Wraps two mutable sinks so one `replay_events` pass populates both.
    #[must_use]
    pub fn new(first: &'a mut A, second: &'a mut B) -> Self {
        Self { first, second }
    }
}

impl<A: SyntaxSink, B: SyntaxSink> SyntaxSink for DualSink<'_, A, B> {
    fn start_node(&mut self, kind: SyntaxKind) {
        self.first.start_node(kind);
        self.second.start_node(kind);
    }

    fn token(&mut self, kind: SyntaxKind, text: &str) {
        self.first.token(kind, text);
        self.second.token(kind, text);
    }

    fn finish_node(&mut self) {
        self.first.finish_node();
        self.second.finish_node();
    }

    fn error(&mut self, msg: &str) {
        self.first.error(msg);
        self.second.error(msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok_event(kind: SyntaxKind, text: &str) -> ParseEvent {
        ParseEvent::Token {
            kind,
            text_len: u32::try_from(text.len()).expect("token fits in u32"),
        }
    }

    #[test]
    fn lossless_roundtrip_and_dual_sink_counts() {
        // Source with doc comment, line comment, whitespace, and newlines.
        let source = "/// Adds two numbers\nfn add(a: Int) = a + 1 // trailing\n";
        let events = vec![
            ParseEvent::StartNode {
                kind: SyntaxKind::SourceFile,
                forward_parent: None,
            },
            ParseEvent::StartNode {
                kind: SyntaxKind::FnDecl,
                forward_parent: None,
            },
            tok_event(SyntaxKind::OuterDocComment, "/// Adds two numbers"),
            tok_event(SyntaxKind::Newline, "\n"),
            tok_event(SyntaxKind::KwFn, "fn"),
            tok_event(SyntaxKind::Whitespace, " "),
            tok_event(SyntaxKind::LowerIdent, "add"),
            ParseEvent::StartNode {
                kind: SyntaxKind::ParamList,
                forward_parent: None,
            },
            tok_event(SyntaxKind::LParen, "("),
            ParseEvent::StartNode {
                kind: SyntaxKind::Param,
                forward_parent: None,
            },
            tok_event(SyntaxKind::LowerIdent, "a"),
            tok_event(SyntaxKind::Colon, ":"),
            tok_event(SyntaxKind::Whitespace, " "),
            ParseEvent::StartNode {
                kind: SyntaxKind::TypeExpr,
                forward_parent: None,
            },
            tok_event(SyntaxKind::UpperIdent, "Int"),
            ParseEvent::FinishNode,
            ParseEvent::FinishNode,
            tok_event(SyntaxKind::RParen, ")"),
            ParseEvent::FinishNode,
            tok_event(SyntaxKind::Whitespace, " "),
            tok_event(SyntaxKind::Eq, "="),
            tok_event(SyntaxKind::Whitespace, " "),
            ParseEvent::StartNode {
                kind: SyntaxKind::BinaryExpr,
                forward_parent: None,
            },
            ParseEvent::StartNode {
                kind: SyntaxKind::PathExpr,
                forward_parent: None,
            },
            tok_event(SyntaxKind::LowerIdent, "a"),
            ParseEvent::FinishNode,
            tok_event(SyntaxKind::Whitespace, " "),
            tok_event(SyntaxKind::Plus, "+"),
            tok_event(SyntaxKind::Whitespace, " "),
            ParseEvent::StartNode {
                kind: SyntaxKind::LiteralExpr,
                forward_parent: None,
            },
            tok_event(SyntaxKind::IntLit, "1"),
            ParseEvent::FinishNode,
            ParseEvent::FinishNode,
            tok_event(SyntaxKind::Whitespace, " "),
            tok_event(SyntaxKind::LineComment, "// trailing"),
            tok_event(SyntaxKind::Newline, "\n"),
            ParseEvent::Token {
                kind: SyntaxKind::VirtualSemi,
                text_len: 0,
            },
            ParseEvent::FinishNode, // FnDecl
            ParseEvent::FinishNode, // SourceFile
        ];

        let mut cst_sink = CstSink::new();
        let mut upq_sink = UpqSink::new();
        let mut dual = DualSink::new(&mut cst_sink, &mut upq_sink);
        replay_events(&events, source, &mut dual);

        let (root, cst_diags) = cst_sink.finish();
        assert!(cst_diags.is_empty());
        assert_eq!(root.kind(), SyntaxKind::SourceFile);
        assert_eq!(root.text_range(), TextRange::new(0, source.len() as u32));
        // Lossless byte-for-byte guarantee.
        assert_eq!(root.text(), source);
        assert_eq!(root.children().len(), 1);
        assert!(root.tokens().count() > 10);

        let dump = root.dump_tree();
        assert!(dump.contains("SourceFile@0.."));
        assert!(dump.contains("FnDecl@0.."));
        assert!(dump.contains("BinaryExpr@"));

        // Verify UpqSink structural counts alongside CstSink.
        let counts = upq_sink.counts();
        assert_eq!(counts.items, 1); // FnDecl
        assert_eq!(counts.exprs, 3); // BinaryExpr, PathExpr, LiteralExpr
        assert_eq!(counts.types, 1); // TypeExpr
        assert_eq!(counts.error_nodes, 0);
        assert!(upq_sink.diagnostics().is_empty());
        assert_eq!(upq_sink.spine()[0].kind, SyntaxKind::SourceFile);
        assert_eq!(upq_sink.spine()[0].parent, UPQ_NO_PARENT);
        assert_eq!(upq_sink.spine()[0].end, source.len() as u32);
    }

    #[test]
    fn forward_parent_chain_resolution() {
        // Parse `a.b()` using Pratt/postfix forward_parent hoisting:
        // Event 1 opens PathExpr -> forward_parent(+3) -> FieldExpr -> forward_parent(+3) -> CallExpr.
        let source = "a.b()";
        let events = vec![
            // 0
            ParseEvent::StartNode {
                kind: SyntaxKind::SourceFile,
                forward_parent: None,
            },
            // 1: PathExpr wrapped by FieldExpr at index 4 (+3)
            ParseEvent::StartNode {
                kind: SyntaxKind::PathExpr,
                forward_parent: Some(3),
            },
            // 2
            tok_event(SyntaxKind::LowerIdent, "a"),
            // 3: closes PathExpr
            ParseEvent::FinishNode,
            // 4: FieldExpr wrapped by CallExpr at index 7 (+3)
            ParseEvent::StartNode {
                kind: SyntaxKind::FieldExpr,
                forward_parent: Some(3),
            },
            // 5
            tok_event(SyntaxKind::Dot, "."),
            // 6
            tok_event(SyntaxKind::LowerIdent, "b"),
            // 7: CallExpr (outermost wrapper)
            ParseEvent::StartNode {
                kind: SyntaxKind::CallExpr,
                forward_parent: None,
            },
            // 8: closes FieldExpr
            ParseEvent::FinishNode,
            // 9
            tok_event(SyntaxKind::LParen, "("),
            // 10
            tok_event(SyntaxKind::RParen, ")"),
            // 11: closes CallExpr
            ParseEvent::FinishNode,
            // 12: closes SourceFile
            ParseEvent::FinishNode,
        ];

        let mut cst_sink = CstSink::new();
        replay_events(&events, source, &mut cst_sink);
        let (root, diags) = cst_sink.finish();
        assert!(diags.is_empty());
        assert_eq!(root.text(), source);

        let call = root.children()[0]
            .as_node()
            .expect("root child should be CallExpr");
        assert_eq!(call.kind(), SyntaxKind::CallExpr);
        assert_eq!(call.text(), "a.b()");

        let field = call.children()[0]
            .as_node()
            .expect("CallExpr child 0 should be FieldExpr");
        assert_eq!(field.kind(), SyntaxKind::FieldExpr);
        assert_eq!(field.text(), "a.b");

        let path = field.children()[0]
            .as_node()
            .expect("FieldExpr child 0 should be PathExpr");
        assert_eq!(path.kind(), SyntaxKind::PathExpr);
        assert_eq!(path.text(), "a");
    }

    #[test]
    fn error_node_and_diagnostics_preservation() {
        let source = "bind x = ; 42";
        let events = vec![
            ParseEvent::StartNode {
                kind: SyntaxKind::SourceFile,
                forward_parent: None,
            },
            ParseEvent::StartNode {
                kind: SyntaxKind::LocalBindStmt,
                forward_parent: None,
            },
            tok_event(SyntaxKind::KwBind, "bind"),
            tok_event(SyntaxKind::Whitespace, " "),
            tok_event(SyntaxKind::LowerIdent, "x"),
            tok_event(SyntaxKind::Whitespace, " "),
            tok_event(SyntaxKind::Eq, "="),
            tok_event(SyntaxKind::Whitespace, " "),
            ParseEvent::StartNode {
                kind: SyntaxKind::Error,
                forward_parent: None,
            },
            ParseEvent::Error {
                msg: "E-LEX-NO-SEMI: explicit semicolons are forbidden".into(),
            },
            tok_event(SyntaxKind::Error, ";"),
            ParseEvent::FinishNode, // Error
            tok_event(SyntaxKind::Whitespace, " "),
            ParseEvent::StartNode {
                kind: SyntaxKind::LiteralExpr,
                forward_parent: None,
            },
            tok_event(SyntaxKind::IntLit, "42"),
            ParseEvent::FinishNode, // LiteralExpr
            ParseEvent::FinishNode, // LocalBindStmt
            ParseEvent::FinishNode, // SourceFile
        ];

        let mut cst_sink = CstSink::new();
        let mut upq_sink = UpqSink::new();
        let mut dual = DualSink::new(&mut cst_sink, &mut upq_sink);
        replay_events(&events, source, &mut dual);

        let (root, cst_diags) = cst_sink.finish();
        // Even with syntax errors, CST remains 100% lossless byte-for-byte.
        assert_eq!(root.text(), source);
        assert_eq!(cst_diags.len(), 1);
        assert_eq!(cst_diags[0].offset, 9);
        assert!(cst_diags[0].message.contains("E-LEX-NO-SEMI"));

        // Verify Error node is preserved in CST.
        let bind_node = root.children()[0].as_node().unwrap();
        assert_eq!(bind_node.kind(), SyntaxKind::LocalBindStmt);
        let error_node = bind_node
            .child_nodes()
            .find(|n| n.kind() == SyntaxKind::Error)
            .expect("Error node must be preserved in CST");
        assert_eq!(error_node.text(), ";");
        assert_eq!(error_node.text_range(), TextRange::new(9, 10));

        // Verify UpqSink captured the statement, expression, error node, and diagnostic.
        assert_eq!(upq_sink.counts().stmts, 1);
        assert_eq!(upq_sink.counts().exprs, 1);
        assert_eq!(upq_sink.counts().error_nodes, 1);
        assert_eq!(upq_sink.diagnostics(), cst_diags.as_slice());
    }
}
