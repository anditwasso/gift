//! @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0

use super::*;

/// Hard recursion depth limit to prevent stack overflow on deeply nested CST/HIR trees.
pub const MAX_RECURSION_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LowerDiagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HirType {
    Unit,
    Never,
    Bool,
    Int,
    Float,
    Str,
    Duration,
    Decimal {
        unit: String,
        scale: u8,
    },
    List(Box<HirType>),
    Set(Box<HirType>),
    Map(Box<HirType>, Box<HirType>),
    /// Statically-known, non-capturing function pointer signature.
    Fn {
        params: Vec<HirType>,
        ret: Box<HirType>,
    },
    Named(String, Vec<HirType>),
    Unknown,
}

impl HirType {
    pub fn is_never(&self) -> bool {
        matches!(self, Self::Never)
    }

    pub fn unify(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Never, t) | (t, Self::Never) => t.clone(),
            (Self::Unknown, t) | (t, Self::Unknown) => t.clone(),
            (
                Self::Decimal {
                    unit: u1,
                    scale: s1,
                },
                Self::Decimal {
                    unit: u2,
                    scale: s2,
                },
            ) if u1 == u2 => Self::Decimal {
                unit: u1.clone(),
                scale: (*s1).max(*s2),
            },
            (a, b) if a == b => a.clone(),
            _ => Self::Unknown,
        }
    }

    /// Returns whether this type contains any unresolved component (`Unknown` or nested `Unknown`).
    ///
    /// Used to reject forms that Rust cannot infer: annotations like `BTreeMap<_, _>` without
    /// key/value type evidence in the initializer would fail with `E0282` in `rustc` and must be rejected during lowering.
    pub fn has_unknown(&self) -> bool {
        match self {
            Self::Unknown => true,
            Self::List(t) | Self::Set(t) => t.has_unknown(),
            Self::Map(k, v) => k.has_unknown() || v.has_unknown(),
            Self::Fn { params, ret } => params.iter().any(Self::has_unknown) || ret.has_unknown(),
            Self::Named(_, args) => args.iter().any(Self::has_unknown),
            _ => false,
        }
    }

    /// Returns whether this type is `Copy` on the Rust side.
    ///
    /// Gift value semantics allow reusing any value freely, whereas Rust moves `String`/`Vec`/`BTreeMap`/structs.
    /// The emitter therefore inserts `.clone()` on non-`Copy` types in value positions to prevent `use of moved value`,
    /// while skipping `.clone()` for `Copy` types to avoid redundant `i64.clone()` calls.
    pub fn is_copy(&self) -> bool {
        matches!(
            self,
            Self::Unit
                | Self::Never
                | Self::Bool
                | Self::Int
                | Self::Float
                | Self::Duration
                | Self::Decimal { .. }
                | Self::Fn { .. }
        )
    }

    pub fn to_rust0(&self) -> String {
        match self {
            Self::Unit => "()".to_string(),
            Self::Never => "!".to_string(),
            Self::Bool => "bool".to_string(),
            Self::Int => "i64".to_string(),
            Self::Float => "f64".to_string(),
            Self::Str => "String".to_string(),
            Self::Duration => "u64".to_string(),
            Self::Decimal { .. } => "i128".to_string(),
            Self::List(t) => format!("Vec<{}>", t.to_rust0()),
            Self::Set(t) => format!("std::collections::BTreeSet<{}>", t.to_rust0()),
            Self::Map(k, v) => format!(
                "std::collections::BTreeMap<{}, {}>",
                k.to_rust0(),
                v.to_rust0()
            ),
            Self::Fn { params, ret } => {
                let args: Vec<String> = params.iter().map(Self::to_rust0).collect();
                format!("fn({}) -> {}", args.join(", "), ret.to_rust0())
            }
            Self::Named(n, args) if args.is_empty() => n.clone(),
            Self::Named(n, args) => {
                let inner: Vec<String> = args.iter().map(Self::to_rust0).collect();
                format!("{}<{}>", n, inner.join(", "))
            }
            Self::Unknown => "_".to_string(),
        }
    }
}

/// Built-in diverging primitives. Must match the built-in table registered in `DirectLowerer::new` verbatim
/// to prevent dangling symbols accepted during lowering but missing during emission.
pub const BUILTIN_DIVERGING: [&str; 4] = ["reject", "abort", "halt", "fail"];

/// Single source of truth for the pure-method registry: `(receiver_type, method_name, arg_count) -> result_type`.
///
/// Design discipline: **the emitter only recognizes entries in this table**. Unregistered combinations fail during
/// lowering with [`E-LOW-UNSUPPORTED-METHOD`] so invalid method names never reach emission, ensuring `giftc check`
/// passing is sufficient for `giftc build` compilability.
///
/// Semantic contract (aligned with `SPEC-M4` §2.4):
///
///   Out-of-bounds `List.get(i)` returns the element type's zero value, isomorphic to missing-key `Map.get(k)` --
///   both are **total functions**; callers needing branching should use `match` or `when` with length checks.
///
///   All methods take an immutable receiver (`&recv`), matching FE-04 pure value methods.
pub(super) fn resolve_pure_method(
    receiver: &HirType,
    method: &str,
    argc: usize,
) -> Option<HirType> {
    use HirType::{Bool, Duration, Float, Int, List, Map, Set, Str};
    let arity_ok = |n: usize| argc == n;
    match (receiver, method) {
        // Shared collection and sequence observers
        (Set(_) | List(_), "contains") if arity_ok(1) => Some(Bool),
        (Set(_) | List(_), "is_empty") if arity_ok(0) => Some(Bool),
        (Set(_) | List(_), "len") if arity_ok(0) => Some(Int),
        (Set(t), "to_list") | (List(t), "to_list") if arity_ok(0) => Some(List(t.clone())),
        (Set(_), "is_disjoint") if arity_ok(1) => Some(Bool),
        (List(t), "get") if arity_ok(1) => Some((**t).clone()),
        // Map
        (Map(k, _), "contains") if arity_ok(1) => Some(Bool),
        (Map(_, _), "is_empty") if arity_ok(0) => Some(Bool),
        (Map(_, _), "len") if arity_ok(0) => Some(Int),
        (Map(_, v), "get") if arity_ok(1) => Some((**v).clone()),
        // Str
        (Str, "contains") if arity_ok(1) => Some(Bool),
        (Str, "is_empty") if arity_ok(0) => Some(Bool),
        (Str, "len") if arity_ok(0) => Some(Int),
        // String conversion
        (Int | Bool | Str | Float | Duration | HirType::Decimal { .. }, "to_string")
            if arity_ok(0) =>
        {
            Some(Str)
        }
        // Treat unknown receiver types as unregistered (prefer reporting an error over emitting suspect code)
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirModule {
    pub items: Vec<HirItem>,
    pub diagnostics: Vec<LowerDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HirItem {
    Unit(HirUnit),
    Port(HirPort),
    Decide(HirDecide),
    Invariant(HirInvariant),
    TopConst {
        name: String,
        ty: HirType,
        value: HirExpr,
    },
    Type(HirTypeDecl),
    Fn(HirFnDecl),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirTypeDecl {
    pub name: String,
    pub visibility: Visibility,
    pub fields: Vec<(String, HirType)>,
    pub field_defaults: Vec<(String, HirExpr)>,
    pub variants: Vec<String>,
    pub methods: Vec<HirFnDecl>,
    pub invariants: Vec<HirTypeInvariant>,
    pub alias_target: Option<HirType>,
    pub refinement: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirFnDecl {
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<(String, HirType)>,
    pub ret_ty: HirType,
    pub effects: Vec<String>,
    pub body_src: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirUnit {
    pub name: String,
    pub visibility: Visibility,
    pub fields: Vec<(String, HirType)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirPort {
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<(String, HirType)>,
    pub ret_ty: HirType,
    pub within: Option<HirExpr>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirDecide {
    pub name: String,
    pub visibility: Visibility,
    pub params: Vec<(String, HirType)>,
    pub ret_ty: HirType,
    pub within: Option<HirExpr>,
    pub round_mode: Option<String>,
    pub body: HirBlock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirInvariant {
    pub kind: InvariantKind,
    pub name: String,
    pub body: HirBlock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirTypeInvariant {
    pub kind: InvariantKind,
    pub predicate: HirExpr,
    pub proof_by: Option<String>,
    pub proof_body: Option<HirBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirBlock {
    pub stmts: Vec<HirStmt>,
    pub ty: HirType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HirStmt {
    Bind {
        pattern: HirPattern,
        ty: HirType,
        value: HirExpr,
    },
    Check {
        cond: HirExpr,
        within: Option<HirExpr>,
        else_block: HirBlock,
    },
    BoundedFor {
        var: String,
        iter: HirExpr,
        step: Option<HirExpr>,
        fuel_bound: Option<HirExpr>,
        body: HirBlock,
    },
    StateTransition {
        target: HirExpr,
        op: TransitionOp,
        value: HirExpr,
    },
    Expr(HirExpr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirExpr {
    pub kind: HirExprKind,
    pub ty: HirType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HirExprKind {
    Literal(Literal),
    Wildcard,
    Var(String),
    Break,
    Continue,
    Unary {
        op: UnaryOp,
        expr: Box<HirExpr>,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<HirExpr>,
        rhs: Box<HirExpr>,
    },
    Call {
        callee: String,
        args: Vec<(Option<String>, HirExpr)>,
    },
    IndirectCall {
        callee: Box<HirExpr>,
        args: Vec<(Option<String>, HirExpr)>,
    },
    Lambda {
        name: String,
        params: Vec<(String, HirType)>,
        body: Box<HirExpr>,
    },
    Construct {
        type_name: String,
        fields: Vec<(Option<String>, HirExpr)>,
    },
    /// Zero-mutable-receiver method call: always lowered with an immutable borrow `&receiver`.
    PureMethodCall {
        receiver: Box<HirExpr>,
        method: String,
        args: Vec<(Option<String>, HirExpr)>,
    },
    FieldAccess {
        receiver: Box<HirExpr>,
        field: String,
    },
    Index {
        target: Box<HirExpr>,
        index: Box<HirExpr>,
    },
    ListLit(Vec<HirExpr>),
    MapLit(Vec<(HirExpr, HirExpr)>),
    SetLit(Vec<HirExpr>),
    When {
        cond: Box<HirExpr>,
        then_block: HirBlock,
        else_block: Option<HirBlock>,
    },
    Match {
        scrutinee: Box<HirExpr>,
        arms: Vec<HirMatchArm>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirMatchArm {
    pub pattern: HirPattern,
    pub body: HirBlock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HirPattern {
    Wildcard,
    Literal(Literal),
    Ident(String),
    Construct {
        name: String,
        fields: Vec<(String, Option<HirPattern>)>,
    },
}
