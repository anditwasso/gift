//! Lossless Concrete Syntax Tree (CST), `SyntaxKind`, event-stream replay, and dual sinks
//! (`CstSink` and `UpqSink`) for Gift Core v1.0 (`gift-syntax`, Section 6 of
//! `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`, pure safe Rust, zero external deps).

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
    Error = 0,
    Tombstone = 1,
    Eof = 2,
    VirtualSemi = 3,
    // --- Trivia Tokens ---
    Whitespace = 10,
    Newline = 11,
    LineComment = 12,
    OuterDocComment = 13,
    InnerDocComment = 14,
    // --- Identifiers & Literals ---
    LowerIdent = 20,
    UpperIdent = 21,
    Underscore = 22,
    IntLit = 23,
    DecLit = 24,
    UnitLit = 25,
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
    // --- 2 Contextual & 2 Loop-Only Keywords ---
    KwIn = 57,
    KwBy = 58,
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

const F_TRIVIA: u8 = 1 << 0;
const F_IGNORABLE: u8 = 1 << 1;
const F_NODE: u8 = 1 << 2;
const F_ITEM: u8 = 1 << 3;
const F_STMT: u8 = 1 << 4;
const F_EXPR: u8 = 1 << 5;
const F_TYPE: u8 = 1 << 6;
const F_PATTERN: u8 = 1 << 7;

const KIND_FLAGS: [u8; 456] = {
    let mut t = [0u8; 456];
    t[SyntaxKind::Error as usize] = F_NODE;
    let mut i = 10;
    while i <= 14 {
        t[i] = F_TRIVIA | if i <= 12 { F_IGNORABLE } else { 0 };
        i += 1;
    }
    let mut i = 200;
    while i < 456 {
        t[i] = F_NODE
            | match i {
                300..=399 => F_EXPR,
                400..=449 => F_TYPE,
                450..=455 => F_PATTERN,
                _ => 0,
            };
        i += 1;
    }
    const ITEMS: [SyntaxKind; 9] = [
        SyntaxKind::TopBindDecl,
        SyntaxKind::TypeDecl,
        SyntaxKind::FnDecl,
        SyntaxKind::PortDecl,
        SyntaxKind::UnitDecl,
        SyntaxKind::AlwaysDecl,
        SyntaxKind::KeepDecl,
        SyntaxKind::NeverDecl,
        SyntaxKind::CheckDecl,
    ];
    let mut i = 0;
    while i < ITEMS.len() {
        t[ITEMS[i] as usize] |= F_ITEM;
        i += 1;
    }
    t[SyntaxKind::LocalBindStmt as usize] |= F_STMT;
    t[SyntaxKind::ExprStmt as usize] |= F_STMT;
    t
};

impl SyntaxKind {
    const fn flags(self) -> u8 {
        KIND_FLAGS[self as usize]
    }
    const fn has_flag(self, flag: u8) -> bool {
        (self.flags() & flag) != 0
    }

    /// Returns the raw `u16` discriminant.
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self as u16
    }
    /// Returns `true` for trivia tokens (`Whitespace`, `Newline`, and all comment kinds).
    #[must_use]
    pub const fn is_trivia(self) -> bool {
        self.has_flag(F_TRIVIA)
    }
    /// Returns `true` for ignorable trivia dropped by [`UpqSink`].
    #[must_use]
    pub const fn is_ignorable_trivia(self) -> bool {
        self.has_flag(F_IGNORABLE)
    }
    /// Returns `true` for composite interior CST node kinds (including `Error`).
    #[must_use]
    pub const fn is_node(self) -> bool {
        self.has_flag(F_NODE)
    }
    /// Returns `true` for top-level declaration item kinds.
    #[must_use]
    pub const fn is_item(self) -> bool {
        self.has_flag(F_ITEM)
    }
    /// Returns `true` for statement kinds.
    #[must_use]
    pub const fn is_stmt(self) -> bool {
        self.has_flag(F_STMT)
    }
    /// Returns `true` for expression node kinds.
    #[must_use]
    pub const fn is_expr(self) -> bool {
        self.has_flag(F_EXPR)
    }
    /// Returns `true` for type node kinds.
    #[must_use]
    pub const fn is_type(self) -> bool {
        self.has_flag(F_TYPE)
    }
    /// Returns `true` for pattern node kinds.
    #[must_use]
    pub const fn is_pattern(self) -> bool {
        self.has_flag(F_PATTERN)
    }
}

/// Linear event emitted by the event-stream parser to drive [`SyntaxSink`] implementations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseEvent {
    /// Opens a syntax node, optionally hoisted by a chained `forward_parent` relative offset.
    StartNode {
        kind: SyntaxKind,
        forward_parent: Option<u32>,
    },
    /// Closes the most recently opened syntax node.
    FinishNode,
    /// Emits a token consuming `text_len` bytes (`0` for `VirtualSemi`/`Eof`).
    Token { kind: SyntaxKind, text_len: u32 },
    /// Records a parse diagnostic at the current source offset.
    Error { msg: String },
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
/// the event slice, resolving `forward_parent` chains iteratively with bounds and cycle guards.
pub fn replay_events<S: SyntaxSink>(events: &[ParseEvent], source: &str, sink: &mut S) {
    let mut consumed = vec![false; events.len()];
    let mut cursor: usize = 0;
    let mut forward_kinds = Vec::new();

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
                let (mut cur_idx, mut next_delta) = (idx, *forward_parent);
                while let Some(delta) = next_delta.filter(|&d| d > 0) {
                    let Some(target) = cur_idx.checked_add(delta as usize) else {
                        break;
                    };
                    if target >= events.len() || consumed[target] {
                        break;
                    }
                    consumed[target] = true;
                    match &events[target] {
                        ParseEvent::StartNode {
                            kind: pk,
                            forward_parent: pfp,
                        } => {
                            if *pk != SyntaxKind::Tombstone {
                                forward_kinds.push(*pk);
                            }
                            (cur_idx, next_delta) = (target, *pfp);
                        }
                        _ => break,
                    }
                }
                for &node_kind in forward_kinds.iter().rev() {
                    sink.start_node(node_kind);
                }
            }
            ParseEvent::FinishNode => sink.finish_node(),
            ParseEvent::Token { kind, text_len } => {
                let end = cursor.saturating_add(*text_len as usize).min(source.len());
                let slice = source.get(cursor..end).unwrap_or("");
                cursor = end;
                sink.token(*kind, slice);
            }
            ParseEvent::Error { msg } => sink.error(msg),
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

fn advance_offset(offset: &mut u32, text: &str) -> TextRange {
    let start = *offset;
    let end = start.saturating_add(u32::try_from(text.len()).unwrap_or(u32::MAX));
    *offset = end;
    TextRange::new(start, end)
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
    fn source_file(end: u32, children: Vec<CstElement>) -> Self {
        Self {
            kind: SyntaxKind::SourceFile,
            range: TextRange::new(0, end),
            children,
        }
    }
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
        let _ = writeln!(
            out,
            "{:w$}{:?}@{}",
            "",
            self.kind,
            self.range,
            w = indent * 2
        );
        for child in &self.children {
            match child {
                CstElement::Node(node) => node.write_tree(out, indent + 1),
                CstElement::Token(tok) => {
                    let _ = writeln!(
                        out,
                        "{:w$}{:?}@{} {:?}",
                        "",
                        tok.kind,
                        tok.range,
                        tok.text,
                        w = (indent + 1) * 2
                    );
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
                    CstElement::Node(n) if !n.children.is_empty() => {
                        self.stack.push(n.children.as_slice());
                    }
                    CstElement::Node(_) => {}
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
    /// Finalizes the CST and returns `(root, diagnostics)`, closing any unclosed nodes.
    #[must_use]
    pub fn finish(mut self) -> (CstNode, Vec<SyntaxDiagnostic>) {
        while !self.stack.is_empty() {
            self.finish_node();
        }
        let root = if self.completed.len() == 1 {
            match self.completed.pop() {
                Some(CstElement::Node(node)) => node,
                Some(other) => CstNode::source_file(self.offset, vec![other]),
                None => CstNode::source_file(0, Vec::new()),
            }
        } else {
            CstNode::source_file(self.offset, self.completed)
        };
        (root, self.diagnostics)
    }

    fn push_element(&mut self, elem: CstElement) {
        match self.stack.last_mut() {
            Some(parent) => parent.children.push(elem),
            None => self.completed.push(elem),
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
        let range = advance_offset(&mut self.offset, text);
        self.push_element(CstElement::Token(CstToken::new(kind, text, range)));
    }
    fn finish_node(&mut self) {
        if let Some(open) = self.stack.pop() {
            let range = TextRange::new(open.start, self.offset);
            self.push_element(CstElement::Node(CstNode {
                kind: open.kind,
                range,
                children: open.children,
            }));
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
    /// Lowered top-level declaration items (`FnDecl`, `TypeDecl`, etc.).
    pub items: usize,
    /// Lowered statements (`LocalBindStmt`, `ExprStmt`).
    pub stmts: usize,
    /// Lowered expressions (`BinaryExpr`, `CallExpr`, etc.).
    pub exprs: usize,
    /// Lowered type nodes.
    pub types: usize,
    /// Lowered pattern nodes.
    pub patterns: usize,
    /// Non-ignorable tokens observed.
    pub tokens: usize,
    /// `SyntaxKind::Error` nodes observed.
    pub error_nodes: usize,
}

/// Fast-path structural lowering collector implementing [`SyntaxSink`].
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
        match kind.flags() & (F_ITEM | F_STMT | F_EXPR | F_TYPE | F_PATTERN) {
            F_ITEM => self.counts.items += 1,
            F_STMT => self.counts.stmts += 1,
            F_EXPR => self.counts.exprs += 1,
            F_TYPE => self.counts.types += 1,
            F_PATTERN => self.counts.patterns += 1,
            _ if kind == SyntaxKind::Error => self.counts.error_nodes += 1,
            _ => {}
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
        advance_offset(&mut self.offset, text);
        if !kind.is_ignorable_trivia() && kind != SyntaxKind::Eof {
            self.counts.tokens += 1;
        }
    }
    fn finish_node(&mut self) {
        if let Some(idx) = self.open_indices.pop()
            && let Some(entry) = self.spine.get_mut(idx as usize)
        {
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
    fn start_node(&mut self, k: SyntaxKind) {
        self.first.start_node(k);
        self.second.start_node(k);
    }
    fn token(&mut self, k: SyntaxKind, t: &str) {
        self.first.token(k, t);
        self.second.token(k, t);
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
    use super::{SyntaxKind as SK, *};

    fn start(kind: SyntaxKind) -> ParseEvent {
        ParseEvent::StartNode {
            kind,
            forward_parent: None,
        }
    }
    fn start_fp(kind: SyntaxKind, fp: u32) -> ParseEvent {
        ParseEvent::StartNode {
            kind,
            forward_parent: Some(fp),
        }
    }
    fn tok(kind: SyntaxKind, text: &str) -> ParseEvent {
        ParseEvent::Token {
            kind,
            text_len: u32::try_from(text.len()).expect("token fits in u32"),
        }
    }
    fn replay_dual(
        events: &[ParseEvent],
        source: &str,
    ) -> (CstNode, Vec<SyntaxDiagnostic>, UpqSink) {
        let (mut cst, mut upq) = (CstSink::new(), UpqSink::new());
        replay_events(events, source, &mut DualSink::new(&mut cst, &mut upq));
        let (root, diags) = cst.finish();
        (root, diags, upq)
    }

    #[test]
    fn lossless_roundtrip_and_dual_sink_counts() {
        let source = "/// Adds two numbers\nfn add(a: Int) = a + 1 // trailing\n";
        let fin = ParseEvent::FinishNode;
        let events = vec![
            start(SK::SourceFile),
            start(SK::FnDecl),
            tok(SK::OuterDocComment, "/// Adds two numbers"),
            tok(SK::Newline, "\n"),
            tok(SK::KwFn, "fn"),
            tok(SK::Whitespace, " "),
            tok(SK::LowerIdent, "add"),
            start(SK::ParamList),
            tok(SK::LParen, "("),
            start(SK::Param),
            tok(SK::LowerIdent, "a"),
            tok(SK::Colon, ":"),
            tok(SK::Whitespace, " "),
            start(SK::TypeExpr),
            tok(SK::UpperIdent, "Int"),
            fin.clone(),
            fin.clone(),
            tok(SK::RParen, ")"),
            fin.clone(),
            tok(SK::Whitespace, " "),
            tok(SK::Eq, "="),
            tok(SK::Whitespace, " "),
            start(SK::BinaryExpr),
            start(SK::PathExpr),
            tok(SK::LowerIdent, "a"),
            fin.clone(),
            tok(SK::Whitespace, " "),
            tok(SK::Plus, "+"),
            tok(SK::Whitespace, " "),
            start(SK::LiteralExpr),
            tok(SK::IntLit, "1"),
            fin.clone(),
            fin.clone(),
            tok(SK::Whitespace, " "),
            tok(SK::LineComment, "// trailing"),
            tok(SK::Newline, "\n"),
            ParseEvent::Token {
                kind: SK::VirtualSemi,
                text_len: 0,
            },
            fin.clone(),
            fin,
        ];

        let (root, cst_diags, upq_sink) = replay_dual(&events, source);
        let src_len = u32::try_from(source.len()).expect("source fits in u32");
        assert!(cst_diags.is_empty());
        assert_eq!(root.kind(), SK::SourceFile);
        assert_eq!(root.text_range(), TextRange::new(0, src_len));
        assert_eq!(root.text(), source);
        assert_eq!(root.children().len(), 1);
        assert!(root.tokens().count() > 10);

        let dump = root.dump_tree();
        for needle in ["SourceFile@0..", "FnDecl@0..", "BinaryExpr@"] {
            assert!(dump.contains(needle));
        }
        let c = upq_sink.counts();
        assert_eq!((c.items, c.exprs, c.types, c.error_nodes), (1, 3, 1, 0));
        assert!(upq_sink.diagnostics().is_empty());
        assert_eq!(upq_sink.spine()[0].kind, SK::SourceFile);
        assert_eq!(upq_sink.spine()[0].parent, UPQ_NO_PARENT);
        assert_eq!(upq_sink.spine()[0].end, src_len);
    }

    #[test]
    fn forward_parent_chain_resolution() {
        let source = "a.b()";
        let fin = ParseEvent::FinishNode;
        let events = vec![
            start(SK::SourceFile),
            start_fp(SK::PathExpr, 3),
            tok(SK::LowerIdent, "a"),
            fin.clone(),
            start_fp(SK::FieldExpr, 3),
            tok(SK::Dot, "."),
            tok(SK::LowerIdent, "b"),
            start(SK::CallExpr),
            fin.clone(),
            tok(SK::LParen, "("),
            tok(SK::RParen, ")"),
            fin.clone(),
            fin,
        ];

        let mut cst_sink = CstSink::new();
        replay_events(&events, source, &mut cst_sink);
        let (root, diags) = cst_sink.finish();
        assert!(diags.is_empty());
        assert_eq!(root.text(), source);

        let mut cur = &root;
        for (kind, text) in [
            (SK::CallExpr, "a.b()"),
            (SK::FieldExpr, "a.b"),
            (SK::PathExpr, "a"),
        ] {
            cur = cur.children()[0].as_node().expect("expected nested node");
            assert_eq!((cur.kind(), cur.text().as_str()), (kind, text));
        }
    }

    #[test]
    fn error_node_and_diagnostics_preservation() {
        let source = "bind x = ; 42";
        let fin = ParseEvent::FinishNode;
        let events = vec![
            start(SK::SourceFile),
            start(SK::LocalBindStmt),
            tok(SK::KwBind, "bind"),
            tok(SK::Whitespace, " "),
            tok(SK::LowerIdent, "x"),
            tok(SK::Whitespace, " "),
            tok(SK::Eq, "="),
            tok(SK::Whitespace, " "),
            start(SK::Error),
            ParseEvent::Error {
                msg: "E-LEX-NO-SEMI: explicit semicolons are forbidden".into(),
            },
            tok(SK::Error, ";"),
            fin.clone(),
            tok(SK::Whitespace, " "),
            start(SK::LiteralExpr),
            tok(SK::IntLit, "42"),
            fin.clone(),
            fin.clone(),
            fin,
        ];

        let (root, cst_diags, upq_sink) = replay_dual(&events, source);
        assert_eq!(root.text(), source);
        assert_eq!(cst_diags.len(), 1);
        assert_eq!(cst_diags[0].offset, 9);
        assert!(cst_diags[0].message.contains("E-LEX-NO-SEMI"));

        let bind_node = root.children()[0].as_node().unwrap();
        assert_eq!(bind_node.kind(), SK::LocalBindStmt);
        let err = bind_node
            .child_nodes()
            .find(|n| n.kind() == SK::Error)
            .expect("Error node must be preserved in CST");
        assert_eq!(err.text(), ";");
        assert_eq!(err.text_range(), TextRange::new(9, 10));

        let c = upq_sink.counts();
        assert_eq!((c.stmts, c.exprs, c.error_nodes), (1, 1, 1));
        assert_eq!(upq_sink.diagnostics(), cst_diags.as_slice());
    }
}
