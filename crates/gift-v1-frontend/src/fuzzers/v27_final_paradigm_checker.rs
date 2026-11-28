// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Gift Final Paradigm & Soundness Checker (Rust 2024, pure `std`):
//!
//!   Zero mutable-receiver methods (`a.f(b)` strictly pure value).
//!
//!   MVS-2A value semantics & local `for` slot `<-` / `+=` / `-=` legality.
//!
//!   Maranget matrix pattern-matching exhaustiveness & redundant arm detection.
//!
//!   Bounded `for` termination, `check cond else { e : Never }` divergence,
//!    and unit-typed `when` without `else`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::llm_compact_diag::{DiagDomain, ErrorCode, FixHint, SourceSpan, Severity, UnifiedDiagnostic};

/// Builds a [`UnifiedDiagnostic`] from a full canonical `E-<DOMAIN>-<SLUG>` code literal.
fn paradigm_error(
    full_code: &str,
    span: SourceSpan,
    message: impl Into<String>,
) -> UnifiedDiagnostic {
    let parsed = ErrorCode::parse(full_code)
        .expect("canonical E-<DOMAIN>-<SLUG> diagnostic code");
    UnifiedDiagnostic::error(parsed.domain, parsed.slug, span, message)
}

fn is_forbidden_runtime_type_inspect_op(name: &str) -> bool {
    matches!(
        name,
        "typeof"
            | "instanceof"
            | "type_id"
            | "type_name_of_val"
            | "downcast"
            | "downcast_ref"
            | "downcast_mut"
            | "is_instance"
    )
}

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

    /// Native HIR bridge: lowers a parsed [`crate::Program`] and runs [`FinalParadigmChecker`].
    pub fn check_hir_program(file: &str, program: &crate::Program) -> Vec<UnifiedDiagnostic> {
        check_hir_with_final_paradigm(file, program)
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
        if let Some(owner) = &item.owner
            && item.receiver != ReceiverKind::None
        {
            self.declare("self".to_string(), owner.clone(), BindingKind::ImmutableVal);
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
                        paradigm_error(
                            "E-TYP-LET-MISMATCH",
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
                        paradigm_error(
                            "E-PAR-SLOT-OUTSIDE-FOR",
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
                                paradigm_error(
                                    "E-PAR-SLOT-OUT-OF-SCOPE",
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
                                        paradigm_error(
                                            "E-TYP-SLOT-ASSIGN-MISMATCH",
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
                                        paradigm_error(
                                            "E-TYP-SLOT-NON-NUMERIC",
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
                                        paradigm_error(
                                            "E-TYP-SLOT-OP-MISMATCH",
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
                        paradigm_error(
                            "E-TYP-COND-NOT-BOOL",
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
                if let Expr::MethodCall { method, span, .. } = expr
                    && ty != TypeSig::Unit
                    && ty != TypeSig::Never
                {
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

    fn declare_loop_slot(&mut self, decl: &LoopSlotDecl) {
        let init_ty = self.check_expr(&decl.init);
        if init_ty != TypeSig::Never && init_ty != decl.ty {
            self.diags.push(
                paradigm_error(
                    "E-TYP-SLOT-INIT-MISMATCH",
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
                    .with_fix(FixHint::new(
                        "use a bounded range `0..N` or a `@cap(N)` collection",
                    )),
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
            ForBound::BoundedIter { static_cap, .. } => {
                match static_cap {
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
                }
            }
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
            Expr::Diverge { kind, span } => {
                if matches!(kind.as_str(), "break" | "continue") && self.loop_depth == 0 {
                    self.diags.push(
                        paradigm_error(
                            "E-PAR-LOOP-CTRL-OUTSIDE-LOOP",
                            span.clone(),
                            format!(
                                "loop control `{kind}` is not permitted outside an enclosing `for` loop"
                            ),
                        )
                        .with_symbol(kind.clone())
                        .with_fix(FixHint::new("move loop control inside a bounded `for` loop or use `return`")),
                    );
                }
                TypeSig::Never
            }

            Expr::Var { name, span } => match self.lookup(name).cloned() {
                Some(info) => {
                    if let BindingKind::LoopSlot { closure_depth, .. } = info.kind
                        && self.closure_depth > closure_depth
                    {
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
                if is_forbidden_runtime_type_inspect_op(method) {
                    self.diags.push(
                        paradigm_error(
                            "E-TYP-NO-RUNTIME-TYPE-INSPECT",
                            span.clone(),
                            format!(
                                "runtime type inspection method `{recv_ty}.{method}` is forbidden in Gift v1.0"
                            ),
                        )
                        .with_symbol(format!("{recv_ty}.{method}"))
                        .with_fix(FixHint::new("use exhaustive `match` on static sum types instead of runtime type inspection")),
                    );
                    return TypeSig::Never;
                }
                let Some(sig) = self.env.methods.get(&(recv_ty.clone(), method.clone())) else {
                    self.diags.push(
                        paradigm_error(
                            "E-TYP-UNKNOWN-METHOD",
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
                        paradigm_error(
                            "E-TYP-ARG-ARITY",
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
                                paradigm_error(
                                    "E-TYP-ARG-MISMATCH",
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
                        paradigm_error(
                            "E-TYP-COND-NOT-BOOL",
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
                                    paradigm_error(
                                        "E-TYP-WHEN-BRANCH-MISMATCH",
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
                        paradigm_error(
                            "E-TYP-REDUNDANT-ARM",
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
                        paradigm_error(
                            "E-TYP-NON-EXHAUSTIVE",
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
                    self.bind_pattern_vars(&arm.pattern, &scrut_ty, &arm.span);
                    if let Some(g) = &arm.guard {
                        let g_ty = self.check_expr(g);
                        if g_ty != TypeSig::Bool && g_ty != TypeSig::Never {
                            self.diags.push(
                                paradigm_error(
                                    "E-TYP-GUARD-NOT-BOOL",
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
                                    paradigm_error(
                                        "E-TYP-MATCH-ARM-MISMATCH",
                                        arm.span.clone(),
                                        format!("match arm returns `{arm_ty}`, expected `{prev}`"),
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

            Expr::DotVariant {
                variant,
                expected_enum,
                span,
            } => {
                if let Some(en) = expected_enum {
                    return TypeSig::Enum(en.clone());
                }
                let matching_enums: Vec<String> = self
                    .env
                    .enums
                    .iter()
                    .filter(|(_, ctors)| ctors.iter().any(|c| c.name == *variant))
                    .map(|(name, _)| name.clone())
                    .collect();
                if matching_enums.len() == 1 {
                    TypeSig::Enum(matching_enums[0].clone())
                } else if matching_enums.len() > 1 {
                    self.diags.push(
                        paradigm_error(
                            "E-TYP-AMBIGUOUS-DOT-VARIANT",
                            span.clone(),
                            format!(
                                "shorthand variant `.{variant}` is ambiguous across enums: {}",
                                matching_enums.join(", ")
                            ),
                        )
                        .with_symbol(format!(".{variant}"))
                        .with_fix(FixHint::new(format!(
                            "qualify explicitly as `{}.{variant}`",
                            matching_enums[0]
                        ))),
                    );
                    TypeSig::Never
                } else {
                    TypeSig::Never
                }
            }

            Expr::RuntimeTypeInspect { op, arg, span } => {
                let _ = self.check_expr(arg);
                self.diags.push(
                    paradigm_error(
                        "E-TYP-NO-RUNTIME-TYPE-INSPECT",
                        span.clone(),
                        format!(
                            "runtime type inspection `{op}` is forbidden in Gift v1.0"
                        ),
                    )
                    .with_symbol(op.clone())
                    .with_fix(FixHint::new(
                        "use static sum types and exhaustive `match` instead of runtime type inspection",
                    )),
                );
                TypeSig::Never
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

    fn collect_pattern_bindings(
        env: &TypeEnv,
        pat: &Pattern,
        ty: &TypeSig,
        out: &mut BTreeMap<String, TypeSig>,
    ) {
        match pat {
            Pattern::Var(name) => {
                out.insert(name.clone(), ty.clone());
            }
            Pattern::Tuple(sub_pats) => {
                if let TypeSig::Tuple(elem_tys) = ty {
                    for (p, t) in sub_pats.iter().zip(elem_tys) {
                        Self::collect_pattern_bindings(env, p, t, out);
                    }
                }
            }
            Pattern::Ctor { name, args } => {
                if let TypeSig::Enum(en) = ty
                    && let Some(ctors) = env.enums.get(en)
                    && let Some(sig) = ctors.iter().find(|c| c.name == *name)
                {
                    for (p, t) in args.iter().zip(&sig.field_types) {
                        Self::collect_pattern_bindings(env, p, t, out);
                    }
                }
            }
            Pattern::Or(alts) => {
                if let Some(first) = alts.first() {
                    Self::collect_pattern_bindings(env, first, ty, out);
                }
            }
            Pattern::Wildcard | Pattern::UnitLit | Pattern::BoolLit(_) | Pattern::IntLit(_) => {}
        }
    }

    fn bind_pattern_vars(&mut self, pat: &Pattern, ty: &TypeSig, span: &SourceSpan) {
        match pat {
            Pattern::Var(name) => {
                self.declare(name.clone(), ty.clone(), BindingKind::ImmutableVal);
            }
            Pattern::Tuple(sub_pats) => {
                if let TypeSig::Tuple(elem_tys) = ty {
                    for (p, t) in sub_pats.iter().zip(elem_tys) {
                        self.bind_pattern_vars(p, t, span);
                    }
                }
            }
            Pattern::Ctor { name, args } => {
                if let TypeSig::Enum(en) = ty
                    && let Some(ctors) = self.env.enums.get(en)
                    && let Some(sig) = ctors.iter().find(|c| c.name == *name)
                {
                    for (p, t) in args.iter().zip(&sig.field_types) {
                        self.bind_pattern_vars(p, t, span);
                    }
                }
            }
            Pattern::Or(alts) => {
                if let Some((first, rest)) = alts.split_first() {
                    let mut expected_bindings = BTreeMap::new();
                    Self::collect_pattern_bindings(self.env, first, ty, &mut expected_bindings);
                    for alt in rest {
                        let mut alt_bindings = BTreeMap::new();
                        Self::collect_pattern_bindings(self.env, alt, ty, &mut alt_bindings);
                        if alt_bindings != expected_bindings {
                            self.diags.push(
                                paradigm_error(
                                    "E-TYP-OR-PAT-BINDING-MISMATCH",
                                    span.clone(),
                                    format!(
                                        "or-pattern alternatives `{first}` and `{alt}` must bind the exact same variables and types"
                                    ),
                                )
                                .with_fix(FixHint::new(
                                    "ensure every branch of an `|` pattern binds identical variable names with identical types",
                                )),
                            );
                        }
                    }
                    self.bind_pattern_vars(first, ty, span);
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

    let missing_witness =
        find_missing_witness(env, &prefix_matrix, &col_types).and_then(|mut w| w.pop());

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
fn is_useful(
    env: &TypeEnv,
    matrix: &[Vec<Pattern>],
    row: &[Pattern],
    col_types: &[TypeSig],
) -> bool {
    if matrix.is_empty() {
        return true;
    }
    if row.is_empty() {
        return false;
    }
    let (first, rest) = (&row[0], &row[1..]);
    let head_ty = &col_types[0];
    let rest_tys = &col_types[1..];

    let head = match first {
        Pattern::Or(alts) => {
            return alts.iter().any(|alt| {
                let mut alt_row = Vec::with_capacity(row.len());
                alt_row.push(alt.clone());
                alt_row.extend_from_slice(rest);
                is_useful(env, matrix, &alt_row, col_types)
            });
        }
        Pattern::Wildcard | Pattern::Var(_) => {
            let present = collect_col0_ctors(matrix);
            return if is_complete_signature(env, head_ty, &present) {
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
            };
        }
        Pattern::UnitLit => CtorHead::Unit,
        Pattern::BoolLit(b) => CtorHead::Bool(*b),
        Pattern::IntLit(i) => CtorHead::Int(*i),
        Pattern::Tuple(ps) => CtorHead::Tuple(ps.len()),
        Pattern::Ctor { name, args } => CtorHead::EnumCtor {
            name: name.clone(),
            arity: args.len(),
        },
    };
    let spec_mat = specialize_matrix(matrix, &head);
    let spec_rows = specialize_row(row, &head);
    let mut next_tys = ctor_arg_types(env, head_ty, &head);
    next_tys.extend_from_slice(rest_tys);
    spec_rows
        .iter()
        .any(|sr| is_useful(env, &spec_mat, sr, &next_tys))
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


// ============================================================================
// Native HIR (`crate::Program`) -> FinalParadigmChecker Bridge (GAP-02)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HirVarKind {
    Immutable,
    OuterVar,
    LoopSlot,
    InductionVar,
}

struct HirLoweringCtx<'a> {
    file: &'a str,
    enum_names: BTreeSet<String>,
    record_fields: BTreeMap<String, BTreeMap<String, TypeSig>>,
    fn_decls: BTreeMap<String, &'a crate::FnDecl>,
    effect_op_rets: BTreeMap<(String, String), TypeSig>,
    scopes: Vec<BTreeMap<String, (TypeSig, HirVarKind)>>,
    loop_depth: usize,
}

impl<'a> HirLoweringCtx<'a> {
    fn new(file: &'a str, program: &'a crate::Program) -> Self {
        let enum_names: BTreeSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();
        let mut record_fields: BTreeMap<String, BTreeMap<String, TypeSig>> = BTreeMap::new();
        for rec in &program.records {
            let mut fields = BTreeMap::new();
            for f in &rec.fields {
                fields.insert(f.name.clone(), lower_hir_type(&f.ty, &enum_names));
            }
            record_fields.insert(rec.name.clone(), fields);
        }
        let mut fn_decls = BTreeMap::new();
        for func in &program.functions {
            fn_decls.insert(func.name.clone(), func);
        }
        let mut effect_op_rets = BTreeMap::new();
        for eff in &program.effects {
            for op in &eff.ops {
                effect_op_rets.insert(
                    (eff.name.clone(), op.name.clone()),
                    lower_hir_type(&op.ret_ty, &enum_names),
                );
            }
        }
        Self {
            file,
            enum_names,
            record_fields,
            fn_decls,
            effect_op_rets,
            scopes: vec![BTreeMap::new()],
            loop_depth: 0,
        }
    }

    fn span_of(&self, span: crate::Span) -> SourceSpan {
        SourceSpan::point(
            self.file,
            span.line.max(1) as u32,
            span.col.max(1) as u32,
        )
    }

    fn push_scope(&mut self) {
        self.scopes.push(BTreeMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn declare(&mut self, name: String, ty: TypeSig, kind: HirVarKind) {
        if let Some(top) = self.scopes.last_mut() {
            top.insert(name, (ty, kind));
        }
    }

    fn lookup(&self, name: &str) -> Option<(TypeSig, HirVarKind)> {
        for scope in self.scopes.iter().rev() {
            if let Some(info) = scope.get(name) {
                return Some(info.clone());
            }
        }
        None
    }

    fn lower_function(&mut self, func: &crate::FnDecl) -> FnItem {
        self.push_scope();
        let mut params = Vec::with_capacity(func.params.len());
        for p in &func.params {
            let sig = lower_hir_type(&p.ty, &self.enum_names);
            self.declare(p.name.clone(), sig.clone(), HirVarKind::Immutable);
            params.push((p.name.clone(), sig));
        }
        let ret = lower_hir_type(&func.ret_ty, &self.enum_names);
        let (body, _) = self.lower_block(&func.body);
        self.pop_scope();
        FnItem {
            name: func.name.clone(),
            receiver: ReceiverKind::None,
            owner: None,
            params,
            ret,
            body,
            span: self.span_of(func.span),
        }
    }

    fn lower_block(&mut self, block: &crate::Block) -> (Expr, TypeSig) {
        self.push_scope();
        let mut out_stmts: Vec<Stmt> = Vec::new();
        let mut implicit_tail: Option<(Expr, TypeSig)> = None;

        let last_idx = block.stmts.len().saturating_sub(1);
        for (idx, stmt) in block.stmts.iter().enumerate() {
            if block.tail.is_none()
                && idx == last_idx
                && let crate::Stmt::Return { value, span } = stmt
            {
                let (expr, ty) = self.lower_expr(value, *span);
                implicit_tail = Some((expr, ty));
                continue;
            }
            self.lower_stmt(stmt, &mut out_stmts);
        }

        let (tail, tail_ty) = if let Some(ref tail_expr) = block.tail {
            let (expr, ty) = self.lower_expr(tail_expr, block.span);
            (Some(Box::new(expr)), ty)
        } else if let Some((expr, ty)) = implicit_tail {
            (Some(Box::new(expr)), ty)
        } else {
            (None, TypeSig::Unit)
        };

        self.pop_scope();
        (
            Expr::Block {
                stmts: out_stmts,
                tail,
                span: self.span_of(block.span),
            },
            tail_ty,
        )
    }

    fn lower_stmt(&mut self, stmt: &crate::Stmt, out: &mut Vec<Stmt>) {
        match stmt {
            crate::Stmt::Let {
                name,
                ty,
                value,
                span,
            } => {
                let (val_expr, val_ty) = self.lower_expr(value, *span);
                let decl_ty = match ty {
                    Some(ann) => lower_hir_type(ann, &self.enum_names),
                    None => val_ty,
                };
                self.declare(name.clone(), decl_ty.clone(), HirVarKind::Immutable);
                out.push(Stmt::Let {
                    name: name.clone(),
                    ty: decl_ty,
                    value: val_expr,
                    span: self.span_of(*span),
                });
            }
            crate::Stmt::Var {
                name,
                ty,
                value,
                span,
            } => {
                let (val_expr, val_ty) = self.lower_expr(value, *span);
                let decl_ty = match ty {
                    Some(ann) => lower_hir_type(ann, &self.enum_names),
                    None => val_ty,
                };
                if self.loop_depth > 0 {
                    self.declare(name.clone(), decl_ty.clone(), HirVarKind::LoopSlot);
                    out.push(Stmt::DeclLoopSlot(LoopSlotDecl {
                        name: name.clone(),
                        ty: decl_ty,
                        init: val_expr,
                        span: self.span_of(*span),
                    }));
                } else {
                    self.declare(name.clone(), decl_ty.clone(), HirVarKind::OuterVar);
                    out.push(Stmt::Let {
                        name: name.clone(),
                        ty: decl_ty,
                        value: val_expr,
                        span: self.span_of(*span),
                    });
                }
            }
            crate::Stmt::Assign { name, value, span } => {
                let target_kind = self.lookup(name).map(|(_, k)| k);
                match target_kind {
                    Some(HirVarKind::LoopSlot | HirVarKind::InductionVar) => {
                        let (op, rhs_expr) = match value {
                            crate::Expr::BinOp {
                                op: crate::BinOp::Add | crate::BinOp::CheckedAdd,
                                lhs,
                                rhs,
                            } if matches!(lhs.as_ref(), crate::Expr::Var(v) if v == name) => {
                                let (r, _) = self.lower_expr(rhs, *span);
                                (SlotUpdateOp::AddAssign, r)
                            }
                            crate::Expr::BinOp {
                                op: crate::BinOp::Sub | crate::BinOp::CheckedSub,
                                lhs,
                                rhs,
                            } if matches!(lhs.as_ref(), crate::Expr::Var(v) if v == name) => {
                                let (r, _) = self.lower_expr(rhs, *span);
                                (SlotUpdateOp::SubAssign, r)
                            }
                            _ => {
                                let (v, _) = self.lower_expr(value, *span);
                                (SlotUpdateOp::Assign, v)
                            }
                        };
                        out.push(Stmt::SlotUpdate {
                            target: name.clone(),
                            op,
                            value: rhs_expr,
                            span: self.span_of(*span),
                        });
                    }
                    _ => {
                        let (val_expr, _) = self.lower_expr(value, *span);
                        out.push(Stmt::Expr(val_expr));
                    }
                }
            }
            crate::Stmt::For {
                var,
                start,
                end,
                body,
                span,
            } => {
                let (start_expr, _) = self.lower_expr(start, *span);
                let (end_expr, _) = self.lower_expr(end, *span);
                out.push(Stmt::Expr(start_expr));
                out.push(Stmt::Expr(end_expr));

                let bound = match (start, end) {
                    (crate::Expr::IntLit(s), crate::Expr::IntLit(e)) => {
                        if let (Ok(s64), Ok(e64)) = (i64::try_from(*s), i64::try_from(*e)) {
                            ForBound::Range {
                                start: s64,
                                end: e64,
                                inclusive: false,
                                step: 1,
                            }
                        } else {
                            ForBound::BoundedIter {
                                collection_ty: TypeSig::Int,
                                static_cap: Some(DEFAULT_MAX_LOOP_BOUND),
                            }
                        }
                    }
                    _ => ForBound::BoundedIter {
                        collection_ty: TypeSig::Int,
                        static_cap: Some(DEFAULT_MAX_LOOP_BOUND),
                    },
                };

                self.loop_depth += 1;
                self.push_scope();
                self.declare(var.clone(), TypeSig::Int, HirVarKind::InductionVar);
                let mut body_stmts = Vec::new();
                for inner in &body.stmts {
                    self.lower_stmt(inner, &mut body_stmts);
                }
                if let Some(ref tail) = body.tail {
                    let (tail_expr, _) = self.lower_expr(tail, body.span);
                    body_stmts.push(Stmt::Expr(tail_expr));
                }
                self.pop_scope();
                self.loop_depth -= 1;

                out.push(Stmt::For {
                    induction_var: var.clone(),
                    bound,
                    slots: Vec::new(),
                    body: body_stmts,
                    span: self.span_of(*span),
                });
            }
            crate::Stmt::Return { value, span } => {
                let (val_expr, _) = self.lower_expr(value, *span);
                out.push(Stmt::Expr(val_expr));
            }
            crate::Stmt::Expr { expr, span } => {
                let (lowered, _) = self.lower_expr(expr, *span);
                out.push(Stmt::Expr(lowered));
            }
        }
    }

    fn lower_expr(&mut self, expr: &crate::Expr, span: crate::Span) -> (Expr, TypeSig) {
        let src_span = self.span_of(span);
        match expr {
            crate::Expr::IntLit(v) => (Expr::LitInt(*v as i64), TypeSig::Int),
            crate::Expr::DecimalLit { mantissa, .. } => {
                (Expr::LitInt(*mantissa as i64), TypeSig::Int)
            }
            crate::Expr::DurationLit { millis, .. } => {
                (Expr::LitInt(*millis as i64), TypeSig::Int)
            }
            crate::Expr::BoolLit(b) => (Expr::LitBool(*b), TypeSig::Bool),
            crate::Expr::StrLit(_) => (Expr::TypedVal(TypeSig::Str), TypeSig::Str),
            crate::Expr::Var(name) => match self.lookup(name) {
                Some((ty, _)) => (
                    Expr::Var {
                        name: name.clone(),
                        span: src_span,
                    },
                    ty,
                ),
                None => (Expr::TypedVal(TypeSig::Never), TypeSig::Never),
            },
            crate::Expr::UnaryNeg(inner) => {
                let (e, _) = self.lower_expr(inner, span);
                (
                    Expr::Block {
                        stmts: vec![Stmt::Expr(e)],
                        tail: Some(Box::new(Expr::TypedVal(TypeSig::Int))),
                        span: src_span,
                    },
                    TypeSig::Int,
                )
            }
            crate::Expr::UnaryNot(inner) => {
                let (e, _) = self.lower_expr(inner, span);
                (
                    Expr::Block {
                        stmts: vec![Stmt::Expr(e)],
                        tail: Some(Box::new(Expr::TypedVal(TypeSig::Bool))),
                        span: src_span,
                    },
                    TypeSig::Bool,
                )
            }
            crate::Expr::BinOp { op, lhs, rhs } => {
                let (l, _) = self.lower_expr(lhs, span);
                let (r, _) = self.lower_expr(rhs, span);
                let res_ty = match op {
                    crate::BinOp::Add
                    | crate::BinOp::Sub
                    | crate::BinOp::Mul
                    | crate::BinOp::CheckedAdd
                    | crate::BinOp::CheckedSub
                    | crate::BinOp::CheckedMul
                    | crate::BinOp::CheckedDiv
                    | crate::BinOp::CheckedMod => TypeSig::Int,
                    crate::BinOp::Eq
                    | crate::BinOp::Ne
                    | crate::BinOp::Lt
                    | crate::BinOp::Le
                    | crate::BinOp::Gt
                    | crate::BinOp::Ge
                    | crate::BinOp::And
                    | crate::BinOp::Or => TypeSig::Bool,
                };
                (
                    Expr::Block {
                        stmts: vec![Stmt::Expr(l), Stmt::Expr(r)],
                        tail: Some(Box::new(Expr::TypedVal(res_ty.clone()))),
                        span: src_span,
                    },
                    res_ty,
                )
            }
            crate::Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let (c, _) = self.lower_expr(cond, span);
                let (t, t_ty) = self.lower_expr(then_expr, span);
                let (e, e_ty) = self.lower_expr(else_expr, span);
                let unified = t_ty.unify(&e_ty).unwrap_or(t_ty);
                (
                    Expr::When {
                        cond: Box::new(c),
                        then_branch: Box::new(t),
                        else_branch: Some(Box::new(e)),
                        span: src_span,
                    },
                    unified,
                )
            }
            crate::Expr::Call { name, args } => {
                let mut lowered_args = Vec::with_capacity(args.len());
                let mut arg_tys = Vec::with_capacity(args.len());
                for a in args {
                    let (le, lt) = self.lower_expr(a, span);
                    lowered_args.push(le);
                    arg_tys.push(lt);
                }

                if is_forbidden_runtime_type_inspect_op(name)
                    && !self.fn_decls.contains_key(name)
                {
                    let first_arg = lowered_args.into_iter().next().unwrap_or(Expr::LitUnit);
                    return (
                        Expr::RuntimeTypeInspect {
                            op: name.clone(),
                            arg: Box::new(first_arg),
                            span: src_span,
                        },
                        TypeSig::Never,
                    );
                }

                let ret_ty = match self.fn_decls.get(name) {
                    Some(callee) => {
                        if callee.type_params.is_empty() {
                            lower_hir_type(&callee.ret_ty, &self.enum_names)
                        } else {
                            let mut subst: BTreeMap<String, TypeSig> = BTreeMap::new();
                            for (param, arg_ty) in callee.params.iter().zip(&arg_tys) {
                                if let crate::Type::Named(tp) = &param.ty
                                    && callee.type_params.contains(tp)
                                    && *arg_ty != TypeSig::Never
                                {
                                    subst.insert(tp.clone(), arg_ty.clone());
                                }
                            }
                            if let crate::Type::Named(ret_name) = &callee.ret_ty
                                && callee.type_params.contains(ret_name)
                            {
                                subst.get(ret_name).cloned().unwrap_or(TypeSig::Never)
                            } else {
                                lower_hir_type(&callee.ret_ty, &self.enum_names)
                            }
                        }
                    }
                    None => TypeSig::Never,
                };

                let stmts: Vec<Stmt> = lowered_args.into_iter().map(Stmt::Expr).collect();
                (
                    Expr::Block {
                        stmts,
                        tail: Some(Box::new(Expr::TypedVal(ret_ty.clone()))),
                        span: src_span,
                    },
                    ret_ty,
                )
            }
            crate::Expr::Perform {
                effect_name,
                op,
                args,
            } => {
                let mut stmts = Vec::with_capacity(args.len());
                for a in args {
                    let (le, _) = self.lower_expr(a, span);
                    stmts.push(Stmt::Expr(le));
                }
                let ret_ty = self
                    .effect_op_rets
                    .get(&(effect_name.clone(), op.clone()))
                    .cloned()
                    .unwrap_or(TypeSig::Int);
                (
                    Expr::Block {
                        stmts,
                        tail: Some(Box::new(Expr::TypedVal(ret_ty.clone()))),
                        span: src_span,
                    },
                    ret_ty,
                )
            }
            crate::Expr::RecordLit { type_name, fields } => {
                let mut stmts = Vec::with_capacity(fields.len());
                for (_, val) in fields {
                    let (le, _) = self.lower_expr(val, span);
                    stmts.push(Stmt::Expr(le));
                }
                let ty = TypeSig::Struct(type_name.clone());
                (
                    Expr::Block {
                        stmts,
                        tail: Some(Box::new(Expr::TypedVal(ty.clone()))),
                        span: src_span,
                    },
                    ty,
                )
            }
            crate::Expr::FieldAccess { target, field } => {
                let (t_expr, t_ty) = self.lower_expr(target, span);
                let field_ty = match &t_ty {
                    TypeSig::Struct(rec_name) => self
                        .record_fields
                        .get(rec_name)
                        .and_then(|fields| fields.get(field))
                        .cloned()
                        .unwrap_or(TypeSig::Never),
                    _ => TypeSig::Never,
                };
                (
                    Expr::Block {
                        stmts: vec![Stmt::Expr(t_expr)],
                        tail: Some(Box::new(Expr::TypedVal(field_ty.clone()))),
                        span: src_span,
                    },
                    field_ty,
                )
            }
            crate::Expr::EnumVariant { enum_name, variant } => {
                if self.enum_names.contains(enum_name) {
                    let ty = TypeSig::Enum(enum_name.clone());
                    (Expr::TypedVal(ty.clone()), ty)
                } else if let Some((TypeSig::Struct(rec_name), _)) = self.lookup(enum_name) {
                    let field_ty = self
                        .record_fields
                        .get(&rec_name)
                        .and_then(|fields| fields.get(variant))
                        .cloned()
                        .unwrap_or(TypeSig::Never);
                    (Expr::TypedVal(field_ty.clone()), field_ty)
                } else {
                    (Expr::TypedVal(TypeSig::Never), TypeSig::Never)
                }
            }
            crate::Expr::Match { scrutinee, arms } => {
                let (scrut_expr, _) = self.lower_expr(scrutinee, span);
                let mut lowered_arms = Vec::with_capacity(arms.len());
                let mut result_ty: Option<TypeSig> = None;
                for arm in arms {
                    let (body_expr, body_ty) = self.lower_expr(&arm.body, arm.span);
                    result_ty = match result_ty {
                        None => Some(body_ty),
                        Some(prev) => Some(prev.unify(&body_ty).unwrap_or(prev)),
                    };
                    lowered_arms.push(MatchArm {
                        pattern: Pattern::Ctor {
                            name: arm.variant.clone(),
                            args: Vec::new(),
                        },
                        guard: None,
                        body: body_expr,
                        span: self.span_of(arm.span),
                    });
                }
                let ty = result_ty.unwrap_or(TypeSig::Never);
                (
                    Expr::Match {
                        scrutinee: Box::new(scrut_expr),
                        arms: lowered_arms,
                        span: src_span,
                    },
                    ty,
                )
            }
            crate::Expr::Block(block) => self.lower_block(block),
        }
    }
}

fn lower_hir_type(ty: &crate::Type, enum_names: &BTreeSet<String>) -> TypeSig {
    match ty {
        crate::Type::Int => TypeSig::Int,
        crate::Type::Bool => TypeSig::Bool,
        crate::Type::Named(name) => match name.as_str() {
            "Int" | "Decimal" | "Duration" => TypeSig::Int,
            "Bool" => TypeSig::Bool,
            "String" | "Text" | "Str" => TypeSig::Str,
            "Unit" => TypeSig::Unit,
            other if enum_names.contains(other) => TypeSig::Enum(other.to_string()),
            other => TypeSig::Struct(other.to_string()),
        },
        crate::Type::Generic { name, .. } => TypeSig::Struct(name.clone()),
    }
}

/// Lowers a native Gift HIR [`crate::Program`] into [`FinalParadigmChecker`] items
/// and runs all paradigm, MVS-2A loop-slot, Maranget exhaustiveness/redundancy,
/// and runtime type-inspection checks.
pub fn check_hir_with_final_paradigm(
    file: &str,
    program: &crate::Program,
) -> Vec<UnifiedDiagnostic> {
    let mut env = TypeEnv::new();
    for en in &program.enums {
        let ctors = en
            .variants
            .iter()
            .map(|v| CtorSig {
                name: v.clone(),
                field_types: Vec::new(),
            })
            .collect();
        env.register_enum(en.name.clone(), ctors);
    }

    let mut lowering = HirLoweringCtx::new(file, program);
    let items: Vec<FnItem> = program
        .functions
        .iter()
        .map(|func| lowering.lower_function(func))
        .collect();

    FinalParadigmChecker::check_functions(&env, &items)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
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
                stmts: vec![Stmt::Expr(Expr::MethodCall {
                    receiver: Box::new(Expr::Var {
                        name: "l".into(),
                        span: sp(10),
                    }),
                    method: "credit".into(),
                    args: vec![Expr::LitInt(5)],
                    span: sp(10),
                })],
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
                    slots: vec![LoopSlotDecl {
                        name: "acc".into(),
                        ty: TypeSig::Int,
                        init: Expr::LitInt(0),
                        span: sp(20),
                    }],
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

    #[test]
    fn hir_bridge_accepts_valid_program_and_catches_real_violations() {
        let valid_src = r#"
            type Status = Open | Closed;

            fn score(s: Status, n: Int) -> Int {
                var acc = 0;
                for i in 0..n {
                    acc = acc + i;
                }
                match s {
                    Status.Open => acc,
                    Status.Closed => 0,
                }
            }
        "#;
        let valid_prog = crate::parse(valid_src).expect("valid program must parse");
        let valid_diags = check_hir_with_final_paradigm("valid.gift", &valid_prog);
        assert!(
            valid_diags.is_empty(),
            "expected zero diagnostics on valid HIR program, got: {valid_diags:?}"
        );

        let invalid_src = r#"
            type Status = Open | Closed | Pending;

            fn bad(s: Status, x: Int) -> Int {
                let flag: Bool = 42;
                let r = if x { 1 } else { true };
                let t = typeof(x);
                match s {
                    Status.Open => 1,
                    Status.Open => 2,
                }
            }
        "#;
        let invalid_prog = crate::parse(invalid_src).expect("invalid program must parse");
        let diags = FinalParadigmChecker::check_hir_program("bad.gift", &invalid_prog);
        let codes: BTreeSet<String> = diags.iter().map(|d| d.code.full_code()).collect();
        assert!(codes.contains("E-TYP-LET-MISMATCH"), "got: {codes:?}");
        assert!(codes.contains("E-TYP-COND-NOT-BOOL"), "got: {codes:?}");
        assert!(codes.contains("E-TYP-WHEN-BRANCH-MISMATCH"), "got: {codes:?}");
        assert!(codes.contains("E-TYP-NO-RUNTIME-TYPE-INSPECT"), "got: {codes:?}");
        assert!(codes.contains("E-TYP-REDUNDANT-ARM"), "got: {codes:?}");
        assert!(codes.contains("E-TYP-NON-EXHAUSTIVE"), "got: {codes:?}");
    }

    #[test]
    fn emits_all_20_canonical_typ_and_par_codes_on_real_violations() {
        let mut env = sample_env();
        env.register_enum(
            "Alpha",
            vec![
                CtorSig { name: "Shared".into(), field_types: vec![] },
                CtorSig { name: "OnlyA".into(), field_types: vec![] },
            ],
        );
        env.register_enum(
            "Beta",
            vec![
                CtorSig { name: "Shared".into(), field_types: vec![] },
                CtorSig { name: "OnlyB".into(), field_types: vec![] },
            ],
        );

        let f = FnItem {
            name: "trigger_all".into(),
            receiver: ReceiverKind::None,
            owner: None,
            params: vec![
                ("l".into(), TypeSig::Struct("Ledger".into())),
                ("ob".into(), TypeSig::Enum("OptionBool".into())),
            ],
            ret: TypeSig::Unit,
            body: Expr::Block {
                stmts: vec![
                    // E-TYP-LET-MISMATCH
                    Stmt::Let {
                        name: "bad_let".into(),
                        ty: TypeSig::Bool,
                        value: Expr::LitInt(1),
                        span: sp(100),
                    },
                    // E-PAR-SLOT-OUTSIDE-FOR + E-TYP-SLOT-INIT-MISMATCH
                    Stmt::DeclLoopSlot(LoopSlotDecl {
                        name: "outer_slot".into(),
                        ty: TypeSig::Bool,
                        init: Expr::LitInt(9),
                        span: sp(101),
                    }),
                    // E-PAR-SLOT-OUT-OF-SCOPE + E-TYP-SLOT-ASSIGN-MISMATCH
                    Stmt::SlotUpdate {
                        target: "outer_slot".into(),
                        op: SlotUpdateOp::Assign,
                        value: Expr::LitInt(7),
                        span: sp(102),
                    },
                    // E-TYP-SLOT-NON-NUMERIC
                    Stmt::SlotUpdate {
                        target: "outer_slot".into(),
                        op: SlotUpdateOp::AddAssign,
                        value: Expr::LitBool(true),
                        span: sp(103),
                    },
                    // E-TYP-SLOT-OP-MISMATCH inside bounded for
                    Stmt::For {
                        induction_var: "i".into(),
                        bound: ForBound::Range { start: 0, end: 3, inclusive: false, step: 1 },
                        slots: vec![LoopSlotDecl {
                            name: "num_slot".into(),
                            ty: TypeSig::Int,
                            init: Expr::LitInt(0),
                            span: sp(104),
                        }],
                        body: vec![Stmt::SlotUpdate {
                            target: "num_slot".into(),
                            op: SlotUpdateOp::AddAssign,
                            value: Expr::LitBool(true),
                            span: sp(105),
                        }],
                        span: sp(104),
                    },
                    // E-TYP-UNKNOWN-METHOD
                    Stmt::Expr(Expr::MethodCall {
                        receiver: Box::new(Expr::Var { name: "l".into(), span: sp(106) }),
                        method: "missing_method".into(),
                        args: vec![],
                        span: sp(106),
                    }),
                    // E-TYP-ARG-ARITY
                    Stmt::Expr(Expr::MethodCall {
                        receiver: Box::new(Expr::Var { name: "l".into(), span: sp(107) }),
                        method: "credit".into(),
                        args: vec![],
                        span: sp(107),
                    }),
                    // E-TYP-ARG-MISMATCH
                    Stmt::Expr(Expr::MethodCall {
                        receiver: Box::new(Expr::Var { name: "l".into(), span: sp(108) }),
                        method: "credit".into(),
                        args: vec![Expr::LitBool(false)],
                        span: sp(108),
                    }),
                    // E-TYP-COND-NOT-BOOL + E-TYP-WHEN-BRANCH-MISMATCH
                    Stmt::Expr(Expr::When {
                        cond: Box::new(Expr::LitInt(5)),
                        then_branch: Box::new(Expr::LitInt(1)),
                        else_branch: Some(Box::new(Expr::LitBool(true))),
                        span: sp(109),
                    }),
                    // E-TYP-AMBIGUOUS-DOT-VARIANT
                    Stmt::Expr(Expr::DotVariant {
                        variant: "Shared".into(),
                        expected_enum: None,
                        span: sp(110),
                    }),
                    // E-TYP-NO-RUNTIME-TYPE-INSPECT
                    Stmt::Expr(Expr::RuntimeTypeInspect {
                        op: "typeof".into(),
                        arg: Box::new(Expr::LitInt(1)),
                        span: sp(111),
                    }),
                    // E-PAR-LOOP-CTRL-OUTSIDE-LOOP
                    Stmt::Expr(Expr::Diverge {
                        kind: "break".into(),
                        span: sp(112),
                    }),
                    // E-TYP-NON-EXHAUSTIVE + E-TYP-REDUNDANT-ARM + E-TYP-GUARD-NOT-BOOL
                    // + E-TYP-MATCH-ARM-MISMATCH + E-TYP-OR-PAT-BINDING-MISMATCH
                    Stmt::Expr(Expr::Match {
                        scrutinee: Box::new(Expr::Var { name: "ob".into(), span: sp(113) }),
                        arms: vec![
                            MatchArm {
                                pattern: Pattern::Or(vec![
                                    Pattern::Ctor { name: "Some".into(), args: vec![Pattern::Var("b".into())] },
                                    Pattern::Ctor { name: "None".into(), args: vec![] },
                                ]),
                                guard: Some(Expr::LitInt(1)),
                                body: Expr::LitInt(10),
                                span: sp(114),
                            },
                            MatchArm {
                                pattern: Pattern::Ctor { name: "None".into(), args: vec![] },
                                guard: None,
                                body: Expr::LitBool(false),
                                span: sp(115),
                            },
                            MatchArm {
                                pattern: Pattern::Ctor { name: "None".into(), args: vec![] },
                                guard: None,
                                body: Expr::LitInt(20),
                                span: sp(116),
                            },
                        ],
                        span: sp(113),
                    }),
                ],
                tail: Some(Box::new(Expr::LitUnit)),
                span: sp(99),
            },
            span: sp(98),
        };

        let diags = FinalParadigmChecker::check_functions(&env, &[f]);
        let codes: BTreeSet<String> = diags.iter().map(|d| d.code.full_code()).collect();
        for required in [
            "E-TYP-AMBIGUOUS-DOT-VARIANT",
            "E-TYP-ARG-ARITY",
            "E-TYP-ARG-MISMATCH",
            "E-TYP-COND-NOT-BOOL",
            "E-TYP-GUARD-NOT-BOOL",
            "E-TYP-LET-MISMATCH",
            "E-TYP-MATCH-ARM-MISMATCH",
            "E-TYP-NO-RUNTIME-TYPE-INSPECT",
            "E-TYP-NON-EXHAUSTIVE",
            "E-TYP-OR-PAT-BINDING-MISMATCH",
            "E-TYP-REDUNDANT-ARM",
            "E-TYP-SLOT-ASSIGN-MISMATCH",
            "E-TYP-SLOT-INIT-MISMATCH",
            "E-TYP-SLOT-NON-NUMERIC",
            "E-TYP-SLOT-OP-MISMATCH",
            "E-TYP-UNKNOWN-METHOD",
            "E-TYP-WHEN-BRANCH-MISMATCH",
            "E-PAR-LOOP-CTRL-OUTSIDE-LOOP",
            "E-PAR-SLOT-OUT-OF-SCOPE",
            "E-PAR-SLOT-OUTSIDE-FOR",
        ] {
            assert!(
                codes.contains(required),
                "missing required code {required}; emitted: {codes:?}"
            );
        }
    }
}
