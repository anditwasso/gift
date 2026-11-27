// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Gift Final Paradigm & Soundness Checker (Rust 2024, pure `std`):
//! 1. Zero mutable-receiver methods (`a.f(b)` strictly pure value).
//! 2. MVS-2A value semantics & local `for` slot `<-` / `+=` / `-=` legality.
//! 3. Maranget matrix pattern-matching exhaustiveness & redundant arm detection.
//! 4. Bounded `for` termination, `check cond else { e : Never }` divergence,
//!    and unit-typed `when` without `else`.


use std::collections::{BTreeMap, BTreeSet};
use std::fmt;


use crate::llm_compact_diag::{DiagDomain, FixHint, SourceSpan, UnifiedDiagnostic};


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
}


impl TypeSig {
    pub const fn is_numeric(&self) -> bool {
        matches!(self, TypeSig::Int | TypeSig::UInt | TypeSig::Dec)
    }


    /// Unifies two branch types, coercing `Never` into the peer type.
    pub fn unify(&self, other: &TypeSig) -> Option<TypeSig> {
        if *self == TypeSig::Never {
            Some(other.clone())
        } else if *other == TypeSig::Never || self == other {
            Some(self.clone())
        } else {
            None
        }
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
            TypeSig::Enum(name) | TypeSig::Struct(name) => f.write_str(name),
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


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BindingKind {
    ImmutableVal,
    InductionVar,
    LoopSlot {
        loop_depth: usize,
        closure_depth: usize,
    },
}


#[derive(Debug, Clone)]
struct BindingInfo {
    ty: TypeSig,
    kind: BindingKind,
}


/// Final paradigm & soundness checker producing `UnifiedDiagnostic`s.
pub struct FinalParadigmChecker<'a> {
    env: &'a TypeEnv,
    scopes: Vec<BTreeMap<String, BindingInfo>>,
    loop_depth: usize,
    closure_depth: usize,
    diags: Vec<UnifiedDiagnostic>,
}


impl<'a> FinalParadigmChecker<'a> {
    pub fn new(env: &'a TypeEnv) -> Self {
        Self {
            env,
            scopes: vec![BTreeMap::new()],
            loop_depth: 0,
            closure_depth: 0,
            diags: Vec::new(),
        }
    }


    pub fn check_functions(env: &'a TypeEnv, items: &[FnItem]) -> Vec<UnifiedDiagnostic> {
        let mut checker = Self::new(env);
        for sig in env.methods.values() {
            checker.check_method_sig_receiver(sig);
        }
        for item in items {
            checker.check_fn(item);
        }
        checker.diags
    }


    fn push_scope(&mut self) {
        self.scopes.push(BTreeMap::new());
    }


    fn pop_scope(&mut self) {
        self.scopes.pop();
    }


    fn declare(&mut self, name: String, ty: TypeSig, kind: BindingKind) {
        if let Some(top) = self.scopes.last_mut() {
            top.insert(name, BindingInfo { ty, kind });
        }
    }


    fn lookup(&self, name: &str) -> Option<&BindingInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(info) = scope.get(name) {
                return Some(info);
            }
        }
        None
    }


    // ------------------------------------------------------------------------
    // 1. Zero-Mutable-Receiver Check
    // ------------------------------------------------------------------------


    fn check_method_sig_receiver(&mut self, sig: &MethodSig) {
        if sig.receiver == ReceiverKind::MutSelf {
            self.diags.push(
                UnifiedDiagnostic::error(
                    DiagDomain::Par,
                    "MUT-RECEIVER",
                    sig.span.clone(),
                    format!(
                        "method `{}.{}` declares forbidden `mut self`; Gift enforces pure value receivers",
                        sig.owner, sig.name
                    ),
                )
                .with_symbol(format!("{}.{}", sig.owner, sig.name))
                .with_expected_actual("self", "mut self")
                .with_fix(FixHint::new(format!(
                    "change receiver to pure `self` and return `{}`",
                    sig.owner
                ))),
            );
        }
    }


    fn check_fn(&mut self, item: &FnItem) {
        if item.receiver == ReceiverKind::MutSelf {
            let owner_str = item
                .owner
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_else(|| "Self".to_string());
            self.diags.push(
                UnifiedDiagnostic::error(
                    DiagDomain::Par,
                    "MUT-RECEIVER",
                    item.span.clone(),
                    format!(
                        "method `{owner_str}.{}` uses forbidden `mut self`; all `a.f(b)` calls are strictly pure",
                        item.name
                    ),
                )
                .with_symbol(format!("{owner_str}.{}", item.name))
                .with_expected_actual("self", "mut self")
                .with_fix(FixHint::new(format!(
                    "fn {}(self, ...) -> {owner_str}",
                    item.name
                ))),
            );
        }


        self.push_scope();
        if let Some(owner) = &item.owner {
            if item.receiver != ReceiverKind::None {
                self.declare("self".to_string(), owner.clone(), BindingKind::ImmutableVal);
            }
        }
        for (p_name, p_ty) in &item.params {
            self.declare(p_name.clone(), p_ty.clone(), BindingKind::ImmutableVal);
        }


        let body_ty = self.check_expr(&item.body);
        if body_ty != TypeSig::Never && body_ty != item.ret {
            self.diags.push(
                UnifiedDiagnostic::error(
                    DiagDomain::Typ,
                    "RET-MISMATCH",
                    item.span.clone(),
                    format!(
                        "function `{}` body type `{body_ty}` does not match return type `{}`",
                        item.name, item.ret
                    ),
                )
                .with_symbol(item.name.clone())
                .with_expected_actual(item.ret.to_string(), body_ty.to_string()),
            );
        }
        self.pop_scope();
    }


    // ------------------------------------------------------------------------
    // Statements: MVS-2A Slots, Bounded `for`, `check ... else { Never }`
    // ------------------------------------------------------------------------


    fn check_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let {
                name,
                ty,
                value,
                span,
            } => {
                let val_ty = self.check_expr(value);
                if val_ty != TypeSig::Never && val_ty != *ty {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Typ,
                            "LET-MISMATCH",
                            span.clone(),
                            format!("binding `{name}` expected `{ty}`, got `{val_ty}`"),
                        )
                        .with_symbol(name.clone())
                        .with_expected_actual(ty.to_string(), val_ty.to_string()),
                    );
                }
                self.declare(name.clone(), ty.clone(), BindingKind::ImmutableVal);
            }


            Stmt::DeclLoopSlot(decl) => {
                if self.loop_depth == 0 {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Par,
                            "SLOT-OUTSIDE-FOR",
                            decl.span.clone(),
                            format!(
                                "mutable slot `{}` is only permitted inside a bounded `for` loop under MVS-2A",
                                decl.name
                            ),
                        )
                        .with_symbol(decl.name.clone())
                        .with_fix(FixHint::new("declare as immutable `let` or move inside a `for` loop")),
                    );
                }
                self.declare_loop_slot(decl);
            }


            Stmt::SlotUpdate {
                target,
                op,
                value,
                span,
            } => {
                let val_ty = self.check_expr(value);
                let Some(binding) = self.lookup(target).cloned() else {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Typ,
                            "UNKNOWN-IDENT",
                            span.clone(),
                            format!("unknown slot target `{target}`"),
                        )
                        .with_symbol(target.clone()),
                    );
                    return;
                };


                match binding.kind {
                    BindingKind::ImmutableVal => {
                        self.diags.push(
                            UnifiedDiagnostic::error(
                                DiagDomain::Par,
                                "IMMUTABLE-REBIND",
                                span.clone(),
                                format!(
                                    "cannot apply `{}` to immutable value `{target}` under MVS-2A",
                                    op.symbol()
                                ),
                            )
                            .with_symbol(target.clone())
                            .with_fix(FixHint::new("bind a new value or use a local `for` slot")),
                        );
                    }
                    BindingKind::InductionVar => {
                        self.diags.push(
                            UnifiedDiagnostic::error(
                                DiagDomain::Par,
                                "INDUCTION-VAR-MUTATED",
                                span.clone(),
                                format!(
                                    "cannot mutate `for` induction variable `{target}` via `{}`",
                                    op.symbol()
                                ),
                            )
                            .with_symbol(target.clone()),
                        );
                    }
                    BindingKind::LoopSlot {
                        loop_depth: slot_loop_depth,
                        closure_depth: slot_closure_depth,
                    } => {
                        if self.closure_depth > slot_closure_depth {
                            self.diags.push(
                                UnifiedDiagnostic::error(
                                    DiagDomain::Par,
                                    "SLOT-CAPTURE",
                                    span.clone(),
                                    format!(
                                        "MVS-2A forbids mutating local `for` slot `{target}` inside a closure"
                                    ),
                                )
                                .with_symbol(target.clone()),
                            );
                        }
                        if self.loop_depth < slot_loop_depth || self.loop_depth == 0 {
                            self.diags.push(
                                UnifiedDiagnostic::error(
                                    DiagDomain::Par,
                                    "SLOT-OUT-OF-SCOPE",
                                    span.clone(),
                                    format!(
                                        "local `for` slot `{target}` cannot be mutated outside its owning loop"
                                    ),
                                )
                                .with_symbol(target.clone()),
                            );
                        }
                        match op {
                            SlotUpdateOp::Assign => {
                                if val_ty != TypeSig::Never && val_ty != binding.ty {
                                    self.diags.push(
                                        UnifiedDiagnostic::error(
                                            DiagDomain::Typ,
                                            "SLOT-ASSIGN-MISMATCH",
                                            span.clone(),
                                            format!(
                                                "slot `{target}` has type `{}`, cannot assign `{val_ty}` via `<-`",
                                                binding.ty
                                            ),
                                        )
                                        .with_symbol(target.clone())
                                        .with_expected_actual(binding.ty.to_string(), val_ty.to_string()),
                                    );
                                }
                            }
                            SlotUpdateOp::AddAssign | SlotUpdateOp::SubAssign => {
                                if !binding.ty.is_numeric() {
                                    self.diags.push(
                                        UnifiedDiagnostic::error(
                                            DiagDomain::Typ,
                                            "SLOT-NON-NUMERIC",
                                            span.clone(),
                                            format!(
                                                "operator `{}` requires numeric slot, but `{target}` is `{}`",
                                                op.symbol(),
                                                binding.ty
                                            ),
                                        )
                                        .with_symbol(target.clone())
                                        .with_expected_actual("Int|UInt|Dec", binding.ty.to_string()),
                                    );
                                } else if val_ty != TypeSig::Never && val_ty != binding.ty {
                                    self.diags.push(
                                        UnifiedDiagnostic::error(
                                            DiagDomain::Typ,
                                            "SLOT-OP-MISMATCH",
                                            span.clone(),
                                            format!(
                                                "slot `{target}` (`{}`) cannot apply `{}` with `{val_ty}`",
                                                binding.ty,
                                                op.symbol()
                                            ),
                                        )
                                        .with_symbol(target.clone())
                                        .with_expected_actual(binding.ty.to_string(), val_ty.to_string()),
                                    );
                                }
                            }
                        }
                    }
                }
            }


            Stmt::For {
                induction_var,
                bound,
                slots,
                body,
                span,
            } => {
                self.check_for_bound(bound, span);
                self.loop_depth += 1;
                self.push_scope();


                let ind_ty = match bound {
                    ForBound::Range { .. } => TypeSig::Int,
                    ForBound::BoundedIter { collection_ty, .. } => collection_ty.clone(),
                    ForBound::Unbounded => TypeSig::Int,
                };
                self.declare(induction_var.clone(), ind_ty, BindingKind::InductionVar);


                for slot in slots {
                    self.declare_loop_slot(slot);
                }
                for s in body {
                    self.check_stmt(s);
                }


                self.pop_scope();
                self.loop_depth -= 1;
            }


            Stmt::CheckElse {
                cond,
                else_body,
                span,
            } => {
                let cond_ty = self.check_expr(cond);
                if cond_ty != TypeSig::Bool && cond_ty != TypeSig::Never {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Typ,
                            "COND-NOT-BOOL",
                            span.clone(),
                            format!("`check` condition must be `Bool`, got `{cond_ty}`"),
                        )
                        .with_expected_actual("Bool", cond_ty.to_string()),
                    );
                }
                let else_ty = self.check_expr(else_body);
                if else_ty != TypeSig::Never {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Typ,
                            "GUARD-MUST-BE-NEVER",
                            span.clone(),
                            format!(
                                "`check cond else {{ ... }}` branch must diverge with type `Never`, got `{else_ty}`"
                            ),
                        )
                        .with_expected_actual("Never", else_ty.to_string())
                        .with_fix(FixHint::new("terminate else block with `return`, `fail`, or `abort`")),
                    );
                }
            }


            Stmt::Expr(expr) => {
                let ty = self.check_expr(expr);
                if let Expr::MethodCall { method, span, .. } = expr {
                    if ty != TypeSig::Unit && ty != TypeSig::Never {
                        self.diags.push(
                            UnifiedDiagnostic::warning(
                                DiagDomain::Par,
                                "PURE-CALL-DISCARD",
                                span.clone(),
                                format!(
                                    "pure method `.{method}(...)` returns `{ty}` without mutating its receiver; result is discarded"
                                ),
                            )
                            .with_symbol(method.clone())
                            .with_fix(FixHint::new("bind the returned value with `let` or `<-`")),
                        );
                    }
                }
            }
        }
    }


    fn declare_loop_slot(&mut self, decl: &LoopSlotDecl) {
        let init_ty = self.check_expr(&decl.init);
        if init_ty != TypeSig::Never && init_ty != decl.ty {
            self.diags.push(
                UnifiedDiagnostic::error(
                    DiagDomain::Typ,
                    "SLOT-INIT-MISMATCH",
                    decl.span.clone(),
                    format!(
                        "loop slot `{}` declared as `{}`, initialized with `{init_ty}`",
                        decl.name, decl.ty
                    ),
                )
                .with_symbol(decl.name.clone())
                .with_expected_actual(decl.ty.to_string(), init_ty.to_string()),
            );
        }
        self.declare(
            decl.name.clone(),
            decl.ty.clone(),
            BindingKind::LoopSlot {
                loop_depth: self.loop_depth,
                closure_depth: self.closure_depth,
            },
        );
    }


    fn check_for_bound(&mut self, bound: &ForBound, span: &SourceSpan) {
        match bound {
            ForBound::Unbounded => {
                self.diags.push(
                    UnifiedDiagnostic::error(
                        DiagDomain::Ver,
                        "UNBOUNDED-FOR",
                        span.clone(),
                        "`for` loop lacks a statically verifiable finite upper bound",
                    )
                    .with_fix(FixHint::new("use a bounded range `0..N` or a `@cap(N)` collection")),
                );
            }
            ForBound::Range {
                start,
                end,
                inclusive,
                step,
            } => {
                if *step == 0 {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Ver,
                            "LOOP-NON-TERMINATING",
                            span.clone(),
                            "`for` range step cannot be 0 (non-terminating loop)",
                        )
                        .with_fix(FixHint::new("use a strictly non-zero constant step")),
                    );
                    return;
                }
                let iters: u128 = if *step > 0 {
                    if *start > *end || (!*inclusive && *start == *end) {
                        0
                    } else {
                        let span_len = (*end as i128 - *start as i128) as u128;
                        let s = *step as u128;
                        if *inclusive {
                            span_len / s + 1
                        } else {
                            (span_len - 1) / s + 1
                        }
                    }
                } else if *start < *end || (!*inclusive && *start == *end) {
                    0
                } else {
                    let span_len = (*start as i128 - *end as i128) as u128;
                    let s = (-*step) as u128;
                    if *inclusive {
                        span_len / s + 1
                    } else {
                        (span_len - 1) / s + 1
                    }
                };
                if iters > self.env.max_loop_bound as u128 {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Ver,
                            "LOOP-BOUND-EXCEEDED",
                            span.clone(),
                            format!(
                                "static `for` iteration count ({iters}) exceeds policy limit ({})",
                                self.env.max_loop_bound
                            ),
                        )
                        .with_expected_actual(
                            format!("<= {}", self.env.max_loop_bound),
                            iters.to_string(),
                        ),
                    );
                }
            }
            ForBound::BoundedIter { static_cap, .. } => match static_cap {
                None => {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Ver,
                            "UNBOUNDED-FOR",
                            span.clone(),
                            "iterable `for` loop requires a statically known capacity upper bound",
                        )
                        .with_fix(FixHint::new("use `BoundedVec<T, N>` or supply a static bound")),
                    );
                }
                Some(cap) if *cap > self.env.max_loop_bound => {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Ver,
                            "LOOP-BOUND-EXCEEDED",
                            span.clone(),
                            format!(
                                "collection capacity ({cap}) exceeds maximum loop bound ({})",
                                self.env.max_loop_bound
                            ),
                        )
                        .with_expected_actual(
                            format!("<= {}", self.env.max_loop_bound),
                            cap.to_string(),
                        ),
                    );
                }
                Some(_) => {}
            },
        }
    }


    // ------------------------------------------------------------------------
    // Expressions: Pure Method Calls, `when` without `else`, `match`, Closures
    // ------------------------------------------------------------------------


    fn check_expr(&mut self, expr: &Expr) -> TypeSig {
        match expr {
            Expr::LitUnit => TypeSig::Unit,
            Expr::LitBool(_) => TypeSig::Bool,
            Expr::LitInt(_) => TypeSig::Int,
            Expr::TypedVal(ty) => ty.clone(),
            Expr::Diverge { .. } => TypeSig::Never,


            Expr::Var { name, span } => match self.lookup(name).cloned() {
                Some(info) => {
                    if let BindingKind::LoopSlot { closure_depth, .. } = info.kind {
                        if self.closure_depth > closure_depth {
                            self.diags.push(
                                UnifiedDiagnostic::error(
                                    DiagDomain::Par,
                                    "SLOT-CAPTURE",
                                    span.clone(),
                                    format!(
                                        "MVS-2A forbids capturing mutable `for` slot `{name}` in a closure"
                                    ),
                                )
                                .with_symbol(name.clone()),
                            );
                        }
                    }
                    info.ty
                }
                None => {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Typ,
                            "UNKNOWN-IDENT",
                            span.clone(),
                            format!("unresolved identifier `{name}`"),
                        )
                        .with_symbol(name.clone()),
                    );
                    TypeSig::Unit
                }
            },


            Expr::MethodCall {
                receiver,
                method,
                args,
                span,
            } => {
                let recv_ty = self.check_expr(receiver);
                let arg_tys: Vec<TypeSig> = args.iter().map(|a| self.check_expr(a)).collect();
                let Some(sig) = self.env.methods.get(&(recv_ty.clone(), method.clone())) else {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Typ,
                            "UNKNOWN-METHOD",
                            span.clone(),
                            format!("no method `{method}` found on `{recv_ty}`"),
                        )
                        .with_symbol(format!("{recv_ty}.{method}")),
                    );
                    return TypeSig::Unit;
                };


                if sig.receiver == ReceiverKind::MutSelf {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Par,
                            "MUT-RECEIVER",
                            span.clone(),
                            format!(
                                "call to `{recv_ty}.{method}` violates zero-mutable-receiver invariant"
                            ),
                        )
                        .with_symbol(format!("{recv_ty}.{method}")),
                    );
                }


                if arg_tys.len() != sig.params.len() {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Typ,
                            "ARG-ARITY",
                            span.clone(),
                            format!(
                                "method `{recv_ty}.{method}` expects {} args, got {}",
                                sig.params.len(),
                                arg_tys.len()
                            ),
                        )
                        .with_symbol(format!("{recv_ty}.{method}")),
                    );
                } else {
                    for (idx, (got, exp)) in arg_tys.iter().zip(&sig.params).enumerate() {
                        if *got != TypeSig::Never && got != exp {
                            self.diags.push(
                                UnifiedDiagnostic::error(
                                    DiagDomain::Typ,
                                    "ARG-MISMATCH",
                                    span.clone(),
                                    format!(
                                        "arg #{idx} of `{recv_ty}.{method}` expected `{exp}`, got `{got}`"
                                    ),
                                )
                                .with_expected_actual(exp.to_string(), got.to_string()),
                            );
                        }
                    }
                }
                sig.ret.clone()
            }


            Expr::When {
                cond,
                then_branch,
                else_branch,
                span,
            } => {
                let cond_ty = self.check_expr(cond);
                if cond_ty != TypeSig::Bool && cond_ty != TypeSig::Never {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Typ,
                            "COND-NOT-BOOL",
                            span.clone(),
                            format!("`when` condition must be `Bool`, got `{cond_ty}`"),
                        )
                        .with_expected_actual("Bool", cond_ty.to_string()),
                    );
                }
                let then_ty = self.check_expr(then_branch);
                match else_branch {
                    None => {
                        if then_ty != TypeSig::Unit && then_ty != TypeSig::Never {
                            self.diags.push(
                                UnifiedDiagnostic::error(
                                    DiagDomain::Typ,
                                    "WHEN-MISSING-ELSE",
                                    span.clone(),
                                    format!(
                                        "`when` without `else` must produce `Unit`, got `{then_ty}`"
                                    ),
                                )
                                .with_expected_actual("Unit", then_ty.to_string())
                                .with_fix(FixHint::new(format!(
                                    "add an `else` branch returning `{then_ty}`"
                                ))),
                            );
                        }
                        TypeSig::Unit
                    }
                    Some(else_expr) => {
                        let else_ty = self.check_expr(else_expr);
                        match then_ty.unify(&else_ty) {
                            Some(unified) => unified,
                            None => {
                                self.diags.push(
                                    UnifiedDiagnostic::error(
                                        DiagDomain::Typ,
                                        "WHEN-BRANCH-MISMATCH",
                                        span.clone(),
                                        format!(
                                            "`when` branches have incompatible types `{then_ty}` and `{else_ty}`"
                                        ),
                                    )
                                    .with_expected_actual(then_ty.to_string(), else_ty.to_string()),
                                );
                                then_ty
                            }
                        }
                    }
                }
            }


            Expr::Match {
                scrutinee,
                arms,
                span,
            } => {
                let scrut_ty = self.check_expr(scrutinee);
                let maranget = check_match_exhaustiveness(self.env, &scrut_ty, arms);


                for redundant_idx in maranget.redundant_arms {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Typ,
                            "REDUNDANT-ARM",
                            arms[redundant_idx].span.clone(),
                            format!(
                                "unreachable match arm #{redundant_idx} (`{}`): already covered by earlier arms",
                                arms[redundant_idx].pattern
                            ),
                        )
                        .with_fix(FixHint::new("remove unreachable arm or reorder before wildcard")),
                    );
                }


                if let Some(witness) = maranget.missing_witness {
                    self.diags.push(
                        UnifiedDiagnostic::error(
                            DiagDomain::Typ,
                            "NON-EXHAUSTIVE-MATCH",
                            span.clone(),
                            format!(
                                "non-exhaustive `match` on `{scrut_ty}`; missing pattern `{witness}`"
                            ),
                        )
                        .with_expected_actual(format!("arm covering `{witness}`"), "missing")
                        .with_fix(FixHint::new(format!("add arm `{witness} => ...`"))),
                    );
                }


                let mut result_ty: Option<TypeSig> = None;
                for arm in arms {
                    self.push_scope();
                    self.bind_pattern_vars(&arm.pattern, &scrut_ty);
                    if let Some(g) = &arm.guard {
                        let g_ty = self.check_expr(g);
                        if g_ty != TypeSig::Bool && g_ty != TypeSig::Never {
                            self.diags.push(
                                UnifiedDiagnostic::error(
                                    DiagDomain::Typ,
                                    "GUARD-NOT-BOOL",
                                    arm.span.clone(),
                                    format!("match guard must be `Bool`, got `{g_ty}`"),
                                )
                                .with_expected_actual("Bool", g_ty.to_string()),
                            );
                        }
                    }
                    let arm_ty = self.check_expr(&arm.body);
                    self.pop_scope();


                    match &result_ty {
                        None => result_ty = Some(arm_ty),
                        Some(prev) => match prev.unify(&arm_ty) {
                            Some(unified) => result_ty = Some(unified),
                            None => {
                                self.diags.push(
                                    UnifiedDiagnostic::error(
                                        DiagDomain::Typ,
                                        "MATCH-ARM-MISMATCH",
                                        arm.span.clone(),
                                        format!(
                                            "match arm returns `{arm_ty}`, expected `{prev}`"
                                        ),
                                    )
                                    .with_expected_actual(prev.to_string(), arm_ty.to_string()),
                                );
                            }
                        },
                    }
                }
                result_ty.unwrap_or(TypeSig::Never)
            }


            Expr::Closure { params, body, .. } => {
                self.closure_depth += 1;
                self.push_scope();
                for (name, ty) in params {
                    self.declare(name.clone(), ty.clone(), BindingKind::ImmutableVal);
                }
                let ret = self.check_expr(body);
                self.pop_scope();
                self.closure_depth -= 1;
                ret
            }


            Expr::Block { stmts, tail, .. } => {
                self.push_scope();
                for s in stmts {
                    self.check_stmt(s);
                }
                let ty = match tail {
                    Some(t) => self.check_expr(t),
                    None => TypeSig::Unit,
                };
                self.pop_scope();
                ty
            }
        }
    }


    fn bind_pattern_vars(&mut self, pat: &Pattern, ty: &TypeSig) {
        match pat {
            Pattern::Var(name) => {
                self.declare(name.clone(), ty.clone(), BindingKind::ImmutableVal);
            }
            Pattern::Tuple(sub_pats) => {
                if let TypeSig::Tuple(elem_tys) = ty {
                    for (p, t) in sub_pats.iter().zip(elem_tys) {
                        self.bind_pattern_vars(p, t);
                    }
                }
            }
            Pattern::Ctor { name, args } => {
                if let TypeSig::Enum(en) = ty {
                    if let Some(ctors) = self.env.enums.get(en) {
                        if let Some(sig) = ctors.iter().find(|c| c.name == *name) {
                            for (p, t) in args.iter().zip(&sig.field_types) {
                                self.bind_pattern_vars(p, t);
                            }
                        }
                    }
                }
            }
            Pattern::Or(alts) => {
                if let Some(first) = alts.first() {
                    self.bind_pattern_vars(first, ty);
                }
            }
            Pattern::Wildcard | Pattern::UnitLit | Pattern::BoolLit(_) | Pattern::IntLit(_) => {}
        }
    }
}


// ============================================================================
// Maranget Matrix Pattern Exhaustiveness & Redundancy Checker (JFP 2007)
// ============================================================================


#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum CtorHead {
    Unit,
    Bool(bool),
    Int(i64),
    Tuple(usize),
    EnumCtor { name: String, arity: usize },
}


impl CtorHead {
    fn arity(&self) -> usize {
        match self {
            CtorHead::Unit | CtorHead::Bool(_) | CtorHead::Int(_) => 0,
            CtorHead::Tuple(n) => *n,
            CtorHead::EnumCtor { arity, .. } => *arity,
        }
    }


    fn to_pattern(&self, args: Vec<Pattern>) -> Pattern {
        match self {
            CtorHead::Unit => Pattern::UnitLit,
            CtorHead::Bool(b) => Pattern::BoolLit(*b),
            CtorHead::Int(i) => Pattern::IntLit(*i),
            CtorHead::Tuple(_) => Pattern::Tuple(args),
            CtorHead::EnumCtor { name, .. } => Pattern::Ctor {
                name: name.clone(),
                args,
            },
        }
    }
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarangetReport {
    pub missing_witness: Option<Pattern>,
    pub redundant_arms: Vec<usize>,
}


/// Evaluates exhaustiveness and redundant arms for a `match` expression using Maranget's algorithm.
pub fn check_match_exhaustiveness(
    env: &TypeEnv,
    scrutinee_ty: &TypeSig,
    arms: &[MatchArm],
) -> MarangetReport {
    let mut prefix_matrix: Vec<Vec<Pattern>> = Vec::new();
    let mut redundant_arms = Vec::new();
    let col_types = [scrutinee_ty.clone()];


    for (idx, arm) in arms.iter().enumerate() {
        let row = [arm.pattern.clone()];
        if !is_useful(env, &prefix_matrix, &row, &col_types) {
            redundant_arms.push(idx);
        }
        // Guarded arms may fail at runtime and do not cover subsequent arms.
        if arm.guard.is_none() {
            prefix_matrix.push(vec![arm.pattern.clone()]);
        }
    }


    let missing_witness = find_missing_witness(env, &prefix_matrix, &col_types)
        .and_then(|mut w| w.pop());


    MarangetReport {
        missing_witness,
        redundant_arms,
    }
}


fn ctor_arg_types(env: &TypeEnv, ty: &TypeSig, head: &CtorHead) -> Vec<TypeSig> {
    match (ty, head) {
        (TypeSig::Tuple(elems), CtorHead::Tuple(_)) => elems.clone(),
        (TypeSig::Enum(en), CtorHead::EnumCtor { name, .. }) => env
            .enums
            .get(en)
            .and_then(|cs| cs.iter().find(|c| c.name == *name))
            .map(|c| c.field_types.clone())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}


fn collect_col0_ctors(matrix: &[Vec<Pattern>]) -> BTreeSet<CtorHead> {
    let mut out = BTreeSet::new();
    for row in matrix {
        if let Some(first) = row.first() {
            collect_pat_heads(first, &mut out);
        }
    }
    out
}


fn collect_pat_heads(pat: &Pattern, out: &mut BTreeSet<CtorHead>) {
    match pat {
        Pattern::Wildcard | Pattern::Var(_) => {}
        Pattern::UnitLit => {
            out.insert(CtorHead::Unit);
        }
        Pattern::BoolLit(b) => {
            out.insert(CtorHead::Bool(*b));
        }
        Pattern::IntLit(i) => {
            out.insert(CtorHead::Int(*i));
        }
        Pattern::Tuple(ps) => {
            out.insert(CtorHead::Tuple(ps.len()));
        }
        Pattern::Ctor { name, args } => {
            out.insert(CtorHead::EnumCtor {
                name: name.clone(),
                arity: args.len(),
            });
        }
        Pattern::Or(alts) => {
            for a in alts {
                collect_pat_heads(a, out);
            }
        }
    }
}


fn all_ctors_for_type(env: &TypeEnv, ty: &TypeSig) -> Option<Vec<CtorHead>> {
    match ty {
        TypeSig::Unit => Some(vec![CtorHead::Unit]),
        TypeSig::Bool => Some(vec![CtorHead::Bool(false), CtorHead::Bool(true)]),
        TypeSig::Tuple(elems) => Some(vec![CtorHead::Tuple(elems.len())]),
        TypeSig::Enum(name) => env.enums.get(name).map(|ctors| {
            ctors
                .iter()
                .map(|c| CtorHead::EnumCtor {
                    name: c.name.clone(),
                    arity: c.field_types.len(),
                })
                .collect()
        }),
        TypeSig::Never => Some(Vec::new()),
        // Infinite constructor spaces:
        TypeSig::Int | TypeSig::UInt | TypeSig::Dec | TypeSig::Str | TypeSig::Struct(_) => None,
    }
}


fn is_complete_signature(env: &TypeEnv, ty: &TypeSig, present: &BTreeSet<CtorHead>) -> bool {
    let Some(all) = all_ctors_for_type(env, ty) else {
        return false;
    };
    all.iter().all(|c| present.contains(c))
}


fn specialize_row(row: &[Pattern], head: &CtorHead) -> Vec<Vec<Pattern>> {
    let Some((first, rest)) = row.split_first() else {
        return Vec::new();
    };
    let arity = head.arity();
    match first {
        Pattern::Wildcard | Pattern::Var(_) => {
            let mut r = vec![Pattern::Wildcard; arity];
            r.extend_from_slice(rest);
            vec![r]
        }
        Pattern::UnitLit if *head == CtorHead::Unit => vec![rest.to_vec()],
        Pattern::BoolLit(b) if *head == CtorHead::Bool(*b) => vec![rest.to_vec()],
        Pattern::IntLit(i) if *head == CtorHead::Int(*i) => vec![rest.to_vec()],
        Pattern::Tuple(ps) if *head == CtorHead::Tuple(ps.len()) => {
            let mut r = ps.clone();
            r.extend_from_slice(rest);
            vec![r]
        }
        Pattern::Ctor { name, args }
            if *head
                == CtorHead::EnumCtor {
                    name: name.clone(),
                    arity: args.len(),
                } =>
        {
            let mut r = args.clone();
            r.extend_from_slice(rest);
            vec![r]
        }
        Pattern::Or(alts) => {
            let mut out = Vec::new();
            for alt in alts {
                let mut alt_row = Vec::with_capacity(row.len());
                alt_row.push(alt.clone());
                alt_row.extend_from_slice(rest);
                out.extend(specialize_row(&alt_row, head));
            }
            out
        }
        _ => Vec::new(),
    }
}


fn specialize_matrix(matrix: &[Vec<Pattern>], head: &CtorHead) -> Vec<Vec<Pattern>> {
    matrix
        .iter()
        .flat_map(|row| specialize_row(row, head))
        .collect()
}


fn default_row(row: &[Pattern]) -> Vec<Vec<Pattern>> {
    let Some((first, rest)) = row.split_first() else {
        return Vec::new();
    };
    match first {
        Pattern::Wildcard | Pattern::Var(_) => vec![rest.to_vec()],
        Pattern::Or(alts) => {
            let mut out = Vec::new();
            for alt in alts {
                let mut alt_row = Vec::with_capacity(row.len());
                alt_row.push(alt.clone());
                alt_row.extend_from_slice(rest);
                out.extend(default_row(&alt_row));
            }
            out
        }
        _ => Vec::new(),
    }
}


fn default_matrix(matrix: &[Vec<Pattern>]) -> Vec<Vec<Pattern>> {
    matrix.iter().flat_map(|row| default_row(row)).collect()
}


/// Maranget usefulness predicate `U(matrix, row)`.
fn is_useful(env: &TypeEnv, matrix: &[Vec<Pattern>], row: &[Pattern], col_types: &[TypeSig]) -> bool {
    if matrix.is_empty() {
        return true;
    }
    if row.is_empty() {
        return false;
    }
    let (first, rest) = (&row[0], &row[1..]);
    let head_ty = &col_types[0];
    let rest_tys = &col_types[1..];


    match first {
        Pattern::Or(alts) => alts.iter().any(|alt| {
            let mut alt_row = Vec::with_capacity(row.len());
            alt_row.push(alt.clone());
            alt_row.extend_from_slice(rest);
            is_useful(env, matrix, &alt_row, col_types)
        }),
        Pattern::Wildcard | Pattern::Var(_) => {
            let present = collect_col0_ctors(matrix);
            if is_complete_signature(env, head_ty, &present) {
                let all = all_ctors_for_type(env, head_ty).unwrap_or_default();
                all.iter().any(|ctor| {
                    let arg_tys = ctor_arg_types(env, head_ty, ctor);
                    let mut next_tys = arg_tys;
                    next_tys.extend_from_slice(rest_tys);
                    let mut next_row = vec![Pattern::Wildcard; ctor.arity()];
                    next_row.extend_from_slice(rest);
                    let spec = specialize_matrix(matrix, ctor);
                    is_useful(env, &spec, &next_row, &next_tys)
                })
            } else {
                let def = default_matrix(matrix);
                is_useful(env, &def, rest, rest_tys)
            }
        }
        _ => {
            let head = match first {
                Pattern::UnitLit => CtorHead::Unit,
                Pattern::BoolLit(b) => CtorHead::Bool(*b),
                Pattern::IntLit(i) => CtorHead::Int(*i),
                Pattern::Tuple(ps) => CtorHead::Tuple(ps.len()),
                Pattern::Ctor { name, args } => CtorHead::EnumCtor {
                    name: name.clone(),
                    arity: args.len(),
                },
                _ => unreachable!(),
            };
            let spec_mat = specialize_matrix(matrix, &head);
            let spec_rows = specialize_row(row, &head);
            let mut next_tys = ctor_arg_types(env, head_ty, &head);
            next_tys.extend_from_slice(rest_tys);
            spec_rows
                .iter()
                .any(|sr| is_useful(env, &spec_mat, sr, &next_tys))
        }
    }
}


/// Maranget witness synthesis `I(matrix, col_types)` returning a missing pattern vector if any.
fn find_missing_witness(
    env: &TypeEnv,
    matrix: &[Vec<Pattern>],
    col_types: &[TypeSig],
) -> Option<Vec<Pattern>> {
    if col_types.is_empty() {
        return if matrix.is_empty() {
            Some(Vec::new())
        } else {
            None
        };
    }
    if matrix.is_empty() {
        return Some(vec![Pattern::Wildcard; col_types.len()]);
    }


    let head_ty = &col_types[0];
    let rest_tys = &col_types[1..];
    let present = collect_col0_ctors(matrix);


    if is_complete_signature(env, head_ty, &present) {
        let all = all_ctors_for_type(env, head_ty).unwrap_or_default();
        for ctor in all {
            let arg_tys = ctor_arg_types(env, head_ty, &ctor);
            let arity = ctor.arity();
            let mut next_tys = arg_tys;
            next_tys.extend_from_slice(rest_tys);
            let spec = specialize_matrix(matrix, &ctor);
            if let Some(mut sub) = find_missing_witness(env, &spec, &next_tys) {
                let tail = sub.split_off(arity);
                let mut witness = Vec::with_capacity(1 + tail.len());
                witness.push(ctor.to_pattern(sub));
                witness.extend(tail);
                return Some(witness);
            }
        }
        None
    } else {
        let def = default_matrix(matrix);
        let rest_witness = find_missing_witness(env, &def, rest_tys)?;
        let head_witness = if present.is_empty() {
            Pattern::Wildcard
        } else if let Some(all) = all_ctors_for_type(env, head_ty) {
            match all.into_iter().find(|c| !present.contains(c)) {
                Some(missing) => {
                    let arity = missing.arity();
                    missing.to_pattern(vec![Pattern::Wildcard; arity])
                }
                None => Pattern::Wildcard,
            }
        } else {
            Pattern::Wildcard
        };
        let mut witness = Vec::with_capacity(1 + rest_witness.len());
        witness.push(head_witness);
        witness.extend(rest_witness);
        Some(witness)
    }
}


#[cfg(test)]
mod tests {
    use super::*;


    fn sp(line: u32) -> SourceSpan {
        SourceSpan::point("src/test.gift", line, 1)
    }


    fn sample_env() -> TypeEnv {
        let mut env = TypeEnv::new();
        env.register_enum(
            "OptionBool",
            vec![
                CtorSig {
                    name: "None".into(),
                    field_types: vec![],
                },
                CtorSig {
                    name: "Some".into(),
                    field_types: vec![TypeSig::Bool],
                },
            ],
        );
        env.register_method(MethodSig {
            owner: TypeSig::Struct("Ledger".into()),
            name: "credit".into(),
            receiver: ReceiverKind::ByValue,
            params: vec![TypeSig::Int],
            ret: TypeSig::Struct("Ledger".into()),
            span: sp(1),
        });
        env
    }


    #[test]
    fn rejects_mutable_receiver_and_warns_discarded_pure_call() {
        let mut env = sample_env();
        env.register_method(MethodSig {
            owner: TypeSig::Struct("Ledger".into()),
            name: "bad_mutate".into(),
            receiver: ReceiverKind::MutSelf,
            params: vec![TypeSig::Int],
            ret: TypeSig::Unit,
            span: sp(2),
        });


        let f = FnItem {
            name: "run".into(),
            receiver: ReceiverKind::None,
            owner: None,
            params: vec![("l".into(), TypeSig::Struct("Ledger".into()))],
            ret: TypeSig::Unit,
            body: Expr::Block {
                stmts: vec![
                    Stmt::Expr(Expr::MethodCall {
                        receiver: Box::new(Expr::Var {
                            name: "l".into(),
                            span: sp(10),
                        }),
                        method: "credit".into(),
                        args: vec![Expr::LitInt(5)],
                        span: sp(10),
                    }),
                ],
                tail: Some(Box::new(Expr::LitUnit)),
                span: sp(9),
            },
            span: sp(8),
        };


        let diags = FinalParadigmChecker::check_functions(&env, &[f]);
        let codes: Vec<String> = diags.iter().map(|d| d.code.full_code()).collect();
        assert!(codes.contains(&"E-PAR-MUT-RECEIVER".to_string()));
        assert!(codes.contains(&"E-PAR-PURE-CALL-DISCARD".to_string()));
    }


    #[test]
    fn mvs2a_allows_local_for_slots_and_rejects_illegal_updates_or_captures() {
        let env = sample_env();
        // Valid: local `for` slot `sum += i` and `last <- i`
        let valid_fn = FnItem {
            name: "sum_ten".into(),
            receiver: ReceiverKind::None,
            owner: None,
            params: vec![],
            ret: TypeSig::Unit,
            body: Expr::Block {
                stmts: vec![Stmt::For {
                    induction_var: "i".into(),
                    bound: ForBound::Range {
                        start: 0,
                        end: 10,
                        inclusive: false,
                        step: 1,
                    },
                    slots: vec![
                        LoopSlotDecl {
                            name: "acc".into(),
                            ty: TypeSig::Int,
                            init: Expr::LitInt(0),
                            span: sp(20),
                        },
                    ],
                    body: vec![
                        Stmt::SlotUpdate {
                            target: "acc".into(),
                            op: SlotUpdateOp::AddAssign,
                            value: Expr::Var {
                                name: "i".into(),
                                span: sp(21),
                            },
                            span: sp(21),
                        },
                        Stmt::SlotUpdate {
                            target: "acc".into(),
                            op: SlotUpdateOp::Assign,
                            value: Expr::LitInt(42),
                            span: sp(22),
                        },
                    ],
                    span: sp(19),
                }],
                tail: Some(Box::new(Expr::LitUnit)),
                span: sp(18),
            },
            span: sp(17),
        };
        assert!(FinalParadigmChecker::check_functions(&env, &[valid_fn]).is_empty());


        // Invalid: mutating immutable `let`, mutating induction var, and capturing slot in closure
        let invalid_fn = FnItem {
            name: "bad_slots".into(),
            receiver: ReceiverKind::None,
            owner: None,
            params: vec![("x".into(), TypeSig::Int)],
            ret: TypeSig::Unit,
            body: Expr::Block {
                stmts: vec![
                    Stmt::SlotUpdate {
                        target: "x".into(),
                        op: SlotUpdateOp::AddAssign,
                        value: Expr::LitInt(1),
                        span: sp(30),
                    },
                    Stmt::For {
                        induction_var: "i".into(),
                        bound: ForBound::Range {
                            start: 0,
                            end: 5,
                            inclusive: false,
                            step: 1,
                        },
                        slots: vec![LoopSlotDecl {
                            name: "acc".into(),
                            ty: TypeSig::Int,
                            init: Expr::LitInt(0),
                            span: sp(31),
                        }],
                        body: vec![
                            Stmt::SlotUpdate {
                                target: "i".into(),
                                op: SlotUpdateOp::Assign,
                                value: Expr::LitInt(2),
                                span: sp(32),
                            },
                            Stmt::Expr(Expr::Closure {
                                params: vec![],
                                body: Box::new(Expr::Var {
                                    name: "acc".into(),
                                    span: sp(33),
                                }),
                                span: sp(33),
                            }),
                        ],
                        span: sp(31),
                    },
                ],
                tail: Some(Box::new(Expr::LitUnit)),
                span: sp(29),
            },
            span: sp(28),
        };


        let diags = FinalParadigmChecker::check_functions(&env, &[invalid_fn]);
        let codes: BTreeSet<String> = diags.iter().map(|d| d.code.full_code()).collect();
        assert!(codes.contains("E-PAR-IMMUTABLE-REBIND"));
        assert!(codes.contains("E-PAR-INDUCTION-VAR-MUTATED"));
        assert!(codes.contains("E-PAR-SLOT-CAPTURE"));
    }


    #[test]
    fn maranget_detects_missing_nested_witness_and_redundant_arms() {
        let env = sample_env();
        // Missing `Some(false)` because `Some(true)` is covered and guarded `Some(_)` doesn't guarantee coverage.
        let arms = vec![
            MatchArm {
                pattern: Pattern::Ctor {
                    name: "None".into(),
                    args: vec![],
                },
                guard: None,
                body: Expr::LitInt(0),
                span: sp(40),
            },
            MatchArm {
                pattern: Pattern::Ctor {
                    name: "Some".into(),
                    args: vec![Pattern::BoolLit(true)],
                },
                guard: None,
                body: Expr::LitInt(1),
                span: sp(41),
            },
            MatchArm {
                pattern: Pattern::Ctor {
                    name: "Some".into(),
                    args: vec![Pattern::BoolLit(true)],
                },
                guard: None,
                body: Expr::LitInt(2),
                span: sp(42),
            },
            MatchArm {
                pattern: Pattern::Ctor {
                    name: "Some".into(),
                    args: vec![Pattern::Wildcard],
                },
                guard: Some(Expr::LitBool(true)),
                body: Expr::LitInt(3),
                span: sp(43),
            },
        ];


        let report = check_match_exhaustiveness(&env, &TypeSig::Enum("OptionBool".into()), &arms);
        assert_eq!(report.redundant_arms, vec![2]);
        assert_eq!(
            report.missing_witness.map(|p| p.to_string()),
            Some("Some(false)".to_string())
        );
    }


    #[test]
    fn checks_bounded_for_check_else_never_and_unit_when_without_else() {
        let env = sample_env();
        let bad_fn = FnItem {
            name: "control_flow_errors".into(),
            receiver: ReceiverKind::None,
            owner: None,
            params: vec![("ok".into(), TypeSig::Bool)],
            ret: TypeSig::Unit,
            body: Expr::Block {
                stmts: vec![
                    // 1. Unbounded for
                    Stmt::For {
                        induction_var: "i".into(),
                        bound: ForBound::Unbounded,
                        slots: vec![],
                        body: vec![],
                        span: sp(50),
                    },
                    // 2. Step == 0 non-terminating for
                    Stmt::For {
                        induction_var: "j".into(),
                        bound: ForBound::Range {
                            start: 0,
                            end: 10,
                            inclusive: false,
                            step: 0,
                        },
                        slots: vec![],
                        body: vec![],
                        span: sp(51),
                    },
                    // 3. check cond else { 123 } (non-Never!)
                    Stmt::CheckElse {
                        cond: Expr::Var {
                            name: "ok".into(),
                            span: sp(52),
                        },
                        else_body: Expr::LitInt(123),
                        span: sp(52),
                    },
                    // 4. when without else returning Int (non-Unit!)
                    Stmt::Expr(Expr::When {
                        cond: Box::new(Expr::Var {
                            name: "ok".into(),
                            span: sp(53),
                        }),
                        then_branch: Box::new(Expr::LitInt(99)),
                        else_branch: None,
                        span: sp(53),
                    }),
                ],
                tail: Some(Box::new(Expr::LitUnit)),
                span: sp(49),
            },
            span: sp(48),
        };


        let diags = FinalParadigmChecker::check_functions(&env, &[bad_fn]);
        let codes: BTreeSet<String> = diags.iter().map(|d| d.code.full_code()).collect();
        assert!(codes.contains("E-VER-UNBOUNDED-FOR"));
        assert!(codes.contains("E-VER-LOOP-NON-TERMINATING"));
        assert!(codes.contains("E-TYP-GUARD-MUST-BE-NEVER"));
        assert!(codes.contains("E-TYP-WHEN-MISSING-ELSE"));


        // Valid `check ... else { diverge }` + valid unit `when` without `else`
        let ok_fn = FnItem {
            name: "control_flow_ok".into(),
            receiver: ReceiverKind::None,
            owner: None,
            params: vec![("ok".into(), TypeSig::Bool)],
            ret: TypeSig::Unit,
            body: Expr::Block {
                stmts: vec![
                    Stmt::CheckElse {
                        cond: Expr::Var {
                            name: "ok".into(),
                            span: sp(60),
                        },
                        else_body: Expr::Diverge {
                            kind: "return".into(),
                            span: sp(60),
                        },
                        span: sp(60),
                    },
                    Stmt::Expr(Expr::When {
                        cond: Box::new(Expr::Var {
                            name: "ok".into(),
                            span: sp(61),
                        }),
                        then_branch: Box::new(Expr::LitUnit),
                        else_branch: None,
                        span: sp(61),
                    }),
                ],
                tail: Some(Box::new(Expr::LitUnit)),
                span: sp(59),
            },
            span: sp(58),
        };
        assert!(FinalParadigmChecker::check_functions(&env, &[ok_fn]).is_empty());
    }
}