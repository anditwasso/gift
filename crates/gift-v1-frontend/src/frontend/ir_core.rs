// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)
//! Core IR/AST data structures, source spans, and frontend diagnostics for `gift-v1-frontend`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

// ============================================================================
// Spans & Diagnostics
// ============================================================================

/// Source byte/line/column span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
}

impl Span {
    pub const fn new(start: usize, end: usize, line: usize, col: usize) -> Self {
        Self {
            start,
            end,
            line,
            col,
        }
    }

    pub const fn zero() -> Self {
        Self {
            start: 0,
            end: 0,
            line: 1,
            col: 1,
        }
    }
}

impl Default for Span {
    fn default() -> Self {
        Self::zero()
    }
}

/// Structured frontend diagnostic with deterministic error code and span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrontendDiag {
    pub code: String,
    pub message: String,
    pub span: Span,
}

impl FrontendDiag {
    pub fn new(code: impl Into<String>, message: impl Into<String>, span: Span) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            span,
        }
    }
}

impl fmt::Display for FrontendDiag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} (line {}, col {})",
            self.code, self.message, self.span.line, self.span.col
        )
    }
}

impl std::error::Error for FrontendDiag {}

// ============================================================================
// AST
// ============================================================================

/// Supported Gift v1 types (primitives, nominal records/enums, generic collections, and first-class pure function types).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Type {
    Int,
    Bool,
    Named(String),
    Generic {
        name: String,
        args: Vec<Type>,
    },
    Fn {
        params: Vec<Type>,
        ret: Box<Type>,
    },
}

impl Default for Type {
    fn default() -> Self {
        Self::Int
    }
}

impl Type {
    pub fn fn_type(params: Vec<Type>, ret: Type) -> Self {
        Self::Fn {
            params,
            ret: Box::new(ret),
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Int => "Int",
            Self::Bool => "Bool",
            Self::Named(name) => name.as_str(),
            Self::Generic { name, .. } => name.as_str(),
            Self::Fn { .. } => "Fn",
        }
    }

    pub fn as_rust_str(&self) -> &str {
        match self {
            Self::Int => "i128",
            Self::Bool => "bool",
            Self::Named(name) => name.as_str(),
            Self::Generic { name, .. } => name.as_str(),
            Self::Fn { .. } => "fn",
        }
    }

    pub fn to_gift_string(&self) -> String {
        match self {
            Self::Int => "Int".to_string(),
            Self::Bool => "Bool".to_string(),
            Self::Named(name) => name.clone(),
            Self::Generic { name, args } => {
                let inner: Vec<String> = args.iter().map(Self::to_gift_string).collect();
                format!("{name}<{}>", inner.join(", "))
            }
            Self::Fn { params, ret } => {
                let rendered: Vec<String> = params.iter().map(Self::to_gift_string).collect();
                format!("Fn({}) -> {}", rendered.join(", "), ret.to_gift_string())
            }
        }
    }

    pub fn to_collection_type(&self) -> crate::collections_lowering::CollectionType {
        use crate::collections_lowering::CollectionType;
        match self {
            Self::Int => CollectionType::Named("i128".to_string()),
            Self::Bool => CollectionType::Named("bool".to_string()),
            Self::Named(name) => CollectionType::Named(name.clone()),
            Self::Generic { name, args } => match (name.as_str(), args.as_slice()) {
                ("Option", [inner]) => CollectionType::Option(Box::new(inner.to_collection_type())),
                ("Vec", [inner]) => CollectionType::Vec(Box::new(inner.to_collection_type())),
                ("BTreeMap", [k, v]) => CollectionType::BTreeMap(
                    Box::new(k.to_collection_type()),
                    Box::new(v.to_collection_type()),
                ),
                ("Result", [ok, err]) => CollectionType::Result(
                    Box::new(ok.to_collection_type()),
                    Box::new(err.to_collection_type()),
                ),
                _ => {
                    let inner: Vec<String> = args.iter().map(Self::to_rust_string).collect();
                    CollectionType::Named(format!("{name}<{}>", inner.join(", ")))
                }
            },
            Self::Fn { .. } => CollectionType::Named(self.to_rust_string()),
        }
    }

    pub fn to_rust_string(&self) -> String {
        match self {
            Self::Int => "i128".to_string(),
            Self::Bool => "bool".to_string(),
            Self::Named(name) => name.clone(),
            Self::Generic { .. } => {
                let col = self.to_collection_type();
                crate::collections_lowering::lower_collection_type_to_rust(&col)
                    .unwrap_or_else(|_| self.to_gift_string())
            }
            Self::Fn { params, ret } => {
                let rendered: Vec<String> = params.iter().map(Self::to_rust_string).collect();
                format!("fn({}) -> {}", rendered.join(", "), ret.to_rust_string())
            }
        }
    }
}

/// Binary operators supported in Gift v1 expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BinOp {
    CheckedAdd,
    CheckedSub,
    CheckedMul,
    CheckedDiv,
    CheckedMod,
    Add,
    Sub,
    Mul,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

/// Top-level `module foo.bar;` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleDecl {
    pub path: Vec<String>,
    pub span: Span,
}

/// Top-level `use std.db;` or `use std.db.query;` import declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UseDecl {
    pub path: Vec<String>,
    pub span: Span,
}

/// State field inside a `design Name { ... }` state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignStateDecl {
    pub name: String,
    pub ty: Type,
    pub init: i128,
    pub span: Span,
}

/// Command handler `on Cmd(param: Int) when guard { field = expr; }` inside a `design`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignOnDecl {
    pub cmd_name: String,
    pub param_name: String,
    pub param_ty: Type,
    pub guard: Option<Expr>,
    pub updates: Vec<(String, Expr)>,
    pub span: Span,
}

/// Specification clause inside a `design` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DesignSpecItem {
    Must(Expr),
    ConservesSingle(String),
    ConservesPair(String, String),
}

/// Top-level `design Name { ... }` state machine declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignDecl {
    pub name: String,
    pub states: Vec<DesignStateDecl>,
    pub transitions: Vec<DesignOnDecl>,
    pub specs: Vec<DesignSpecItem>,
    pub span: Span,
}

/// Polarity/kind of a type-level or top-level invariant clause (`always` / `keep` / `never`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum TypeInvariantKind {
    #[default]
    Always,
    Keep,
    Never,
}

/// Invariant clause declared inside a `type` record body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeInvariantDecl {
    pub kind: TypeInvariantKind,
    pub expr: Expr,
    #[serde(default)]
    pub proof_by: Option<String>,
    #[serde(default)]
    pub proof_body: Option<Block>,
    #[serde(default)]
    pub span: Span,
}

impl TypeInvariantDecl {
    pub fn new(kind: TypeInvariantKind, expr: Expr, span: Span) -> Self {
        Self {
            kind,
            expr,
            proof_by: None,
            proof_body: None,
            span,
        }
    }

    pub fn with_proof(
        kind: TypeInvariantKind,
        expr: Expr,
        proof_by: Option<String>,
        proof_body: Option<Block>,
        span: Span,
    ) -> Self {
        Self {
            kind,
            expr,
            proof_by,
            proof_body,
            span,
        }
    }
}

/// General top-level specification declaration (`always` / `keep` / `never`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecDecl {
    pub name: String,
    pub kind: TypeInvariantKind,
    #[serde(default)]
    pub params: Vec<Param>,
    pub expr: Expr,
    #[serde(default)]
    pub proof_by: Option<String>,
    #[serde(default)]
    pub proof_body: Option<Block>,
    #[serde(default)]
    pub span: Span,
}

impl SpecDecl {
    pub fn new(name: impl Into<String>, kind: TypeInvariantKind, expr: Expr, span: Span) -> Self {
        Self {
            name: name.into(),
            kind,
            params: Vec::new(),
            expr,
            proof_by: None,
            proof_body: None,
            span,
        }
    }

    pub fn with_proof(
        name: impl Into<String>,
        kind: TypeInvariantKind,
        params: Vec<Param>,
        expr: Expr,
        proof_by: Option<String>,
        proof_body: Option<Block>,
        span: Span,
    ) -> Self {
        Self {
            name: name.into(),
            kind,
            params,
            expr,
            proof_by,
            proof_body,
            span,
        }
    }
}

/// Top-level parsed Gift v1 program.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Program {
    #[serde(default)]
    pub module: Option<ModuleDecl>,
    #[serde(default)]
    pub uses: Vec<UseDecl>,
    #[serde(default)]
    pub records: Vec<RecordDecl>,
    #[serde(default)]
    pub enums: Vec<EnumDecl>,
    #[serde(default)]
    pub specs: Vec<SpecConservesDecl>,
    #[serde(default)]
    pub spec_decls: Vec<SpecDecl>,
    #[serde(default)]
    pub effects: Vec<EffectDecl>,
    #[serde(default)]
    pub designs: Vec<DesignDecl>,
    #[serde(default)]
    pub functions: Vec<FnDecl>,
}

impl Program {
    pub fn empty() -> Self {
        Self::default()
    }
}

/// Named field inside a `type Name = { field: Type, ... };` record declaration.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RecordField {
    pub name: String,
    pub ty: Type,
    #[serde(default)]
    pub default: Option<Expr>,
    #[serde(default)]
    pub span: Span,
}

impl RecordField {
    pub fn new(name: impl Into<String>, ty: Type, span: Span) -> Self {
        Self {
            name: name.into(),
            ty,
            default: None,
            span,
        }
    }

    pub fn with_default(name: impl Into<String>, ty: Type, default: Expr, span: Span) -> Self {
        Self {
            name: name.into(),
            ty,
            default: Some(default),
            span,
        }
    }
}

/// Top-level record type declaration `type Ledger = { from_bal: Int, to_bal: Int };`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RecordDecl {
    pub name: String,
    #[serde(default)]
    pub fields: Vec<RecordField>,
    #[serde(default)]
    pub methods: Vec<FnDecl>,
    #[serde(default)]
    pub invariants: Vec<TypeInvariantDecl>,
    /// True when the declaration originated from a `unit <Name>` nominal-unit item.
    ///
    /// P-1 nominal units are statically checked for dimensional compatibility
    /// (`E-TYP-UNIT-MISMATCH`) and carry no runtime payload distinction, so Rust-0
    /// codegen erases them to an `i128` type alias instead of a zero-sized struct.
    #[serde(default)]
    pub is_unit: bool,
    #[serde(default)]
    pub span: Span,
}

impl RecordDecl {
    pub fn new(name: impl Into<String>, fields: Vec<RecordField>, span: Span) -> Self {
        Self {
            name: name.into(),
            fields,
            methods: Vec::new(),
            invariants: Vec::new(),
            is_unit: false,
            span,
        }
    }

    pub fn unit(name: impl Into<String>, fields: Vec<RecordField>, span: Span) -> Self {
        Self {
            name: name.into(),
            fields,
            methods: Vec::new(),
            invariants: Vec::new(),
            is_unit: true,
            span,
        }
    }
}

/// Top-level enum type declaration `type TxKind = Transfer | Fee | Refund;`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EnumDecl {
    pub name: String,
    #[serde(default)]
    pub variants: Vec<String>,
    #[serde(default)]
    pub variant_payloads: Vec<(String, Vec<Type>)>,
    #[serde(default)]
    pub span: Span,
}

impl EnumDecl {
    pub fn new(name: impl Into<String>, variants: Vec<String>, span: Span) -> Self {
        Self {
            name: name.into(),
            variants,
            variant_payloads: Vec::new(),
            span,
        }
    }

    pub fn with_payloads(
        name: impl Into<String>,
        variants: Vec<String>,
        variant_payloads: Vec<(String, Vec<Type>)>,
        span: Span,
    ) -> Self {
        Self {
            name: name.into(),
            variants,
            variant_payloads,
            span,
        }
    }

    pub fn payload_types(&self, variant: &str) -> Option<&[Type]> {
        self.variant_payloads
            .iter()
            .find(|(vname, _)| vname == variant)
            .map(|(_, tys)| tys.as_slice())
    }
}

/// Top-level conservation law `spec conserves name(a: Int, b: Int, amt: Int);`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecConservesDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub span: Span,
}

/// Operation signature inside an `effect Name { ... }` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectOp {
    pub name: String,
    pub params: Vec<Param>,
    pub ret_ty: Type,
    pub span: Span,
}

/// Top-level `effect Name;` or `effect Name { ... }` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectDecl {
    pub name: String,
    pub ops: Vec<EffectOp>,
    pub span: Span,
}

/// Function parameter `name: Type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

/// Top-level function declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnDecl {
    pub name: String,
    pub type_params: Vec<String>,
    pub params: Vec<Param>,
    pub ret_ty: Type,
    pub effects: BTreeSet<String>,
    pub body: Block,
    pub span: Span,
}

/// Statement block with optional bare trailing return expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

/// Statement inside a function or expression block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stmt {
    Let {
        name: String,
        ty: Option<Type>,
        value: Expr,
        span: Span,
    },
    Var {
        name: String,
        ty: Option<Type>,
        value: Expr,
        span: Span,
    },
    Assign {
        name: String,
        value: Expr,
        span: Span,
    },
    For {
        var: String,
        start: Expr,
        end: Expr,
        body: Block,
        span: Span,
    },
    Return {
        value: Expr,
        span: Span,
    },
    Expr {
        expr: Expr,
        span: Span,
    },
}

/// Expression AST nodes parsed by the Pratt parser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Expr {
    IntLit(i128),
    DecimalLit {
        raw: String,
        mantissa: i128,
        scale: u8,
    },
    DurationLit {
        raw: String,
        millis: i128,
    },
    BoolLit(bool),
    StrLit(String),
    Var(String),
    UnaryNeg(Box<Expr>),
    UnaryNot(Box<Expr>),
    BinOp {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    If {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
    Perform {
        effect_name: String,
        op: String,
        args: Vec<Expr>,
    },
    RecordLit {
        type_name: String,
        fields: Vec<(String, Expr)>,
    },
    FieldAccess {
        target: Box<Expr>,
        field: String,
    },
    EnumVariant {
        enum_name: String,
        variant: String,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    Block(Block),
}

/// A single `EnumName.Variant => expr` arm inside a `match` expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchArm {
    pub enum_name: String,
    pub variant: String,
    pub body: Expr,
    pub span: Span,
}
