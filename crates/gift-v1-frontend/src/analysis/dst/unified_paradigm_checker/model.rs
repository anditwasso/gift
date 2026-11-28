//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0

use std::collections::BTreeMap;
use std::fmt;

use crate::llm_compact_diag::SourceSpan;

/// Default static upper bound for bounded `for` loops when not overridden by policy.
pub const DEFAULT_MAX_LOOP_BOUND: u64 = 1_000_000;

/// Core type representation for paradigm and pattern-matrix checking.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TypeSig {
    Unit,
    Never,
    Bool,
    Int,
    UInt,
    Dec,
    Str,
    Tuple(Vec<TypeSig>),
    Enum(String),
    Struct(String),
    /// Generic type parameter (`A`, `B`, `T`, etc.) that unifies with any concrete peer type.
    TypeVar(String),
}

impl TypeSig {
    pub const fn is_numeric(&self) -> bool {
        matches!(
            self,
            TypeSig::Int | TypeSig::UInt | TypeSig::Dec | TypeSig::TypeVar(_)
        )
    }

    /// Unifies two branch types, coercing `Never` and generic `TypeVar` into the concrete peer type.
    pub fn unify(&self, other: &TypeSig) -> Option<TypeSig> {
        if *self == TypeSig::Never {
            Some(other.clone())
        } else if *other == TypeSig::Never || self == other {
            Some(self.clone())
        } else if matches!(self, TypeSig::TypeVar(_)) {
            Some(other.clone())
        } else if matches!(other, TypeSig::TypeVar(_)) {
            Some(self.clone())
        } else {
            None
        }
    }

    /// Returns `true` when `self` and `other` are compatible under `Never` and `TypeVar` unification.
    pub fn compatible_with(&self, other: &TypeSig) -> bool {
        self.unify(other).is_some()
    }
}

impl fmt::Display for TypeSig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TypeSig::Unit => f.write_str("Unit"),
            TypeSig::Never => f.write_str("Never"),
            TypeSig::Bool => f.write_str("Bool"),
            TypeSig::Int => f.write_str("Int"),
            TypeSig::UInt => f.write_str("UInt"),
            TypeSig::Dec => f.write_str("Dec"),
            TypeSig::Str => f.write_str("Str"),
            TypeSig::Tuple(elems) => {
                let parts: Vec<String> = elems.iter().map(ToString::to_string).collect();
                write!(f, "({})", parts.join(", "))
            }
            TypeSig::Enum(name) | TypeSig::Struct(name) | TypeSig::TypeVar(name) => {
                f.write_str(name)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtorSig {
    pub name: String,
    pub field_types: Vec<TypeSig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiverKind {
    None,
    ByValue,
    /// Forbidden by Gift's zero-mutable-receiver paradigm.
    MutSelf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodSig {
    pub owner: TypeSig,
    pub name: String,
    pub receiver: ReceiverKind,
    pub params: Vec<TypeSig>,
    pub ret: TypeSig,
    pub span: SourceSpan,
}

#[derive(Debug, Default, Clone)]
pub struct TypeEnv {
    pub enums: BTreeMap<String, Vec<CtorSig>>,
    pub methods: BTreeMap<(TypeSig, String), MethodSig>,
    pub max_loop_bound: u64,
}

impl TypeEnv {
    pub fn new() -> Self {
        Self {
            enums: BTreeMap::new(),
            methods: BTreeMap::new(),
            max_loop_bound: DEFAULT_MAX_LOOP_BOUND,
        }
    }

    pub fn register_enum(&mut self, name: impl Into<String>, ctors: Vec<CtorSig>) {
        self.enums.insert(name.into(), ctors);
    }

    pub fn register_method(&mut self, sig: MethodSig) {
        self.methods
            .insert((sig.owner.clone(), sig.name.clone()), sig);
    }
}

/// Pattern AST for `match` arms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Wildcard,
    Var(String),
    UnitLit,
    BoolLit(bool),
    IntLit(i64),
    Tuple(Vec<Pattern>),
    Ctor { name: String, args: Vec<Pattern> },
    Or(Vec<Pattern>),
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Pattern::Wildcard => f.write_str("_"),
            Pattern::Var(v) => f.write_str(v),
            Pattern::UnitLit => f.write_str("()"),
            Pattern::BoolLit(b) => write!(f, "{b}"),
            Pattern::IntLit(i) => write!(f, "{i}"),
            Pattern::Tuple(ps) => {
                let parts: Vec<String> = ps.iter().map(ToString::to_string).collect();
                write!(f, "({})", parts.join(", "))
            }
            Pattern::Ctor { name, args } => {
                if args.is_empty() {
                    f.write_str(name)
                } else {
                    let parts: Vec<String> = args.iter().map(ToString::to_string).collect();
                    write!(f, "{}({})", name, parts.join(", "))
                }
            }
            Pattern::Or(alts) => {
                let parts: Vec<String> = alts.iter().map(ToString::to_string).collect();
                f.write_str(&parts.join(" | "))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotUpdateOp {
    /// `slot <- expr`
    Assign,
    /// `slot += expr`
    AddAssign,
    /// `slot -= expr`
    SubAssign,
}

impl SlotUpdateOp {
    pub const fn symbol(self) -> &'static str {
        match self {
            SlotUpdateOp::Assign => "<-",
            SlotUpdateOp::AddAssign => "+=",
            SlotUpdateOp::SubAssign => "-=",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForBound {
    /// Static integer range `start..end` (or `start..=end`) with constant `step`.
    Range {
        start: i64,
        end: i64,
        inclusive: bool,
        step: i64,
    },
    /// Bounded collection iteration with optional statically proven capacity.
    BoundedIter {
        collection_ty: TypeSig,
        static_cap: Option<u64>,
    },
    /// Unbounded loop construct (always rejected).
    Unbounded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopSlotDecl {
    pub name: String,
    pub ty: TypeSig,
    pub init: Expr,
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    LitUnit,
    LitBool(bool),
    LitInt(i64),
    TypedVal(TypeSig),
    Var {
        name: String,
        span: SourceSpan,
    },
    /// Pure value method call `receiver.method(args...)`.
    MethodCall {
        receiver: Box<Expr>,
        method: String,
        args: Vec<Expr>,
        span: SourceSpan,
    },
    /// Conditional expression `when cond { then_branch } [else { else_branch }]`.
    When {
        cond: Box<Expr>,
        then_branch: Box<Expr>,
        else_branch: Option<Box<Expr>>,
        span: SourceSpan,
    },
    /// Pattern matching expression `match scrutinee { arms... }`.
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
        span: SourceSpan,
    },
    /// Closure literal `|params| body` (checked against MVS-2A slot capture).
    Closure {
        params: Vec<(String, TypeSig)>,
        body: Box<Expr>,
        span: SourceSpan,
    },
    /// Diverging control-flow expression (`return`, `fail`, `abort`) of type `Never`.
    Diverge {
        kind: String,
        span: SourceSpan,
    },
    /// Shorthand enum variant `.Variant` resolved against declared enums in `TypeEnv`.
    DotVariant {
        variant: String,
        expected_enum: Option<String>,
        span: SourceSpan,
    },
    /// Forbidden runtime type inspection construct (`typeof`, `instanceof`, `type_id`, etc.).
    RuntimeTypeInspect {
        op: String,
        arg: Box<Expr>,
        span: SourceSpan,
    },
    Block {
        stmts: Vec<Stmt>,
        tail: Option<Box<Expr>>,
        span: SourceSpan,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Let {
        name: String,
        ty: TypeSig,
        value: Expr,
        span: SourceSpan,
    },
    /// Local `bind` declaration that may be accumulated inside a bounded `for` loop (`<-`/`+=`/`-=`)
    /// under M2:50 while still forbidding non-loop `<-` rebind outside `for`.
    DeclLocalAccum {
        name: String,
        ty: TypeSig,
        value: Expr,
        span: SourceSpan,
    },
    /// Local mutable slot declaration (legal only inside a `for` loop).
    DeclLoopSlot(LoopSlotDecl),
    /// MVS-2A slot update: `target <- val` / `target += val` / `target -= val`.
    SlotUpdate {
        target: String,
        op: SlotUpdateOp,
        value: Expr,
        span: SourceSpan,
    },
    /// Bounded `for` loop with induction variable and optional local accumulator slots.
    For {
        induction_var: String,
        bound: ForBound,
        slots: Vec<LoopSlotDecl>,
        body: Vec<Stmt>,
        span: SourceSpan,
    },
    /// Guard statement `check cond else { else_body : Never }`.
    CheckElse {
        cond: Expr,
        else_body: Expr,
        span: SourceSpan,
    },
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnItem {
    pub name: String,
    pub receiver: ReceiverKind,
    pub owner: Option<TypeSig>,
    pub params: Vec<(String, TypeSig)>,
    pub ret: TypeSig,
    pub body: Expr,
    pub span: SourceSpan,
}
