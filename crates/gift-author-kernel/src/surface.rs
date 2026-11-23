//! M1 Human Surface (`.gift`) LL(1) parser, `OriginSpan` provenance map, and deterministic
//! desugarer into `gift.author-module/design-converged` JSON for the closed M0/M1 Rust kernel.

use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use crate::{
    model::{Diagnostic, fail},
    sugar_profile::{ProfileRegistry, SugarFrame},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClauseKind {
    Design,
    RecordType,
    EnumType,
    State,
    Transition,
    ExternCapability,
    Must,
    Forbid,
    Eventually,
    Permit,
    Prefer,
    DecideHole,
    Require,
    Use,
    Expression,
}

/// Deterministic Lowering Fragment (DLF) formal classification for `.gift` modules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlfClass {
    /// Closed M0/M1 discrete deterministic executable subset lowered to runnable Rust `lib.rs`.
    ExecutableDeterministic,
    /// Pure-declarative L0 architectural contract (types, states, declarative transitions, capabilities).
    PureDeclarativeContract,
    /// Honestly halted outside DLF (unresolved holes, MUS conflicts, CALM/type/carrier/budget boundary).
    HaltedOutsideDlf,
}

/// Bit-identical, deterministic proof certificate witnessing the 3-way DLF classification
/// (`ExecutableDeterministic` / `PureDeclarativeContract` / `HaltedOutsideDlf`) and all
/// checked M0/M1 invariants (A1-A5, R1-R6, CALM, hole closure, fragment disjointness).
/// Strictly uses `BTreeMap` and `BTreeSet` (zero `HashMap`/`HashSet`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DlfProofCertificate {
    pub schema: String,
    pub dlf_class: DlfClass,
    pub is_halted: bool,
    pub is_executable: bool,
    pub is_pure_declarative: bool,
    pub structural_counts: BTreeMap<String, usize>,
    pub invariants: BTreeMap<String, bool>,
    pub halt_reasons: BTreeSet<String>,
    pub r6_budget: BTreeMap<String, usize>,
    pub unresolved_hole_ids: BTreeSet<String>,
    pub unprotected_calm_subjects: BTreeSet<String>,
    pub declarative_transition_names: BTreeSet<String>,
    pub extern_capability_names: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginSpan {
    pub file: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
    pub clause_name: String,
    pub clause_kind: ClauseKind,
    pub sugar_chain: Vec<SugarFrame>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OriginMap {
    pub by_json_pointer: BTreeMap<String, OriginSpan>,
    pub by_definition: BTreeMap<String, OriginSpan>,
    pub by_clause_id: BTreeMap<String, OriginSpan>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnresolvedHoleRecord {
    pub clause_id: String,
    pub name: String,
    pub expected_type: String,
    pub options_count: usize,
    pub reason: Option<String>,
    pub origin: OriginSpan,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ObligationEntry {
    pub clause_id: String,
    pub kind: ClauseKind,
    pub hard: bool,
    pub weight: Option<i64>,
    pub predicate_def: String,
    pub authority_grant: bool,
    pub origin: OriginSpan,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternCapabilityRecord {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub returns: String,
    pub effects: Vec<String>,
    pub authorities: Vec<String>,
    #[serde(default)]
    pub linear_authorities: Vec<String>,
    pub origin: OriginSpan,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarativeTransitionRecord {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub returns: String,
    pub effects: Vec<String>,
    pub authorities: Vec<String>,
    pub origin: OriginSpan,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SurfaceArchitectureFacts {
    pub designs: Vec<String>,
    pub records: Vec<String>,
    pub enums: Vec<String>,
    pub states: Vec<(String, String)>,
    pub transitions: Vec<(String, String)>,
    pub capabilities: Vec<(String, String)>,
    pub obligations_owner: BTreeMap<String, String>,
    pub holes_owner: BTreeMap<String, String>,
    pub dependencies: Vec<(String, String)>,
    pub record_decls: Vec<(String, Vec<(String, String)>)>,
    pub enum_decls: Vec<(String, Vec<(String, Option<String>)>)>,
    pub state_decls: Vec<(String, Vec<(String, String)>)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SurfaceObligationTable {
    pub obligations: Vec<ObligationEntry>,
    pub holes: Vec<UnresolvedHoleRecord>,
    pub authority_requirements: BTreeMap<String, Vec<String>>,
    pub effect_declarations: BTreeMap<String, Vec<String>>,
    pub extern_capabilities: Vec<ExternCapabilityRecord>,
    pub declarative_transitions: Vec<DeclarativeTransitionRecord>,
}

#[derive(Clone, Debug)]
pub struct DesugaredSurface {
    pub module_id: String,
    pub design_converged_json: Vec<u8>,
    pub origin_map: OriginMap,
    pub obligations: SurfaceObligationTable,
    pub architecture_facts: SurfaceArchitectureFacts,
    pub callable_export_count: usize,
    pub source_bytes: usize,
    pub sugar_expansions_used: usize,
    pub max_sugar_depth_used: usize,
}

impl DesugaredSurface {
    pub fn has_callable_exports(&self) -> bool {
        self.callable_export_count > 0
    }

    pub fn has_contract_declarations(&self) -> bool {
        !self.architecture_facts.records.is_empty()
            || !self.architecture_facts.enums.is_empty()
            || !self.architecture_facts.states.is_empty()
            || !self.architecture_facts.transitions.is_empty()
            || !self.obligations.extern_capabilities.is_empty()
            || !self.obligations.obligations.is_empty()
            || !self.obligations.holes.is_empty()
    }
}

// ============================================================================
// Lexer
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
enum TokenKind {
    Ident(String),
    Int(String),
    Str(String),
    LParen, RParen, LBrace, RBrace, LBracket, RBracket,
    LAngle, RAngle, Comma, Semi, Colon, Dot, At, Arrow, FatArrow,
    EqEq, BangEq, Le, Ge, AndAnd, OrOr, Plus, Minus, Star, Bang,
    Eof,
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokenKind,
    start: usize,
    end: usize,
    line: u32,
    col: u32,
}

fn tokenize(src: &str) -> Result<Vec<Token>, Diagnostic> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut line = 1u32;
    let mut col = 1u32;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b' ' || b == b'\t' || b == b'\r' {
            i += 1; col += 1; continue;
        }
        if b == b'\n' {
            i += 1; line += 1; col = 1; continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' { i += 1; col += 1; }
            continue;
        }
        let start = i; let sl = line; let sc = col;
        let two = if i + 1 < bytes.len() { Some((b, bytes[i + 1])) } else { None };
        let matched_two = match two {
            Some((b'-', b'>')) => Some(TokenKind::Arrow),
            Some((b'=', b'>')) => Some(TokenKind::FatArrow),
            Some((b'=', b'=')) => Some(TokenKind::EqEq),
            Some((b'!', b'=')) => Some(TokenKind::BangEq),
            Some((b'<', b'=')) => Some(TokenKind::Le),
            Some((b'>', b'=')) => Some(TokenKind::Ge),
            Some((b'&', b'&')) => Some(TokenKind::AndAnd),
            Some((b'|', b'|')) => Some(TokenKind::OrOr),
            _ => None,
        };
        if let Some(kind) = matched_two {
            i += 2; col += 2;
            out.push(Token { kind, start, end: i, line: sl, col: sc });
            continue;
        }
        let single = match b {
            b'(' => Some(TokenKind::LParen),
            b')' => Some(TokenKind::RParen),
            b'{' => Some(TokenKind::LBrace),
            b'}' => Some(TokenKind::RBrace),
            b'[' => Some(TokenKind::LBracket),
            b']' => Some(TokenKind::RBracket),
            b'<' => Some(TokenKind::LAngle),
            b'>' => Some(TokenKind::RAngle),
            b',' => Some(TokenKind::Comma),
            b';' => Some(TokenKind::Semi),
            b':' => Some(TokenKind::Colon),
            b'.' => Some(TokenKind::Dot),
            b'@' => Some(TokenKind::At),
            b'+' => Some(TokenKind::Plus),
            b'-' => Some(TokenKind::Minus),
            b'*' => Some(TokenKind::Star),
            b'!' => Some(TokenKind::Bang),
            _ => None,
        };
        if let Some(kind) = single {
            i += 1; col += 1;
            out.push(Token { kind, start, end: i, line: sl, col: sc });
            continue;
        }
        if b == b'"' {
            i += 1; col += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < bytes.len() {
                let ch = src[i..].chars().next().unwrap();
                let len = ch.len_utf8();
                if ch == '"' {
                    i += len; col += 1; closed = true; break;
                }
                if ch == '\\' && i + 1 < bytes.len() {
                    i += 1; col += 1;
                    let esc = src[i..].chars().next().unwrap();
                    i += esc.len_utf8(); col += 1;
                    match esc {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        '"' => s.push('"'),
                        '\\' => s.push('\\'),
                        other => s.push(other),
                    }
                    continue;
                }
                if ch == '\n' {
                    return Err(fail("InvalidGiftSyntax", &format!("line:{sl}:col:{sc}"), "Unterminated string literal"));
                }
                s.push(ch);
                i += len; col += 1;
            }
            if !closed {
                return Err(fail("InvalidGiftSyntax", &format!("line:{sl}:col:{sc}"), "Unterminated string literal"));
            }
            out.push(Token { kind: TokenKind::Str(s), start, end: i, line: sl, col: sc });
            continue;
        }
        if b.is_ascii_digit() {
            while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; col += 1; }
            if i < bytes.len() && bytes[i] == b'.' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                return Err(fail("OutsideM0Carrier", &format!("line:{sl}:col:{sc}"), "Floating-point literals violate Axiom A1 (discrete exact integers only)"));
            }
            out.push(Token { kind: TokenKind::Int(src[start..i].to_owned()), start, end: i, line: sl, col: sc });
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1; col += 1;
            }
            out.push(Token { kind: TokenKind::Ident(src[start..i].to_owned()), start, end: i, line: sl, col: sc });
            continue;
        }
        return Err(fail("InvalidGiftSyntax", &format!("line:{sl}:col:{sc}"), format!("Unexpected character '{}'", src[i..].chars().next().unwrap())));
    }
    out.push(Token { kind: TokenKind::Eof, start: i, end: i, line, col });
    Ok(out)
}

// ============================================================================
// AST
// ============================================================================

#[derive(Clone, Debug)]
enum TypeRef {
    Int, Bool, Text, Unit,
    List(Box<TypeRef>),
    Optional(Box<TypeRef>),
    Map(Box<TypeRef>, Box<TypeRef>),
    Result(Box<TypeRef>, Box<TypeRef>),
    Named(String),
}

impl TypeRef {
    fn display_name(&self) -> String {
        match self {
            TypeRef::Int => "Int".into(),
            TypeRef::Bool => "Bool".into(),
            TypeRef::Text => "Text".into(),
            TypeRef::Unit => "Unit".into(),
            TypeRef::List(t) => format!("List<{}>", t.display_name()),
            TypeRef::Optional(t) => format!("Optional<{}>", t.display_name()),
            TypeRef::Map(k, v) => format!("Map<{}, {}>", k.display_name(), v.display_name()),
            TypeRef::Result(o, e) => format!("Result<{}, {}>", o.display_name(), e.display_name()),
            TypeRef::Named(n) => n.clone(),
        }
    }
}

#[derive(Clone, Debug)]
struct SpanMark {
    start: usize, end: usize, start_line: u32, start_col: u32, end_line: u32, end_col: u32,
}

#[derive(Clone, Debug)]
enum Expr {
    Int(String, SpanMark),
    Bool(bool, SpanMark),
    Str(String, SpanMark),
    Ident(String, SpanMark),
    Field(Box<Expr>, String, SpanMark),
    Call(Box<Expr>, Vec<Expr>, SpanMark),
    Unary(String, Box<Expr>, SpanMark),
    Binary(String, Box<Expr>, Box<Expr>, SpanMark),
    If(Box<Expr>, Box<Expr>, Box<Expr>, SpanMark),
    Match(Box<Expr>, Vec<(String, Option<String>, Expr)>, SpanMark),
    Record(Vec<(String, Expr)>, SpanMark),
    List(Vec<Expr>, SpanMark),
}

impl Expr {
    fn span(&self) -> &SpanMark {
        match self {
            Expr::Int(_, s) | Expr::Bool(_, s) | Expr::Str(_, s) | Expr::Ident(_, s)
            | Expr::Field(_, _, s) | Expr::Call(_, _, s) | Expr::Unary(_, _, s)
            | Expr::Binary(_, _, _, s) | Expr::If(_, _, _, s) | Expr::Match(_, _, s)
            | Expr::Record(_, s) | Expr::List(_, s) => s,
        }
    }
}

#[derive(Clone, Debug)]
struct RecordDecl { name: String, fields: Vec<(String, TypeRef)>, span: SpanMark }

#[derive(Clone, Debug)]
struct EnumDecl { name: String, variants: Vec<(String, Option<TypeRef>)>, span: SpanMark }

#[derive(Clone, Debug)]
struct TransitionDecl {
    name: String,
    params: Vec<(String, TypeRef)>,
    returns: TypeRef,
    when_expr: Option<Expr>,
    effects: Vec<String>,
    authorities: Vec<String>,
    apply_expr: Option<Expr>,
    span: SpanMark,
    sugar_chain: Vec<SugarFrame>,
}

#[derive(Clone, Debug)]
struct ExternCapabilityDecl {
    name: String,
    params: Vec<(String, TypeRef)>,
    returns: TypeRef,
    effects: Vec<String>,
    authorities: Vec<String>,
    linear_authorities: Vec<String>,
    span: SpanMark,
    sugar_chain: Vec<SugarFrame>,
}

#[derive(Clone, Debug)]
enum DesignItem {
    Use { target: String, span: SpanMark },
    Require { target: String, _props: Vec<(String, Expr)>, span: SpanMark },
    State { name: String, fields: Vec<(String, TypeRef)>, span: SpanMark },
    Transition(TransitionDecl),
    ExternCapability(ExternCapabilityDecl),
    Redline { kind: ClauseKind, name: String, expr: Expr, span: SpanMark, sugar_chain: Vec<SugarFrame> },
    Prefer { name: String, weight: i64, expr: Expr, span: SpanMark, sugar_chain: Vec<SugarFrame> },
    Decide { name: String, ty: TypeRef, options: Vec<Expr>, reason: Option<String>, span: SpanMark, sugar_chain: Vec<SugarFrame> },
    SugarInvoke { alias: String, template: String, raw_args: BTreeMap<String, String>, span: SpanMark },
}

#[derive(Clone, Debug)]
struct DesignDecl {
    name: String,
    exported: bool,
    params: Vec<(String, TypeRef)>,
    items: Vec<DesignItem>,
    span: SpanMark,
}

#[derive(Clone, Debug)]
struct GiftFile {
    profiles: BTreeMap<String, String>,
    records: Vec<RecordDecl>,
    enums: Vec<EnumDecl>,
    designs: Vec<DesignDecl>,
}

// ============================================================================
// Parser
// ============================================================================

struct Parser<'a> {
    src: &'a str,
    tokens: Vec<Token>,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str, tokens: Vec<Token>) -> Self {
        Self { src, tokens, pos: 0 }
    }
    fn peek(&self) -> &Token { &self.tokens[self.pos] }
    fn bump(&mut self) -> Token {
        let t = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() { self.pos += 1; }
        t
    }
    fn is_kw(&self, kw: &str) -> bool {
        matches!(&self.peek().kind, TokenKind::Ident(s) if s == kw)
    }
    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.is_kw(kw) { self.bump(); true } else { false }
    }
    fn expect_kw(&mut self, kw: &str) -> Result<Token, Diagnostic> {
        if self.is_kw(kw) { Ok(self.bump()) }
        else {
            let t = self.peek();
            Err(fail("InvalidGiftSyntax", &format!("line:{}:col:{}", t.line, t.col), format!("Expected keyword '{kw}'")))
        }
    }
    fn expect_ident(&mut self) -> Result<(String, Token), Diagnostic> {
        let t = self.bump();
        if let TokenKind::Ident(s) = t.kind.clone() { Ok((s, t)) }
        else { Err(fail("InvalidGiftSyntax", &format!("line:{}:col:{}", t.line, t.col), "Expected identifier")) }
    }
    fn expect_str(&mut self) -> Result<(String, Token), Diagnostic> {
        let t = self.bump();
        if let TokenKind::Str(s) = t.kind.clone() { Ok((s, t)) }
        else { Err(fail("InvalidGiftSyntax", &format!("line:{}:col:{}", t.line, t.col), "Expected string literal")) }
    }
    fn expect(&mut self, kind: TokenKind) -> Result<Token, Diagnostic> {
        let t = self.bump();
        if t.kind == kind { Ok(t) }
        else { Err(fail("InvalidGiftSyntax", &format!("line:{}:col:{}", t.line, t.col), format!("Expected {kind:?}, got {:?}", t.kind))) }
    }
    fn mark(a: &Token, b: &Token) -> SpanMark {
        SpanMark { start: a.start, end: b.end, start_line: a.line, start_col: a.col, end_line: b.line, end_col: b.col }
    }

    fn parse_file(&mut self) -> Result<GiftFile, Diagnostic> {
        let mut profiles = BTreeMap::new();
        let mut records = Vec::new();
        let mut enums = Vec::new();
        let mut designs = Vec::new();
        while self.peek().kind != TokenKind::Eof {
            if self.eat_kw("import") {
                let _ = self.expect_str()?;
                self.expect_kw("as")?;
                let _ = self.expect_ident()?;
                self.expect(TokenKind::Semi)?;
            } else if self.eat_kw("profile") {
                let (pid, _) = self.expect_str()?;
                self.expect_kw("as")?;
                let (alias, _) = self.expect_ident()?;
                self.expect(TokenKind::Semi)?;
                profiles.insert(alias, pid);
            } else {
                let exported = self.eat_kw("export");
                if self.is_kw("record") {
                    records.push(self.parse_record()?);
                } else if self.is_kw("enum") {
                    enums.push(self.parse_enum()?);
                } else if self.is_kw("design") {
                    designs.push(self.parse_design(exported)?);
                } else {
                    let t = self.peek();
                    return Err(fail("InvalidGiftSyntax", &format!("line:{}:col:{}", t.line, t.col), "Expected record, enum, or design declaration"));
                }
            }
        }
        Ok(GiftFile { profiles, records, enums, designs })
    }

    fn parse_record(&mut self) -> Result<RecordDecl, Diagnostic> {
        let start = self.expect_kw("record")?;
        let (name, _) = self.expect_ident()?;
        self.expect(TokenKind::LBrace)?;
        let mut fields = Vec::new();
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (fname, _) = self.expect_ident()?;
            self.expect(TokenKind::Colon)?;
            let ty = self.parse_type()?;
            self.expect(TokenKind::Semi)?;
            fields.push((fname, ty));
        }
        let end = self.expect(TokenKind::RBrace)?;
        Ok(RecordDecl { name, fields, span: Self::mark(&start, &end) })
    }

    fn parse_enum(&mut self) -> Result<EnumDecl, Diagnostic> {
        let start = self.expect_kw("enum")?;
        let (name, _) = self.expect_ident()?;
        self.expect(TokenKind::LBrace)?;
        let mut variants = Vec::new();
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (vname, _) = self.expect_ident()?;
            let payload = if self.peek().kind == TokenKind::LParen {
                self.bump();
                let t = self.parse_type()?;
                self.expect(TokenKind::RParen)?;
                Some(t)
            } else { None };
            variants.push((vname, payload));
            if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
        }
        let end = self.expect(TokenKind::RBrace)?;
        Ok(EnumDecl { name, variants, span: Self::mark(&start, &end) })
    }

    fn parse_param_list(&mut self) -> Result<Vec<(String, TypeRef)>, Diagnostic> {
        let mut params = Vec::new();
        self.expect(TokenKind::LParen)?;
        while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
            let (pname, _) = self.expect_ident()?;
            self.expect(TokenKind::Colon)?;
            let ty = self.parse_type()?;
            params.push((pname, ty));
            if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
        }
        self.expect(TokenKind::RParen)?;
        Ok(params)
    }

    fn parse_design(&mut self, exported: bool) -> Result<DesignDecl, Diagnostic> {
        let start = self.expect_kw("design")?;
        let (name, _) = self.expect_ident()?;
        let params = if self.peek().kind == TokenKind::LParen {
            self.parse_param_list()?
        } else {
            Vec::new()
        };
        self.expect(TokenKind::LBrace)?;
        let mut items = Vec::new();
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            items.push(self.parse_design_item()?);
        }
        let end = self.expect(TokenKind::RBrace)?;
        Ok(DesignDecl { name, exported, params, items, span: Self::mark(&start, &end) })
    }

    fn parse_design_items_fragment(&mut self) -> Result<Vec<DesignItem>, Diagnostic> {
        let mut items = Vec::new();
        while self.peek().kind != TokenKind::Eof {
            items.push(self.parse_design_item()?);
        }
        Ok(items)
    }

    fn parse_design_item(&mut self) -> Result<DesignItem, Diagnostic> {
        if self.is_kw("use") {
            let start = self.bump();
            let target = self.parse_qual_ident()?;
            self.expect(TokenKind::LParen)?;
            while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
                let _ = self.parse_expr()?;
                if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
            }
            self.expect(TokenKind::RParen)?;
            let end = self.expect(TokenKind::Semi)?;
            return Ok(DesignItem::Use { target, span: Self::mark(&start, &end) });
        }
        if self.is_kw("require") {
            let start = self.bump();
            let target = self.parse_qual_ident()?;
            self.expect(TokenKind::LBrace)?;
            let mut props = Vec::new();
            while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                let (k, _) = self.expect_ident()?;
                self.expect(TokenKind::Colon)?;
                let v = self.parse_expr()?;
                props.push((k, v));
                if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
            }
            self.expect(TokenKind::RBrace)?;
            let end = self.expect(TokenKind::Semi)?;
            return Ok(DesignItem::Require { target, _props: props, span: Self::mark(&start, &end) });
        }
        if self.is_kw("state") {
            let start = self.bump();
            let (name, _) = self.expect_ident()?;
            self.expect(TokenKind::LBrace)?;
            let mut fields = Vec::new();
            while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                let (fname, _) = self.expect_ident()?;
                self.expect(TokenKind::Colon)?;
                let ty = self.parse_type()?;
                self.expect(TokenKind::Semi)?;
                fields.push((fname, ty));
            }
            let end = self.expect(TokenKind::RBrace)?;
            return Ok(DesignItem::State { name, fields, span: Self::mark(&start, &end) });
        }
        if self.is_kw("transition") {
            let start = self.bump();
            let (name, _) = self.expect_ident()?;
            let params = self.parse_param_list()?;
            self.expect(TokenKind::Arrow)?;
            let returns = self.parse_type()?;
            self.expect(TokenKind::LBrace)?;
            let mut when_expr = None;
            let mut effects = Vec::new();
            let mut authorities = Vec::new();
            let mut apply_expr = None;
            while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                if self.eat_kw("when") {
                    when_expr = Some(self.parse_expr()?);
                    self.expect(TokenKind::Semi)?;
                } else if self.eat_kw("effect") {
                    effects.extend(self.parse_ident_list()?);
                    self.expect(TokenKind::Semi)?;
                } else if self.eat_kw("authority") {
                    authorities.extend(self.parse_ident_list()?);
                    self.expect(TokenKind::Semi)?;
                } else if self.eat_kw("apply") {
                    apply_expr = Some(self.parse_expr()?);
                    self.expect(TokenKind::Semi)?;
                } else {
                    let t = self.peek();
                    return Err(fail("InvalidGiftSyntax", &format!("line:{}:col:{}", t.line, t.col), "Unexpected clause inside transition"));
                }
            }
            let end = self.expect(TokenKind::RBrace)?;
            return Ok(DesignItem::Transition(TransitionDecl {
                name, params, returns, when_expr, effects, authorities, apply_expr,
                span: Self::mark(&start, &end),
                sugar_chain: Vec::new(),
            }));
        }
        if self.is_kw("extern") || self.is_kw("capability") {
            let start = self.bump();
            if matches!(&start.kind, TokenKind::Ident(kw) if kw == "extern") {
                self.expect_kw("capability")?;
            }
            let (name, _) = self.expect_ident()?;
            let params = self.parse_param_list()?;
            self.expect(TokenKind::Arrow)?;
            let returns = self.parse_type()?;
            let mut effects = Vec::new();
            let mut authorities = Vec::new();
            let mut linear_authorities = Vec::new();
            let end = if self.peek().kind == TokenKind::LBrace {
                self.bump();
                while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                    if self.eat_kw("effect") {
                        effects.extend(self.parse_ident_list()?);
                        self.expect(TokenKind::Semi)?;
                    } else if self.eat_kw("linear") || self.eat_kw("once") {
                        self.expect_kw("authority")?;
                        linear_authorities.extend(self.parse_ident_list()?);
                        self.expect(TokenKind::Semi)?;
                    } else if self.eat_kw("authority") {
                        authorities.extend(self.parse_ident_list()?);
                        self.expect(TokenKind::Semi)?;
                    } else {
                        let t = self.peek();
                        return Err(fail("InvalidGiftSyntax", &format!("line:{}:col:{}", t.line, t.col), "Unexpected clause inside extern capability"));
                    }
                }
                self.expect(TokenKind::RBrace)?
            } else {
                loop {
                    if self.eat_kw("effect") {
                        effects.extend(self.parse_ident_list()?);
                    } else if self.eat_kw("linear") || self.eat_kw("once") {
                        self.expect_kw("authority")?;
                        linear_authorities.extend(self.parse_ident_list()?);
                    } else if self.eat_kw("authority") {
                        authorities.extend(self.parse_ident_list()?);
                    } else {
                        break;
                    }
                }
                self.expect(TokenKind::Semi)?
            };
            let mut seen_linear = BTreeSet::new();
            for la in &linear_authorities {
                if !seen_linear.insert(la.clone()) {
                    return Err(fail(
                        "DuplicateLinearAuthority",
                        &format!("line:{}:col:{}", start.line, start.col),
                        format!("Duplicate linear authority '{la}' in extern capability '{name}'"),
                    ));
                }
            }
            if !effects.is_empty() && authorities.is_empty() && linear_authorities.is_empty() {
                return Err(fail(
                    "MissingCapabilityAuthority",
                    &format!("line:{}:col:{}", start.line, start.col),
                    format!("Extern capability '{name}' declares effects without required host authority"),
                ));
            }
            return Ok(DesignItem::ExternCapability(ExternCapabilityDecl {
                name, params, returns, effects, authorities, linear_authorities,
                span: Self::mark(&start, &end),
                sugar_chain: Vec::new(),
            }));
        }
        if self.is_kw("must") || self.is_kw("forbid") || self.is_kw("eventually") || self.is_kw("permit") {
            let start = self.bump();
            let kind = match &start.kind {
                TokenKind::Ident(s) if s == "must" => ClauseKind::Must,
                TokenKind::Ident(s) if s == "forbid" => ClauseKind::Forbid,
                TokenKind::Ident(s) if s == "eventually" => ClauseKind::Eventually,
                _ => ClauseKind::Permit,
            };
            let (name, _) = self.expect_ident()?;
            self.expect(TokenKind::Colon)?;
            let expr = self.parse_expr()?;
            let end = self.expect(TokenKind::Semi)?;
            return Ok(DesignItem::Redline { kind, name, expr, span: Self::mark(&start, &end), sugar_chain: Vec::new() });
        }
        if self.is_kw("prefer") {
            let start = self.bump();
            let (name, _) = self.expect_ident()?;
            self.expect_kw("weight")?;
            let wt = self.bump();
            let weight = match wt.kind {
                TokenKind::Int(s) => s.parse::<i64>().map_err(|_| fail("InvalidGiftSyntax", "", "Invalid prefer weight"))?,
                _ => return Err(fail("InvalidGiftSyntax", &format!("line:{}:col:{}", wt.line, wt.col), "Expected integer weight")),
            };
            self.expect(TokenKind::Colon)?;
            let expr = self.parse_expr()?;
            let end = self.expect(TokenKind::Semi)?;
            return Ok(DesignItem::Prefer { name, weight, expr, span: Self::mark(&start, &end), sugar_chain: Vec::new() });
        }
        if self.is_kw("decide") || self.is_kw("hole") {
            let start = self.bump();
            let (name, _) = self.expect_ident()?;
            self.expect(TokenKind::Colon)?;
            let ty = self.parse_type()?;
            self.expect_kw("options")?;
            self.expect(TokenKind::LBracket)?;
            let mut options = Vec::new();
            while self.peek().kind != TokenKind::RBracket && self.peek().kind != TokenKind::Eof {
                options.push(self.parse_expr()?);
                if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
            }
            self.expect(TokenKind::RBracket)?;
            let reason = if self.eat_kw("because") { Some(self.expect_str()?.0) } else { None };
            let end = self.expect(TokenKind::Semi)?;
            return Ok(DesignItem::Decide { name, ty, options, reason, span: Self::mark(&start, &end), sugar_chain: Vec::new() });
        }
        if self.peek().kind == TokenKind::At {
            let start = self.bump();
            let (alias, _) = self.expect_ident()?;
            self.expect(TokenKind::Dot)?;
            let (template, _) = self.expect_ident()?;
            self.expect(TokenKind::LBrace)?;
            let mut raw_args = BTreeMap::new();
            while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                let (k, _) = self.expect_ident()?;
                self.expect(TokenKind::Colon)?;
                let val_start = self.peek().start;
                let expr = self.parse_expr()?;
                let val_end = expr.span().end;
                raw_args.insert(k, self.src[val_start..val_end].trim().to_owned());
                if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
            }
            self.expect(TokenKind::RBrace)?;
            let end = self.expect(TokenKind::Semi)?;
            return Ok(DesignItem::SugarInvoke { alias, template, raw_args, span: Self::mark(&start, &end) });
        }
        let t = self.peek();
        Err(fail("InvalidGiftSyntax", &format!("line:{}:col:{}", t.line, t.col), "Unexpected token in design body"))
    }

    fn parse_ident_list(&mut self) -> Result<Vec<String>, Diagnostic> {
        let mut out = Vec::new();
        loop {
            let (name, _) = self.expect_ident()?;
            out.push(name);
            if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
        }
        Ok(out)
    }

    fn parse_qual_ident(&mut self) -> Result<String, Diagnostic> {
        let (mut name, _) = self.expect_ident()?;
        while self.peek().kind == TokenKind::Dot {
            self.bump();
            let (part, _) = self.expect_ident()?;
            name.push('.');
            name.push_str(&part);
        }
        Ok(name)
    }

    fn parse_type(&mut self) -> Result<TypeRef, Diagnostic> {
        let (name, _) = self.expect_ident()?;
        match name.as_str() {
            "Int" => Ok(TypeRef::Int),
            "Bool" => Ok(TypeRef::Bool),
            "Text" => Ok(TypeRef::Text),
            "Unit" => Ok(TypeRef::Unit),
            "List" => {
                self.expect(TokenKind::LAngle)?;
                let inner = self.parse_type()?;
                self.expect(TokenKind::RAngle)?;
                Ok(TypeRef::List(Box::new(inner)))
            }
            "Optional" => {
                self.expect(TokenKind::LAngle)?;
                let inner = self.parse_type()?;
                self.expect(TokenKind::RAngle)?;
                Ok(TypeRef::Optional(Box::new(inner)))
            }
            "Map" => {
                self.expect(TokenKind::LAngle)?;
                let k = self.parse_type()?;
                self.expect(TokenKind::Comma)?;
                let v = self.parse_type()?;
                self.expect(TokenKind::RAngle)?;
                Ok(TypeRef::Map(Box::new(k), Box::new(v)))
            }
            "Result" => {
                self.expect(TokenKind::LAngle)?;
                let o = self.parse_type()?;
                self.expect(TokenKind::Comma)?;
                let e = self.parse_type()?;
                self.expect(TokenKind::RAngle)?;
                Ok(TypeRef::Result(Box::new(o), Box::new(e)))
            }
            _ => Ok(TypeRef::Named(name)),
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, Diagnostic> { self.parse_or() }
    fn parse_or(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.parse_and()?;
        while self.peek().kind == TokenKind::OrOr {
            self.bump();
            let rhs = self.parse_and()?;
            let s = SpanMark { start: lhs.span().start, end: rhs.span().end, start_line: lhs.span().start_line, start_col: lhs.span().start_col, end_line: rhs.span().end_line, end_col: rhs.span().end_col };
            lhs = Expr::Binary("||".into(), Box::new(lhs), Box::new(rhs), s);
        }
        Ok(lhs)
    }
    fn parse_and(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.parse_cmp()?;
        while self.peek().kind == TokenKind::AndAnd {
            self.bump();
            let rhs = self.parse_cmp()?;
            let s = SpanMark { start: lhs.span().start, end: rhs.span().end, start_line: lhs.span().start_line, start_col: lhs.span().start_col, end_line: rhs.span().end_line, end_col: rhs.span().end_col };
            lhs = Expr::Binary("&&".into(), Box::new(lhs), Box::new(rhs), s);
        }
        Ok(lhs)
    }
    fn parse_cmp(&mut self) -> Result<Expr, Diagnostic> {
        let lhs = self.parse_add()?;
        let op = match self.peek().kind {
            TokenKind::EqEq => Some("=="),
            TokenKind::BangEq => Some("!="),
            TokenKind::LAngle => Some("<"),
            TokenKind::Le => Some("<="),
            TokenKind::RAngle => Some(">"),
            TokenKind::Ge => Some(">="),
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let rhs = self.parse_add()?;
            let s = SpanMark { start: lhs.span().start, end: rhs.span().end, start_line: lhs.span().start_line, start_col: lhs.span().start_col, end_line: rhs.span().end_line, end_col: rhs.span().end_col };
            Ok(Expr::Binary(op.into(), Box::new(lhs), Box::new(rhs), s))
        } else { Ok(lhs) }
    }
    fn parse_add(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.parse_mul()?;
        while matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus) {
            let op = if self.bump().kind == TokenKind::Plus { "+" } else { "-" };
            let rhs = self.parse_mul()?;
            let s = SpanMark { start: lhs.span().start, end: rhs.span().end, start_line: lhs.span().start_line, start_col: lhs.span().start_col, end_line: rhs.span().end_line, end_col: rhs.span().end_col };
            lhs = Expr::Binary(op.into(), Box::new(lhs), Box::new(rhs), s);
        }
        Ok(lhs)
    }
    fn parse_mul(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.parse_unary()?;
        while self.peek().kind == TokenKind::Star {
            self.bump();
            let rhs = self.parse_unary()?;
            let s = SpanMark { start: lhs.span().start, end: rhs.span().end, start_line: lhs.span().start_line, start_col: lhs.span().start_col, end_line: rhs.span().end_line, end_col: rhs.span().end_col };
            lhs = Expr::Binary("*".into(), Box::new(lhs), Box::new(rhs), s);
        }
        Ok(lhs)
    }
    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        if matches!(self.peek().kind, TokenKind::Bang | TokenKind::Minus) {
            let t = self.bump();
            let op = if t.kind == TokenKind::Bang { "!" } else { "-" };
            let inner = self.parse_unary()?;
            let s = SpanMark { start: t.start, end: inner.span().end, start_line: t.line, start_col: t.col, end_line: inner.span().end_line, end_col: inner.span().end_col };
            return Ok(Expr::Unary(op.into(), Box::new(inner), s));
        }
        self.parse_postfix()
    }
    fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.peek().kind == TokenKind::Dot {
                self.bump();
                let (field, ft) = self.expect_ident()?;
                let s = SpanMark { start: expr.span().start, end: ft.end, start_line: expr.span().start_line, start_col: expr.span().start_col, end_line: ft.line, end_col: ft.col };
                expr = Expr::Field(Box::new(expr), field, s);
            } else if self.peek().kind == TokenKind::LParen {
                self.bump();
                let mut args = Vec::new();
                while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
                    args.push(self.parse_expr()?);
                    if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
                }
                let end = self.expect(TokenKind::RParen)?;
                let s = SpanMark { start: expr.span().start, end: end.end, start_line: expr.span().start_line, start_col: expr.span().start_col, end_line: end.line, end_col: end.col };
                expr = Expr::Call(Box::new(expr), args, s);
            } else { break; }
        }
        Ok(expr)
    }
    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let t = self.peek().clone();
        if self.eat_kw("if") {
            let cond = self.parse_expr()?;
            self.expect_kw("then")?;
            let then_e = self.parse_expr()?;
            self.expect_kw("else")?;
            let else_e = self.parse_expr()?;
            let s = SpanMark { start: t.start, end: else_e.span().end, start_line: t.line, start_col: t.col, end_line: else_e.span().end_line, end_col: else_e.span().end_col };
            return Ok(Expr::If(Box::new(cond), Box::new(then_e), Box::new(else_e), s));
        }
        if self.eat_kw("match") {
            let scrutinee = self.parse_expr()?;
            self.expect(TokenKind::LBrace)?;
            let mut arms = Vec::new();
            while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                let (ctor, _) = self.expect_ident()?;
                let bind = if self.peek().kind == TokenKind::LParen {
                    self.bump();
                    let (b, _) = self.expect_ident()?;
                    self.expect(TokenKind::RParen)?;
                    Some(b)
                } else { None };
                self.expect(TokenKind::FatArrow)?;
                let body = self.parse_expr()?;
                arms.push((ctor, bind, body));
                if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
            }
            let end = self.expect(TokenKind::RBrace)?;
            return Ok(Expr::Match(Box::new(scrutinee), arms, Self::mark(&t, &end)));
        }
        match t.kind {
            TokenKind::Int(ref s) => {
                self.bump();
                Ok(Expr::Int(s.clone(), Self::mark(&t, &t)))
            }
            TokenKind::Str(ref s) => {
                self.bump();
                Ok(Expr::Str(s.clone(), Self::mark(&t, &t)))
            }
            TokenKind::Ident(ref s) if s == "true" || s == "false" => {
                self.bump();
                Ok(Expr::Bool(s == "true", Self::mark(&t, &t)))
            }
            TokenKind::Ident(ref s) => {
                self.bump();
                Ok(Expr::Ident(s.clone(), Self::mark(&t, &t)))
            }
            TokenKind::LParen => {
                self.bump();
                let inner = self.parse_expr()?;
                self.expect(TokenKind::RParen)?;
                Ok(inner)
            }
            TokenKind::LBrace => {
                self.bump();
                let mut fields = Vec::new();
                while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                    let (fname, _) = self.expect_ident()?;
                    self.expect(TokenKind::Colon)?;
                    let v = self.parse_expr()?;
                    fields.push((fname, v));
                    if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
                }
                let end = self.expect(TokenKind::RBrace)?;
                Ok(Expr::Record(fields, Self::mark(&t, &end)))
            }
            TokenKind::LBracket => {
                self.bump();
                let mut items = Vec::new();
                while self.peek().kind != TokenKind::RBracket && self.peek().kind != TokenKind::Eof {
                    items.push(self.parse_expr()?);
                    if self.peek().kind == TokenKind::Comma { self.bump(); } else { break; }
                }
                let end = self.expect(TokenKind::RBracket)?;
                Ok(Expr::List(items, Self::mark(&t, &end)))
            }
            _ => Err(fail("InvalidGiftSyntax", &format!("line:{}:col:{}", t.line, t.col), "Unexpected token in expression")),
        }
    }
}

// ============================================================================
// Deterministic Desugarer -> design-converged JSON + OriginMap
// ============================================================================

fn attach_sugar_chain(item: &mut DesignItem, chain: &[SugarFrame]) {
    match item {
        DesignItem::Redline { sugar_chain, .. }
        | DesignItem::Prefer { sugar_chain, .. }
        | DesignItem::Decide { sugar_chain, .. } => *sugar_chain = chain.to_vec(),
        DesignItem::Transition(tr) => tr.sugar_chain = chain.to_vec(),
        DesignItem::ExternCapability(cap) => cap.sugar_chain = chain.to_vec(),
        _ => {}
    }
}

fn expand_design_items(
    items: Vec<DesignItem>,
    profiles: &ProfileRegistry,
    alias_map: &BTreeMap<String, String>,
    depth: usize,
    counter: &mut usize,
    max_depth: &mut usize,
    inherited_chain: &[SugarFrame],
) -> Result<Vec<DesignItem>, Diagnostic> {
    let mut out = Vec::new();
    for item in items {
        match item {
            DesignItem::SugarInvoke { alias, template, raw_args, span } => {
                let (err_line, err_col) = inherited_chain
                    .first()
                    .map(|f| (f.invoke_line, f.invoke_col))
                    .unwrap_or((span.start_line, span.start_col));
                let Some(profile_id) = alias_map.get(&alias) else {
                    return Err(fail("NeedsProfileBinding", &format!("line:{err_line}:col:{err_col}"), format!("Unknown profile alias '{alias}'")));
                };
                let (expanded_src, frame) = profiles.expand_template(
                    profile_id,
                    &template,
                    &raw_args,
                    span.start_line,
                    span.start_col,
                    depth,
                    counter,
                ).map_err(|mut d| {
                    if d.path.is_empty() {
                        d.path = format!("line:{err_line}:col:{err_col}");
                    }
                    d
                })?;
                let toks = tokenize(&expanded_src)?;
                let mut p = Parser::new(&expanded_src, toks);
                let mut parsed = p.parse_design_items_fragment()?;
                let mut chain = inherited_chain.to_vec();
                chain.push(frame);
                for sub in &mut parsed {
                    attach_sugar_chain(sub, &chain);
                }
                *max_depth = (*max_depth).max(depth + 1);
                let nested = expand_design_items(parsed, profiles, alias_map, depth + 1, counter, max_depth, &chain)?;
                out.extend(nested);
            }
            mut other => {
                if !inherited_chain.is_empty() {
                    let needs_attach = match &other {
                        DesignItem::Redline { sugar_chain, .. }
                        | DesignItem::Prefer { sugar_chain, .. }
                        | DesignItem::Decide { sugar_chain, .. } => sugar_chain.is_empty(),
                        DesignItem::Transition(tr) => tr.sugar_chain.is_empty(),
                        DesignItem::ExternCapability(cap) => cap.sugar_chain.is_empty(),
                        _ => false,
                    };
                    if needs_attach {
                        attach_sugar_chain(&mut other, inherited_chain);
                    }
                }
                out.push(other);
            }
        }
    }
    Ok(out)
}

fn lower_type(ty: &TypeRef, local_types: &BTreeSet<String>) -> Value {
    match ty {
        TypeRef::Int => json!({"tag": "scalar", "name": "int"}),
        TypeRef::Bool => json!({"tag": "scalar", "name": "bool"}),
        TypeRef::Text => json!({"tag": "scalar", "name": "text"}),
        TypeRef::Unit => json!({"tag": "scalar", "name": "unit"}),
        TypeRef::List(inner) => json!({"tag": "sequence", "item": lower_type(inner, local_types)}),
        TypeRef::Optional(inner) => json!({"tag": "variant", "cases": {"Some": lower_type(inner, local_types), "None": {"tag": "scalar", "name": "unit"}}}),
        TypeRef::Map(k, v) => json!({"tag": "map", "key": lower_type(k, local_types), "value": lower_type(v, local_types)}),
        TypeRef::Result(o, e) => json!({"tag": "variant", "cases": {"Ok": lower_type(o, local_types), "Err": lower_type(e, local_types)}}),
        TypeRef::Named(name) => {
            if local_types.contains(name) || !name.contains(':') {
                json!({"tag": "nominal", "ref": format!("local:{name}")})
            } else {
                json!({"tag": "nominal", "ref": name})
            }
        }
    }
}

struct LowerCtx<'a> {
    locator: &'a str,
    enum_ctors: BTreeMap<String, bool>, // ctor_name -> has_payload
    local_defs: BTreeSet<String>,
    used_prims: BTreeSet<String>,
    origin_map: OriginMap,
}

impl<'a> LowerCtx<'a> {
    fn make_span(&self, mark: &SpanMark, clause_name: &str, clause_kind: ClauseKind, sugar_chain: &[SugarFrame]) -> OriginSpan {
        let (start_line, start_col, end_line, end_col) = if let Some(root) = sugar_chain.first() {
            (root.invoke_line, root.invoke_col, root.invoke_line, root.invoke_col)
        } else {
            (mark.start_line, mark.start_col, mark.end_line, mark.end_col)
        };
        OriginSpan {
            file: self.locator.to_owned(),
            start_byte: mark.start,
            end_byte: mark.end,
            start_line,
            start_col,
            end_line,
            end_col,
            clause_name: clause_name.to_owned(),
            clause_kind,
            sugar_chain: sugar_chain.to_vec(),
        }
    }

    fn lower_expr(
        &mut self,
        expr: &Expr,
        pointer: &str,
        clause_name: &str,
        clause_kind: ClauseKind,
        sugar_chain: &[SugarFrame],
    ) -> Value {
        let span = self.make_span(expr.span(), clause_name, clause_kind, sugar_chain);
        self.origin_map.by_json_pointer.insert(pointer.to_owned(), span);
        match expr {
            Expr::Int(s, _) => json!({"op": "literal", "type": {"tag": "scalar", "name": "int"}, "value": s}),
            Expr::Bool(b, _) => json!({"op": "literal", "type": {"tag": "scalar", "name": "bool"}, "value": b}),
            Expr::Str(s, _) => json!({"op": "literal", "type": {"tag": "scalar", "name": "text"}, "value": s}),
            Expr::Ident(name, _) => {
                if let Some(&has_payload) = self.enum_ctors.get(name) {
                    if !has_payload {
                        return json!({"op": "variant", "constructor": name, "payload": {"op": "literal", "type": {"tag": "scalar", "name": "unit"}, "value": Value::Null}});
                    }
                }
                if name == "None" {
                    return json!({"op": "variant", "constructor": "None", "payload": {"op": "literal", "type": {"tag": "scalar", "name": "unit"}, "value": Value::Null}});
                }
                if self.local_defs.contains(name) {
                    return json!({"op": "symbol", "ref": format!("local:{name}")});
                }
                json!({"op": "var", "name": name})
            }
            Expr::Field(base, field, _) => {
                let rec = self.lower_expr(base, &format!("{pointer}/record"), clause_name, clause_kind, sugar_chain);
                json!({"op": "field", "record": rec, "name": field})
            }
            Expr::Unary(op, inner, _) => {
                if op == "!" {
                    let cv = self.lower_expr(inner, &format!("{pointer}/condition"), clause_name, clause_kind, sugar_chain);
                    json!({
                        "op": "if",
                        "condition": cv,
                        "then": {"op": "literal", "type": {"tag": "scalar", "name": "bool"}, "value": false},
                        "otherwise": {"op": "literal", "type": {"tag": "scalar", "name": "bool"}, "value": true}
                    })
                } else {
                    let v = self.lower_expr(inner, &format!("{pointer}/arguments/0"), clause_name, clause_kind, sugar_chain);
                    self.used_prims.insert("__gift_prim_neg".to_owned());
                    json!({"op": "call", "callee": {"op": "symbol", "ref": "local:__gift_prim_neg"}, "arguments": [v]})
                }
            }
            Expr::Binary(op, l, r, _) => {
                if op == "&&" {
                    let lv = self.lower_expr(l, &format!("{pointer}/condition"), clause_name, clause_kind, sugar_chain);
                    let rv = self.lower_expr(r, &format!("{pointer}/then"), clause_name, clause_kind, sugar_chain);
                    json!({"op": "if", "condition": lv, "then": rv, "otherwise": {"op": "literal", "type": {"tag": "scalar", "name": "bool"}, "value": false}})
                } else if op == "||" {
                    let lv = self.lower_expr(l, &format!("{pointer}/condition"), clause_name, clause_kind, sugar_chain);
                    let rv = self.lower_expr(r, &format!("{pointer}/otherwise"), clause_name, clause_kind, sugar_chain);
                    json!({"op": "if", "condition": lv, "then": {"op": "literal", "type": {"tag": "scalar", "name": "bool"}, "value": true}, "otherwise": rv})
                } else {
                    let prim = match op.as_str() {
                        "+" => "__gift_prim_add",
                        "-" => "__gift_prim_sub",
                        "*" => "__gift_prim_mul",
                        "<" => "__gift_prim_lt",
                        "<=" => "__gift_prim_le",
                        ">" => "__gift_prim_gt",
                        ">=" => "__gift_prim_ge",
                        "==" => "__gift_prim_eq",
                        "!=" => "__gift_prim_ne",
                        _ => "__gift_prim_eq",
                    };
                    let lv = self.lower_expr(l, &format!("{pointer}/arguments/0"), clause_name, clause_kind, sugar_chain);
                    let rv = self.lower_expr(r, &format!("{pointer}/arguments/1"), clause_name, clause_kind, sugar_chain);
                    self.used_prims.insert(prim.to_owned());
                    json!({"op": "call", "callee": {"op": "symbol", "ref": format!("local:{prim}")}, "arguments": [lv, rv]})
                }
            }
            Expr::If(c, t, e, _) => {
                let cv = self.lower_expr(c, &format!("{pointer}/condition"), clause_name, clause_kind, sugar_chain);
                let tv = self.lower_expr(t, &format!("{pointer}/then"), clause_name, clause_kind, sugar_chain);
                let ev = self.lower_expr(e, &format!("{pointer}/otherwise"), clause_name, clause_kind, sugar_chain);
                json!({"op": "if", "condition": cv, "then": tv, "otherwise": ev})
            }
            Expr::Match(scrutinee, arms, _) => {
                let sv = self.lower_expr(scrutinee, &format!("{pointer}/value"), clause_name, clause_kind, sugar_chain);
                let mut cases = Vec::new();
                for (idx, (ctor, bind, body)) in arms.iter().enumerate() {
                    let bv = self.lower_expr(body, &format!("{pointer}/cases/{idx}/body"), clause_name, clause_kind, sugar_chain);
                    let binding = bind.clone().unwrap_or_else(|| format!("_u{idx}"));
                    cases.push(json!({"constructor": ctor, "binding": binding, "body": bv}));
                }
                json!({"op": "match", "value": sv, "cases": cases})
            }
            Expr::Record(fields, _) => {
                let mut items = Vec::new();
                for (idx, (fname, fval)) in fields.iter().enumerate() {
                    let fv = self.lower_expr(fval, &format!("{pointer}/fields/{idx}/value"), clause_name, clause_kind, sugar_chain);
                    items.push(json!({"name": fname, "value": fv}));
                }
                json!({"op": "record", "fields": items})
            }
            Expr::List(items, _) => {
                let mut lowered = Vec::new();
                for (idx, it) in items.iter().enumerate() {
                    lowered.push(self.lower_expr(it, &format!("{pointer}/items/{idx}"), clause_name, clause_kind, sugar_chain));
                }
                json!({"op": "sequence", "items": lowered})
            }
            Expr::Call(callee, args, _) => {
                if let Expr::Ident(name, _) = callee.as_ref() {
                    if matches!(name.as_str(), "Ok" | "Err" | "Some") || self.enum_ctors.contains_key(name) {
                        let payload = if let Some(arg) = args.first() {
                            self.lower_expr(arg, &format!("{pointer}/payload"), clause_name, clause_kind, sugar_chain)
                        } else {
                            json!({"op": "literal", "type": {"tag": "scalar", "name": "unit"}, "value": Value::Null})
                        };
                        return json!({"op": "variant", "constructor": name, "payload": payload});
                    }
                }
                let cv = self.lower_expr(callee, &format!("{pointer}/callee"), clause_name, clause_kind, sugar_chain);
                let mut lowered_args = Vec::new();
                for (idx, arg) in args.iter().enumerate() {
                    lowered_args.push(self.lower_expr(arg, &format!("{pointer}/arguments/{idx}"), clause_name, clause_kind, sugar_chain));
                }
                json!({"op": "call", "callee": cv, "arguments": lowered_args})
            }
        }
    }
}

pub fn parse_and_desugar(
    source_text: &str,
    locator: &str,
    profiles: &ProfileRegistry,
    hole_bindings: &BTreeMap<String, Value>,
) -> Result<DesugaredSurface, Diagnostic> {
    let tokens = tokenize(source_text)?;
    let mut parser = Parser::new(source_text, tokens);
    let file = parser.parse_file()?;

    let mut local_types = BTreeSet::new();
    let mut enum_ctors = BTreeMap::new();
    for r in &file.records { local_types.insert(r.name.clone()); }
    for e in &file.enums {
        local_types.insert(e.name.clone());
        for (vname, payload) in &e.variants {
            enum_ctors.insert(vname.clone(), payload.is_some());
        }
    }
    for d in &file.designs {
        for item in &d.items {
            if let DesignItem::State { name, .. } = item {
                local_types.insert(name.clone());
            }
        }
    }

    let mut definitions = Map::new();
    let mut exports = Map::new();
    let mut obligations = SurfaceObligationTable::default();
    let mut architecture_facts = SurfaceArchitectureFacts::default();
    let mut callable_export_count = 0usize;
    let mut ctx = LowerCtx {
        locator,
        enum_ctors,
        local_defs: BTreeSet::new(),
        used_prims: BTreeSet::new(),
        origin_map: OriginMap::default(),
    };

    // Lower record and enum type definitions
    for r in &file.records {
        architecture_facts.records.push(r.name.clone());
        architecture_facts.record_decls.push((
            r.name.clone(),
            r.fields.iter().map(|(fn_, ft)| (fn_.clone(), ft.display_name())).collect(),
        ));
        let mut fields_map = Map::new();
        for (fname, fty) in &r.fields {
            fields_map.insert(fname.clone(), json!({"type": lower_type(fty, &local_types)}));
        }
        let span = ctx.make_span(&r.span, &r.name, ClauseKind::RecordType, &[]);
        ctx.origin_map.by_definition.insert(r.name.clone(), span.clone());
        ctx.origin_map.by_json_pointer.insert(format!("/definitions/{}", r.name), span);
        definitions.insert(r.name.clone(), json!({
            "kind": "core:type",
            "body": {"type": {"tag": "record", "fields": Value::Object(fields_map)}}
        }));
        exports.insert(r.name.clone(), json!({"definitionId": r.name}));
    }
    for e in &file.enums {
        architecture_facts.enums.push(e.name.clone());
        architecture_facts.enum_decls.push((
            e.name.clone(),
            e.variants.iter().map(|(vn, pt)| (vn.clone(), pt.as_ref().map(|t| t.display_name()))).collect(),
        ));
        let mut cases_map = Map::new();
        for (vname, payload) in &e.variants {
            let pty = payload.as_ref().map(|t| lower_type(t, &local_types))
                .unwrap_or_else(|| json!({"tag": "scalar", "name": "unit"}));
            cases_map.insert(vname.clone(), pty);
        }
        let span = ctx.make_span(&e.span, &e.name, ClauseKind::EnumType, &[]);
        ctx.origin_map.by_definition.insert(e.name.clone(), span.clone());
        ctx.origin_map.by_json_pointer.insert(format!("/definitions/{}", e.name), span);
        definitions.insert(e.name.clone(), json!({
            "kind": "core:type",
            "body": {"type": {"tag": "variant", "cases": Value::Object(cases_map)}}
        }));
        exports.insert(e.name.clone(), json!({"definitionId": e.name}));
    }

    let mut module_id = "GiftSurfaceModule".to_owned();
    let mut sugar_counter = 0usize;
    let mut max_sugar_depth_used = 0usize;

    for design in file.designs {
        let design_name = design.name.clone();
        if design.exported { module_id = design_name.clone(); }
        architecture_facts.designs.push(design_name.clone());
        let d_origin = ctx.make_span(&design.span, &design_name, ClauseKind::Design, &[]);
        ctx.origin_map.by_clause_id.insert(format!("design:{design_name}"), d_origin);
        let expanded_items = expand_design_items(design.items, profiles, &file.profiles, 0, &mut sugar_counter, &mut max_sugar_depth_used, &[])?;

        // Register hole bindings & transition names as local definitions first
        for item in &expanded_items {
            match item {
                DesignItem::Transition(tr) if tr.apply_expr.is_some() => { ctx.local_defs.insert(tr.name.clone()); }
                DesignItem::Decide { name, .. } if hole_bindings.contains_key(name) => {
                    ctx.local_defs.insert(name.clone());
                }
                _ => {}
            }
        }

        let design_params_json: Vec<Value> = design.params.iter()
            .map(|(pname, pty)| json!({"name": pname, "type": lower_type(pty, &local_types)}))
            .collect();

        for item in expanded_items {
            match item {
                DesignItem::State { name, fields, span } => {
                    architecture_facts.states.push((design_name.clone(), name.clone()));
                    architecture_facts.state_decls.push((
                        name.clone(),
                        fields.iter().map(|(fn_, ft)| (fn_.clone(), ft.display_name())).collect(),
                    ));
                    let mut fields_map = Map::new();
                    for (fname, fty) in &fields {
                        fields_map.insert(fname.clone(), json!({"type": lower_type(fty, &local_types)}));
                    }
                    let origin = ctx.make_span(&span, &name, ClauseKind::State, &[]);
                    ctx.origin_map.by_definition.insert(name.clone(), origin.clone());
                    ctx.origin_map.by_json_pointer.insert(format!("/definitions/{name}"), origin);
                    definitions.insert(name, json!({
                        "kind": "core:type",
                        "body": {"type": {"tag": "record", "fields": Value::Object(fields_map)}}
                    }));
                }
                DesignItem::Transition(tr) => {
                    architecture_facts.transitions.push((design_name.clone(), tr.name.clone()));
                    let origin = ctx.make_span(&tr.span, &tr.name, ClauseKind::Transition, &tr.sugar_chain);
                    ctx.origin_map.by_definition.insert(tr.name.clone(), origin.clone());
                    ctx.origin_map.by_json_pointer.insert(format!("/definitions/{}", tr.name), origin.clone());
                    ctx.origin_map.by_clause_id.insert(format!("transition:{}", tr.name), origin.clone());

                    if !tr.authorities.is_empty() {
                        obligations.authority_requirements.insert(tr.name.clone(), tr.authorities.clone());
                    }
                    if !tr.effects.is_empty() {
                        obligations.effect_declarations.insert(tr.name.clone(), tr.effects.clone());
                    }

                    let params_json: Vec<Value> = tr.params.iter()
                        .map(|(pn, pt)| json!({"name": pn, "type": lower_type(pt, &local_types)}))
                        .collect();

                    if let Some(apply_expr) = tr.apply_expr {
                        let body_val = ctx.lower_expr(
                            &apply_expr,
                            &format!("/definitions/{}/body/body", tr.name),
                            &tr.name,
                            ClauseKind::Transition,
                            &tr.sugar_chain,
                        );
                        definitions.insert(tr.name.clone(), json!({
                            "kind": "core:function",
                            "body": {
                                "parameters": params_json,
                                "returns": lower_type(&tr.returns, &local_types),
                                "body": body_val
                            }
                        }));
                        exports.insert(tr.name.clone(), json!({"definitionId": tr.name}));
                        callable_export_count += 1;
                    } else {
                        obligations.declarative_transitions.push(DeclarativeTransitionRecord {
                            name: tr.name.clone(),
                            params: tr.params.iter().map(|(pn, pt)| (pn.clone(), pt.display_name())).collect(),
                            returns: tr.returns.display_name(),
                            effects: tr.effects.clone(),
                            authorities: tr.authorities.clone(),
                            origin,
                        });
                    }

                    if let Some(when_e) = tr.when_expr {
                        let guard_name = format!("__guard_{}", tr.name);
                        let g_origin = ctx.make_span(when_e.span(), &tr.name, ClauseKind::Transition, &tr.sugar_chain);
                        ctx.origin_map.by_definition.insert(guard_name.clone(), g_origin.clone());
                        ctx.origin_map.by_json_pointer.insert(format!("/definitions/{guard_name}"), g_origin);
                        let g_body = ctx.lower_expr(
                            &when_e,
                            &format!("/definitions/{guard_name}/body/body"),
                            &tr.name,
                            ClauseKind::Transition,
                            &tr.sugar_chain,
                        );
                        definitions.insert(guard_name.clone(), json!({
                            "kind": "core:function",
                            "body": {
                                "parameters": params_json,
                                "returns": {"tag": "scalar", "name": "bool"},
                                "body": g_body
                            }
                        }));
                        exports.insert(guard_name.clone(), json!({"definitionId": guard_name}));
                        callable_export_count += 1;
                    }
                }
                DesignItem::ExternCapability(cap) => {
                    architecture_facts.capabilities.push((design_name.clone(), cap.name.clone()));
                    let origin = ctx.make_span(&cap.span, &cap.name, ClauseKind::ExternCapability, &cap.sugar_chain);
                    ctx.origin_map.by_clause_id.insert(format!("capability:{}", cap.name), origin.clone());
                    if !cap.effects.is_empty() {
                        obligations.effect_declarations.insert(cap.name.clone(), cap.effects.clone());
                    }
                    let mut all_auths = cap.authorities.clone();
                    all_auths.extend(cap.linear_authorities.iter().cloned());
                    if !all_auths.is_empty() {
                        obligations.authority_requirements.insert(cap.name.clone(), all_auths);
                    }
                    obligations.extern_capabilities.push(ExternCapabilityRecord {
                        name: cap.name,
                        params: cap.params.iter().map(|(pn, pt)| (pn.clone(), pt.display_name())).collect(),
                        returns: cap.returns.display_name(),
                        effects: cap.effects,
                        authorities: cap.authorities,
                        linear_authorities: cap.linear_authorities,
                        origin,
                    });
                }
                DesignItem::Redline { kind, name, expr, span, sugar_chain } => {
                    let prefix = match kind {
                        ClauseKind::Must => "must",
                        ClauseKind::Forbid => "forbid",
                        ClauseKind::Eventually => "eventually",
                        ClauseKind::Permit => "permit",
                        _ => "rule",
                    };
                    let clause_id = format!("{prefix}:{name}");
                    let def_name = format!("__{prefix}_{name}");
                    let origin = ctx.make_span(&span, &name, kind, &sugar_chain);
                    ctx.origin_map.by_definition.insert(def_name.clone(), origin.clone());
                    ctx.origin_map.by_json_pointer.insert(format!("/definitions/{def_name}"), origin.clone());
                    ctx.origin_map.by_clause_id.insert(clause_id.clone(), origin.clone());

                    let body_ptr = if kind == ClauseKind::Forbid {
                        format!("/definitions/{def_name}/body/body/condition")
                    } else {
                        format!("/definitions/{def_name}/body/body")
                    };
                    let raw_body = ctx.lower_expr(
                        &expr,
                        &body_ptr,
                        &name,
                        kind,
                        &sugar_chain,
                    );
                    let final_body = if kind == ClauseKind::Forbid {
                        json!({
                            "op": "if",
                            "condition": raw_body,
                            "then": {"op": "literal", "type": {"tag": "scalar", "name": "bool"}, "value": false},
                            "otherwise": {"op": "literal", "type": {"tag": "scalar", "name": "bool"}, "value": true}
                        })
                    } else { raw_body };
                    definitions.insert(def_name.clone(), json!({
                        "kind": "core:function",
                        "body": {
                            "parameters": design_params_json,
                            "returns": {"tag": "scalar", "name": "bool"},
                            "body": final_body
                        }
                    }));
                    exports.insert(def_name.clone(), json!({"definitionId": def_name}));
                    callable_export_count += 1;
                    architecture_facts.obligations_owner.insert(clause_id.clone(), design_name.clone());
                    obligations.obligations.push(ObligationEntry {
                        clause_id,
                        kind,
                        hard: true,
                        weight: None,
                        predicate_def: def_name,
                        authority_grant: false, // R5/A4: permit never mints host_grant
                        origin,
                    });
                }
                DesignItem::Prefer { name, weight, expr, span, sugar_chain } => {
                    let clause_id = format!("prefer:{name}");
                    let def_name = format!("__prefer_{name}");
                    let origin = ctx.make_span(&span, &name, ClauseKind::Prefer, &sugar_chain);
                    ctx.origin_map.by_definition.insert(def_name.clone(), origin.clone());
                    ctx.origin_map.by_json_pointer.insert(format!("/definitions/{def_name}"), origin.clone());
                    ctx.origin_map.by_clause_id.insert(clause_id.clone(), origin.clone());

                    let body = ctx.lower_expr(
                        &expr,
                        &format!("/definitions/{def_name}/body/body"),
                        &name,
                        ClauseKind::Prefer,
                        &sugar_chain,
                    );
                    definitions.insert(def_name.clone(), json!({
                        "kind": "core:function",
                        "body": {
                            "parameters": design_params_json,
                            "returns": {"tag": "scalar", "name": "bool"},
                            "body": body
                        }
                    }));
                    exports.insert(def_name.clone(), json!({"definitionId": def_name}));
                    callable_export_count += 1;
                    architecture_facts.obligations_owner.insert(clause_id.clone(), design_name.clone());
                    obligations.obligations.push(ObligationEntry {
                        clause_id,
                        kind: ClauseKind::Prefer,
                        hard: false, // R3: soft preference never overrides hard invariants
                        weight: Some(weight),
                        predicate_def: def_name,
                        authority_grant: false,
                        origin,
                    });
                }
                DesignItem::Decide { name, ty, options, reason, span, sugar_chain } => {
                    let clause_id = format!("hole:{name}");
                    let origin = ctx.make_span(&span, &name, ClauseKind::DecideHole, &sugar_chain);
                    ctx.origin_map.by_clause_id.insert(clause_id.clone(), origin.clone());
                    if let Some(bound_val) = hole_bindings.get(&name) {
                        let lit = match (&ty, bound_val) {
                            (TypeRef::Int, Value::Number(n)) => {
                                if !(n.is_i64() || n.is_u64()) {
                                    return Err(fail(
                                        "OutsideM0Carrier",
                                        &format!("line:{}:col:{}", span.start_line, span.start_col),
                                        format!("Hole binding for '{name}' violates Axiom A1 (discrete exact integers only)"),
                                    ));
                                }
                                json!({"op": "literal", "type": {"tag": "scalar", "name": "int"}, "value": n.to_string()})
                            }
                            (TypeRef::Int, Value::String(s)) => {
                                if s.parse::<num_bigint::BigInt>().is_err() {
                                    return Err(fail(
                                        "OutsideM0Carrier",
                                        &format!("line:{}:col:{}", span.start_line, span.start_col),
                                        format!("Hole binding for '{name}' violates Axiom A1 (discrete exact integers only)"),
                                    ));
                                }
                                json!({"op": "literal", "type": {"tag": "scalar", "name": "int"}, "value": s})
                            }
                            (TypeRef::Bool, Value::Bool(b)) => json!({"op": "literal", "type": {"tag": "scalar", "name": "bool"}, "value": b}),
                            (TypeRef::Text, Value::String(s)) => json!({"op": "literal", "type": {"tag": "scalar", "name": "text"}, "value": s}),
                            _ => return Err(fail("InvalidHoleBinding", &format!("line:{}:col:{}", span.start_line, span.start_col), format!("Hole binding for '{name}' does not match type {}", ty.display_name()))),
                        };
                        ctx.origin_map.by_definition.insert(name.clone(), origin.clone());
                        ctx.origin_map.by_json_pointer.insert(format!("/definitions/{name}"), origin);
                        definitions.insert(name.clone(), json!({
                            "kind": "core:constant",
                            "body": {"type": lower_type(&ty, &local_types), "value": lit}
                        }));
                        exports.insert(name.clone(), json!({"definitionId": name}));
                        callable_export_count += 1;
                    } else {
                        architecture_facts.holes_owner.insert(clause_id.clone(), design_name.clone());
                        obligations.holes.push(UnresolvedHoleRecord {
                            clause_id,
                            name,
                            expected_type: ty.display_name(),
                            options_count: options.len(),
                            reason,
                            origin,
                        });
                    }
                }
                DesignItem::Require { target, _props: _, span } => {
                    architecture_facts.dependencies.push((design_name.clone(), target.clone()));
                    let origin = ctx.make_span(&span, &target, ClauseKind::Require, &[]);
                    ctx.origin_map.by_clause_id.insert(format!("require:{target}"), origin);
                }
                DesignItem::Use { target, span } => {
                    architecture_facts.dependencies.push((design_name.clone(), target.clone()));
                    let origin = ctx.make_span(&span, &target, ClauseKind::Use, &[]);
                    ctx.origin_map.by_clause_id.insert(format!("use:{target}"), origin);
                }
                DesignItem::SugarInvoke { .. } => {}
            }
        }
    }

    for prim in &ctx.used_prims {
        let def = match prim.as_str() {
            "__gift_prim_neg" => json!({
                "kind": "core:function",
                "body": {
                    "parameters": [{"name": "a", "type": {"tag": "scalar", "name": "int"}}],
                    "returns": {"tag": "scalar", "name": "int"},
                    "body": {"op": "var", "name": "a"}
                }
            }),
            "__gift_prim_add" | "__gift_prim_sub" | "__gift_prim_mul" => json!({
                "kind": "core:function",
                "body": {
                    "parameters": [
                        {"name": "a", "type": {"tag": "scalar", "name": "int"}},
                        {"name": "b", "type": {"tag": "scalar", "name": "int"}}
                    ],
                    "returns": {"tag": "scalar", "name": "int"},
                    "body": {"op": "var", "name": "a"}
                }
            }),
            "__gift_prim_lt" | "__gift_prim_le" | "__gift_prim_gt" | "__gift_prim_ge" => json!({
                "kind": "core:function",
                "body": {
                    "parameters": [
                        {"name": "a", "type": {"tag": "scalar", "name": "int"}},
                        {"name": "b", "type": {"tag": "scalar", "name": "int"}}
                    ],
                    "returns": {"tag": "scalar", "name": "bool"},
                    "body": {"op": "literal", "type": {"tag": "scalar", "name": "bool"}, "value": true}
                }
            }),
            "__gift_prim_eq" | "__gift_prim_ne" => json!({
                "kind": "core:function",
                "body": {
                    "typeParams": [{"name": "T"}],
                    "parameters": [
                        {"name": "a", "type": {"tag": "param", "name": "T"}},
                        {"name": "b", "type": {"tag": "param", "name": "T"}}
                    ],
                    "returns": {"tag": "scalar", "name": "bool"},
                    "body": {"op": "literal", "type": {"tag": "scalar", "name": "bool"}, "value": true}
                }
            }),
            _ => continue,
        };
        definitions.insert(prim.clone(), def);
    }

    let module_json = json!({
        "schema": "gift.author-module/design-converged",
        "moduleId": module_id,
        "definitions": Value::Object(definitions),
        "exports": Value::Object(exports),
    });
    let design_converged_json = serde_json::to_vec(&module_json)
        .map_err(|e| fail("OutputFailure", "", e.to_string()))?;

    Ok(DesugaredSurface {
        module_id,
        design_converged_json,
        origin_map: ctx.origin_map,
        obligations,
        architecture_facts,
        callable_export_count,
        source_bytes: source_text.len(),
        sugar_expansions_used: sugar_counter,
        max_sugar_depth_used,
    })
}
