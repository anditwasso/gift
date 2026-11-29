//! @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use crate::unified_lexer::{Span, Visibility};

/// Syntax parser diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDiagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstProgram {
    pub items: Vec<CstItem>,
    pub diagnostics: Vec<ParseDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstTypeDecl {
    pub name: String,
    pub type_params: Vec<String>,
    pub fields: Vec<(String, String)>,
    pub field_defaults: Vec<(String, Expr)>,
    pub variants: Vec<String>,
    pub variant_payloads: Vec<(String, Vec<String>)>,
    pub methods: Vec<CstFnDecl>,
    pub invariants: Vec<TypeInvariantDecl>,
    pub alias_target: Option<String>,
    pub refinement: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstFnDecl {
    pub name: String,
    pub type_params: Vec<String>,
    pub params: Vec<(String, String)>,
    pub ret_type: Option<String>,
    pub effects: Vec<String>,
    pub body_src: String,
    /// ADR-074: Preserves the parsed function body CST block for LSP incomplete-input completion recovery and direct downstream traversal.
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CstItem {
    Unit(UnitDecl),
    Port(PortDecl),
    Decide(DecideDecl),
    Invariant(InvariantDecl),
    TopBind(BindStmt),
    Type(CstTypeDecl),
    Fn(CstFnDecl),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitDecl {
    pub name: String,
    pub visibility: Visibility,
    pub fields: Vec<FieldDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDecl {
    pub name: String,
    pub ty: CstType,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortMethodDecl {
    pub name: String,
    pub params: Vec<ParamDecl>,
    pub ret_ty: Option<CstType>,
    pub within: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortDecl {
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<ParamDecl>,
    pub ret_ty: Option<CstType>,
    pub within: Option<Expr>,
    pub methods: Vec<PortMethodDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecideDecl {
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<ParamDecl>,
    pub ret_ty: Option<CstType>,
    pub within: Option<Expr>,
    pub round_mode: Option<String>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamDecl {
    pub name: String,
    pub ty: CstType,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvariantKind {
    Always,
    Keep,
    Never,
}

/// Invariant clause retained from a `type` body for semantic checking and lowering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeInvariantDecl {
    pub kind: InvariantKind,
    pub predicate: Expr,
    pub proof_by: Option<String>,
    pub proof_body: Option<Block>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantDecl {
    pub kind: InvariantKind,
    pub name: String,
    /// ADR-074: Optional evidence-slot path for `always`/`keep`/`never ... by Path`.
    pub proof_by: Option<String>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CstType {
    Named {
        name: String,
        args: Vec<CstType>,
        span: Span,
    },
    List {
        elem: Box<CstType>,
        span: Span,
    },
    Map {
        key: Box<CstType>,
        val: Box<CstType>,
        span: Span,
    },
    Fn {
        params: Vec<CstType>,
        ret: Box<CstType>,
        span: Span,
    },
    Unit(Span),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionOp {
    Assign,    // <-
    AddAssign, // +=
    SubAssign, // -=
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindStmt {
    pub pattern: Pattern,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Bind(BindStmt),
    Check {
        cond: Expr,
        within: Option<Expr>,
        else_block: Block,
        span: Span,
    },
    For {
        var: String,
        iter: Expr,
        step: Option<Expr>,
        within: Option<Expr>,
        body: Block,
        span: Span,
    },
    When(WhenExpr),
    Match(MatchExpr),
    StateTransition {
        target: Expr,
        op: TransitionOp,
        value: Expr,
        span: Span,
    },
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhenExpr {
    pub cond: Box<Expr>,
    pub then_block: Block,
    pub else_branch: Option<Box<ElseBranch>>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElseBranch {
    ElseWhen(WhenExpr),
    ElseBlock(Block),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchExpr {
    pub scrutinee: Box<Expr>,
    pub arms: Vec<MatchArm>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub body: MatchArmBody,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchArmBody {
    Block(Block),
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Wildcard(Span),
    Literal(Literal, Span),
    Ident(String, Span),
    Construct {
        name: String,
        fields: Vec<PatternField>,
        /// ADR-074: Whether the pattern ends with a trailing `..` rest wildcard omitting remaining fields (e.g., `Order(id, ..)`).
        has_rest: bool,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternField {
    pub name: String,
    pub binding: Option<Pattern>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Not,
    Neg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Range,
    RangeInclusive,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallArg {
    Positional(Expr),
    Named {
        name: String,
        value: Expr,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    Int(String),
    Float(String),
    Duration(String),
    Unit {
        raw: String,
        value: String,
        unit: String,
        scale: u8,
    },
    Str(String),
    Bool(bool),
}

/// Parses a unit-suffixed integer or fixed-point decimal lexeme into `Literal::Unit`.
pub fn parse_cst_unit_literal(raw: &str) -> Literal {
    if let Ok(parsed) = crate::decimal_units_lowering::parse_unit_literal(raw) {
        let value = raw
            .strip_suffix(parsed.unit.as_str())
            .unwrap_or(raw)
            .to_string();
        Literal::Unit {
            raw: raw.to_string(),
            value,
            unit: parsed.unit,
            scale: parsed.scale,
        }
    } else {
        let split_idx = raw
            .find(|c: char| !c.is_ascii_digit() && c != '_' && c != '.' && c != '-' && c != '+')
            .unwrap_or(raw.len());
        let (val, unit) = raw.split_at(split_idx);
        let scale = val
            .split_once('.')
            .map(|(_, frac)| frac.bytes().filter(|b| b.is_ascii_digit()).count() as u8)
            .unwrap_or(0);
        Literal::Unit {
            raw: raw.to_string(),
            value: val.to_string(),
            unit: unit.to_string(),
            scale,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Literal(Literal, Span),
    Wildcard(Span),
    Ident {
        name: String,
        span: Span,
    },
    Break(Span),
    Continue(Span),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
        span: Span,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    Call {
        callee: String,
        args: Vec<CallArg>,
        span: Span,
    },
    /// A call through a first-class function value, such as `(f)(x)`.
    IndirectCall {
        callee: Box<Expr>,
        args: Vec<CallArg>,
        span: Span,
    },
    /// FE-01 parenthesized constructor syntax: `Vault(k: v)`.
    Construct {
        type_name: String,
        args: Vec<CallArg>,
        span: Span,
    },
    MethodCall {
        receiver: Box<Expr>,
        method: String,
        args: Vec<CallArg>,
        span: Span,
    },
    FieldAccess {
        receiver: Box<Expr>,
        field: String,
        span: Span,
    },
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
        /// ADR-074: Additional dimensions for multidimensional indexing (e.g., `[j]` in `m[i, j]`; empty for 1-D indexing).
        extra_indices: Vec<Expr>,
        span: Span,
    },
    ListLit {
        elements: Vec<Expr>,
        span: Span,
    },
    /// Bracketed map literal: `[k: v]` / `[:]`.
    MapLit {
        entries: Vec<(Expr, Expr)>,
        span: Span,
    },
    /// `Set([...])` set literal.
    SetLit {
        elements: Vec<Expr>,
        span: Span,
    },
    When(WhenExpr),
    Match(MatchExpr),
    /// ADR-074 LSP live-completion recovery: preserves the receiver subtree when `expr.` is followed by a newline or `}` instead of discarding the function body.
    IncompleteMemberAccess {
        base: Box<Expr>,
        span: Span,
    },
    /// ADR-074 LSP live-completion recovery: preserves a leading-dot placeholder node when `== .` or `else .` is followed by a newline or `}` instead of discarding the function body.
    IncompleteLeadingDotVariant {
        span: Span,
    },
    /// Postfix error/outcome propagation operator `expr?`.
    Try {
        expr: Box<Expr>,
        span: Span,
    },
    /// A non-capturing function value. Captures are rejected during semantic lowering.
    Lambda {
        params: Vec<LambdaParam>,
        body: Box<Expr>,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LambdaParam {
    pub name: String,
    pub ty: Option<CstType>,
    pub span: Span,
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Self::Literal(_, s)
            | Self::Wildcard(s)
            | Self::Ident { span: s, .. }
            | Self::Break(s)
            | Self::Continue(s)
            | Self::Unary { span: s, .. }
            | Self::Binary { span: s, .. }
            | Self::Call { span: s, .. }
            | Self::IndirectCall { span: s, .. }
            | Self::Construct { span: s, .. }
            | Self::MethodCall { span: s, .. }
            | Self::FieldAccess { span: s, .. }
            | Self::Index { span: s, .. }
            | Self::ListLit { span: s, .. }
            | Self::MapLit { span: s, .. }
            | Self::SetLit { span: s, .. }
            | Self::IncompleteMemberAccess { span: s, .. }
            | Self::IncompleteLeadingDotVariant { span: s }
            | Self::Try { span: s, .. }
            | Self::Lambda { span: s, .. } => *s,
            Self::When(w) => w.span,
            Self::Match(m) => m.span,
        }
    }
}

impl CstType {
    pub fn span(&self) -> Span {
        match self {
            Self::Named { span, .. }
            | Self::List { span, .. }
            | Self::Map { span, .. }
            | Self::Fn { span, .. }
            | Self::Unit(span) => *span,
        }
    }
}

impl Pattern {
    pub fn span(&self) -> Span {
        match self {
            Self::Wildcard(s)
            | Self::Literal(_, s)
            | Self::Ident(_, s)
            | Self::Construct { span: s, .. } => *s,
        }
    }
}

fn write_cst_type(ty: &CstType, out: &mut String) {
    match ty {
        CstType::Named { name, args, .. } => {
            out.push_str(name);
            if !args.is_empty() {
                out.push('<');
                for (idx, arg) in args.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    write_cst_type(arg, out);
                }
                out.push('>');
            }
        }
        CstType::List { elem, .. } => {
            out.push('[');
            write_cst_type(elem, out);
            out.push(']');
        }
        CstType::Map { key, val, .. } => {
            out.push('[');
            write_cst_type(key, out);
            out.push_str(": ");
            write_cst_type(val, out);
            out.push(']');
        }
        CstType::Fn { params, ret, .. } => {
            out.push_str("Fn(");
            for (idx, param) in params.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                write_cst_type(param, out);
            }
            out.push_str(") -> ");
            write_cst_type(ret, out);
        }
        CstType::Unit(_) => out.push_str("()"),
    }
}

pub(super) fn format_cst_type(ty: &CstType) -> String {
    if let CstType::Named { name, args, .. } = ty
        && args.is_empty()
    {
        return name.clone();
    }
    let mut out = String::with_capacity(24);
    write_cst_type(ty, &mut out);
    out
}
