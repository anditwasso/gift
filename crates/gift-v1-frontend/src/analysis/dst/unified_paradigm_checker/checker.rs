//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0

use std::collections::BTreeMap;

use crate::diagnostic_catalog_ssot::{
    ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP, ERR_E_PAR_SLOT_OUT_OF_SCOPE, ERR_E_PAR_SLOT_OUTSIDE_FOR,
    ERR_E_TYP_AMBIGUOUS_DOT_VARIANT, ERR_E_TYP_ARG_ARITY, ERR_E_TYP_ARG_MISMATCH,
    ERR_E_TYP_COND_NOT_BOOL, ERR_E_TYP_GUARD_NOT_BOOL, ERR_E_TYP_LET_MISMATCH,
    ERR_E_TYP_MATCH_ARM_MISMATCH, ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT, ERR_E_TYP_NON_EXHAUSTIVE,
    ERR_E_TYP_OR_PAT_BINDING_MISMATCH, ERR_E_TYP_REDUNDANT_ARM, ERR_E_TYP_SLOT_ASSIGN_MISMATCH,
    ERR_E_TYP_SLOT_INIT_MISMATCH, ERR_E_TYP_SLOT_NON_NUMERIC, ERR_E_TYP_SLOT_OP_MISMATCH,
    ERR_E_TYP_UNKNOWN_METHOD, ERR_E_TYP_WHEN_BRANCH_MISMATCH,
};
use crate::llm_compact_diag::{DiagDomain, FixHint, SourceSpan, UnifiedDiagnostic};

use super::hir_bridge::check_hir_with_final_paradigm;
use super::maranget::check_match_exhaustiveness;
use super::model::{
    Expr, FnItem, ForBound, LoopSlotDecl, MethodSig, Pattern, ReceiverKind, SlotUpdateOp, Stmt,
    TypeEnv, TypeSig,
};
use super::{is_forbidden_runtime_type_inspect_op, paradigm_error};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BindingKind {
    ImmutableVal,
    InductionVar,
    LoopSlot {
        loop_depth: usize,
        closure_depth: usize,
    },
    /// Local `bind` declared outside a `for` loop; may be accumulated (`<-` inside `for`,
    /// or `+=`/`-=` accumulator update) under M2:50, but forbids non-loop `<-` rebind
    /// and forbids mutation capture in closures.
    LocalAccum {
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
        let ret_is_inferred =
            matches!(&item.ret, TypeSig::Struct(n) if n == "_" || n == "Inferred");
        if body_ty != TypeSig::Never && !ret_is_inferred && !body_ty.compatible_with(&item.ret) {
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
                if val_ty != TypeSig::Never && !val_ty.compatible_with(ty) {
                    self.diags.push(
                        paradigm_error(
                            ERR_E_TYP_LET_MISMATCH,
                            span.clone(),
                            format!("binding `{name}` expected `{ty}`, got `{val_ty}`"),
                        )
                        .with_symbol(name.clone())
                        .with_expected_actual(ty.to_string(), val_ty.to_string()),
                    );
                }
                self.declare(name.clone(), ty.clone(), BindingKind::ImmutableVal);
            }

            Stmt::DeclLocalAccum {
                name,
                ty,
                value,
                span,
            } => {
                let val_ty = self.check_expr(value);
                if val_ty != TypeSig::Never && !val_ty.compatible_with(ty) {
                    self.diags.push(
                        paradigm_error(
                            ERR_E_TYP_LET_MISMATCH,
                            span.clone(),
                            format!("binding `{name}` expected `{ty}`, got `{val_ty}`"),
                        )
                        .with_symbol(name.clone())
                        .with_expected_actual(ty.to_string(), val_ty.to_string()),
                    );
                }
                self.declare(
                    name.clone(),
                    ty.clone(),
                    BindingKind::LocalAccum {
                        closure_depth: self.closure_depth,
                    },
                );
            }

            Stmt::DeclLoopSlot(decl) => {
                if self.loop_depth == 0 {
                    self.diags.push(
                        paradigm_error(
                            ERR_E_PAR_SLOT_OUTSIDE_FOR,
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
                                    ERR_E_PAR_SLOT_OUT_OF_SCOPE,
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
                                if val_ty != TypeSig::Never && !val_ty.compatible_with(&binding.ty)
                                {
                                    self.diags.push(
                                        paradigm_error(
                                            ERR_E_TYP_SLOT_ASSIGN_MISMATCH,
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
                                            ERR_E_TYP_SLOT_NON_NUMERIC,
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
                                } else if val_ty != TypeSig::Never
                                    && !val_ty.compatible_with(&binding.ty)
                                {
                                    self.diags.push(
                                        paradigm_error(
                                            ERR_E_TYP_SLOT_OP_MISMATCH,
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
                    BindingKind::LocalAccum {
                        closure_depth: slot_closure_depth,
                    } => {
                        if self.closure_depth > slot_closure_depth {
                            self.diags.push(
                                UnifiedDiagnostic::error(
                                    DiagDomain::Par,
                                    "SLOT-CAPTURE",
                                    span.clone(),
                                    format!(
                                        "MVS-2A forbids mutating local accumulator `{target}` inside a closure"
                                    ),
                                )
                                .with_symbol(target.clone()),
                            );
                        }
                        match op {
                            SlotUpdateOp::Assign => {
                                if self.loop_depth == 0 {
                                    self.diags.push(
                                        UnifiedDiagnostic::error(
                                            DiagDomain::Par,
                                            "IMMUTABLE-REBIND",
                                            span.clone(),
                                            format!(
                                                "cannot apply `{}` to immutable local `{target}` outside a bounded `for` loop under MVS-2A",
                                                op.symbol()
                                            ),
                                        )
                                        .with_symbol(target.clone())
                                        .with_fix(FixHint::new("bind a new value or accumulate inside a bounded `for` loop")),
                                    );
                                } else if val_ty != TypeSig::Never
                                    && !val_ty.compatible_with(&binding.ty)
                                {
                                    self.diags.push(
                                        paradigm_error(
                                            ERR_E_TYP_SLOT_ASSIGN_MISMATCH,
                                            span.clone(),
                                            format!(
                                                "slot `{target}` has type `{}`, cannot assign `{val_ty}` via `<-`",
                                                binding.ty
                                            ),
                                        )
                                        .with_symbol(target.clone())
                                        .with_expected_actual(
                                            binding.ty.to_string(),
                                            val_ty.to_string(),
                                        ),
                                    );
                                }
                            }
                            SlotUpdateOp::AddAssign | SlotUpdateOp::SubAssign => {
                                if !binding.ty.is_numeric() {
                                    self.diags.push(
                                        paradigm_error(
                                            ERR_E_TYP_SLOT_NON_NUMERIC,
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
                                } else if val_ty != TypeSig::Never
                                    && !val_ty.compatible_with(&binding.ty)
                                {
                                    self.diags.push(
                                        paradigm_error(
                                            ERR_E_TYP_SLOT_OP_MISMATCH,
                                            span.clone(),
                                            format!(
                                                "slot `{target}` (`{}`) cannot apply `{}` with `{val_ty}`",
                                                binding.ty,
                                                op.symbol()
                                            ),
                                        )
                                        .with_symbol(target.clone())
                                        .with_expected_actual(
                                            binding.ty.to_string(),
                                            val_ty.to_string(),
                                        ),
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
                            ERR_E_TYP_COND_NOT_BOOL,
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
        if init_ty != TypeSig::Never && !init_ty.compatible_with(&decl.ty) {
            self.diags.push(
                paradigm_error(
                    ERR_E_TYP_SLOT_INIT_MISMATCH,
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
                            ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP,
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
                            ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT,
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
                            ERR_E_TYP_UNKNOWN_METHOD,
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
                            ERR_E_TYP_ARG_ARITY,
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
                        if *got != TypeSig::Never && !got.compatible_with(exp) {
                            self.diags.push(
                                paradigm_error(
                                    ERR_E_TYP_ARG_MISMATCH,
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
                            ERR_E_TYP_COND_NOT_BOOL,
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
                                        ERR_E_TYP_WHEN_BRANCH_MISMATCH,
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
                            ERR_E_TYP_REDUNDANT_ARM,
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
                            ERR_E_TYP_NON_EXHAUSTIVE,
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
                                    ERR_E_TYP_GUARD_NOT_BOOL,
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
                                        ERR_E_TYP_MATCH_ARM_MISMATCH,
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
                            ERR_E_TYP_AMBIGUOUS_DOT_VARIANT,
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
                        ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT,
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
                                    ERR_E_TYP_OR_PAT_BINDING_MISMATCH,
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
