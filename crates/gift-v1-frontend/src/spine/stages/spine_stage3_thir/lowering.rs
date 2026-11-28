//! @spec(SPEC-M4)
//! Function body lowering and bidirectional Hindley-Milner / effect-row checking,
//! with inferred parameter/field type resolution (`"_"` / `"Inferred"`) and
//! implicit `Outcome` lifting for `check ... else .Variant(...)`.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use super::diagnostics::{
    ERR_E_COH_UNKNOWN_METHOD,
    ERR_E_COH_UNKNOWN_PROTOCOL,
    ERR_E_EFF_CONTAINMENT,
    ERR_E_EFF_PURE_VIOLATION,
    ERR_E_LIT_DECIMAL_INVALID,
    ERR_E_LIT_DECIMAL_SCALE_MISMATCH,
    ERR_E_LIT_DURATION_INVALID,
    ERR_E_LIT_UNIT_MISMATCH,
    ERR_E_NAM_DUPLICATE,
    ERR_E_NAM_UNDEFINED,
    ERR_E_PAT_NONEXHAUSTIVE,
    ERR_E_TYP_ARITY_MISMATCH,
    ERR_E_TYP_MISMATCH,
    ERR_E_TYP_UNKNOWN_FIELD,
    ERR_E_TYP_UNKNOWN_VARIANT,
    ERR_E_VER_DIV_ZERO,
};
use crate::diagnostic_catalog_ssot::{
    ERR_E_TYP_MISSING_FIELD,
    ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT,
};

// ============================================================================
// Bidirectional Inference Helpers & Per-Function Scope
// ============================================================================

/// Replaces every omitted / inferred placeholder (`"_"` or `"Inferred"`) inside
/// `ty` with a fresh Hindley-Milner type variable registered in both `engine`
/// and the `O(n alpha(n))` [`UnionFindUnifier`].
fn freshen_inferred_ty(
    engine: &mut TypeInferEngine,
    unifier: &mut UnionFindUnifier,
    ty: &Ty,
) -> Ty {
    match ty {
        Ty::Named(name, args) if args.is_empty() && is_inferred_type_name(name) => {
            let id = engine.fresh_var_id();
            unifier.ensure_var(id);
            Ty::Var(id)
        }
        Ty::Named(name, args) => Ty::Named(
            name.clone(),
            args.iter()
                .map(|a| freshen_inferred_ty(engine, unifier, a))
                .collect(),
        ),
        Ty::Fn {
            params,
            ret,
            effects,
        } => Ty::Fn {
            params: params
                .iter()
                .map(|p| freshen_inferred_ty(engine, unifier, p))
                .collect(),
            ret: Box::new(freshen_inferred_ty(engine, unifier, ret)),
            effects: effects.clone(),
        },
        Ty::Tuple(elems) => Ty::Tuple(
            elems
                .iter()
                .map(|e| freshen_inferred_ty(engine, unifier, e))
                .collect(),
        ),
        Ty::Int | Ty::Bool | Ty::Str | Ty::Decimal(_) | Ty::Unit | Ty::Var(_) => ty.clone(),
    }
}

fn is_outcome_ty(ty: &Ty) -> bool {
    matches!(ty, Ty::Named(name, args) if name == "Outcome" && !args.is_empty())
}

fn is_total_f64_ty(ty: &Ty) -> bool {
    matches!(ty, Ty::Named(name, args) if name == "TotalF64" && args.is_empty())
}

fn total_f64_ty() -> Ty {
    Ty::Named("TotalF64".to_string(), Vec::new())
}

/// Returns `true` strictly for syntactic decimal literals (or negated decimal literals)
/// eligible for compile-time bidirectional narrowing to `TotalF64`.
///
/// Runtime `Decimal` variables, calls, and field accesses always return `false` so
/// narrowing never causes silent runtime precision loss.
fn is_narrowable_dec_literal(expr: &Expr) -> bool {
    match expr {
        Expr::DecimalLit { .. } => true,
        Expr::UnaryNeg(inner) => matches!(inner.as_ref(), Expr::DecimalLit { .. }),
        _ => false,
    }
}

struct InferenceScope {
    /// Active expected return type for the current function (with any `"_"` /
    /// `"Inferred"` placeholders freshened to HM type variables).
    active_expected_ret: Ty,
    /// True when the current function contains `check ... else .Variant(...)`
    /// or `Outcome::Fail` early returns, enabling implicit `Outcome` lifting.
    has_implicit_outcome: bool,
    /// Shared HM type variables (or constraint-solved concrete types) for record
    /// fields declared with omitted/inferred types (`"_"` / `"Inferred"`),
    /// keyed by `(record_name, field_name)`.
    inferred_field_tys: BTreeMap<(String, String), Ty>,
    /// Cached inferred polymorphic schemes for functions in `fn_table` whose
    /// signatures contain omitted/inferred parameter or return types.
    inferred_fn_schemes: BTreeMap<String, TypeScheme>,
    /// Cycle guard while harvesting constraints from mutually recursive callees.
    visiting_fns: BTreeSet<String>,
}

// ============================================================================
// Function Body Lowering & Bidirectional HM / Effect Row Context
// ============================================================================

pub(super) struct FnLowerCtx<'a> {
    pub(super) engine: &'a mut TypeInferEngine,
    pub(super) unifier: &'a mut UnionFindUnifier,
    pub(super) record_table: &'a BTreeMap<String, &'a RecordDecl>,
    pub(super) enum_table: &'a BTreeMap<String, &'a EnumDecl>,
    pub(super) effect_table: &'a BTreeMap<String, &'a EffectDecl>,
    pub(super) fn_table: &'a BTreeMap<String, &'a FnDecl>,
    pub(super) effect_call_graph: &'a BTreeMap<String, Vec<EffectEdge>>,
    pub(super) current_fn: &'a FnDecl,
    pub(super) current_fn_tps: &'a BTreeSet<String>,
    pub(super) declared_row: &'a EffectRow,
    pub(super) expected_ret: &'a Ty,
    pub(super) strict_protocol_coherence: bool,
    pub(super) checked_expr_count: usize,
    pub(super) generic_instantiations: &'a mut Vec<(String, Vec<String>, Span)>,
    pub(super) diags: &'a mut Vec<ThirDiagnostic>,
}

impl<'a> FnLowerCtx<'a> {
    /// Unifies two types in the `O(n alpha(n))` Union-Find unifier (with path
    /// compression, union by rank, and occurs-check) and mirrors the binding into
    /// `self.engine` for downstream type-scheme instantiation.
    fn unify_with_uf(&mut self, expected: &Ty, found: &Ty) -> Result<(), TypeError> {
        let lhs = self.unifier.resolve(&self.engine.apply(expected));
        let rhs = self.unifier.resolve(&self.engine.apply(found));
        self.unifier.unify(&lhs, &rhs)?;
        let _ = self.engine.unify(&lhs, &rhs);
        Ok(())
    }

    /// Resolves `ty` transitively through both the Union-Find forest and `self.engine`.
    fn resolve_with_uf(&mut self, ty: &Ty) -> Ty {
        let eng = self.engine.apply(ty);
        self.unifier.resolve(&eng)
    }

    pub(super) fn check_block(&mut self, parent_env: &TypeEnv, block: &Block) -> Option<Ty> {
        let active_expected_ret = freshen_inferred_ty(self.engine, self.unifier, self.expected_ret);
        let has_implicit_outcome = block_has_implicit_outcome_check(block);

        let mut scope = InferenceScope {
            active_expected_ret,
            has_implicit_outcome,
            inferred_field_tys: BTreeMap::new(),
            inferred_fn_schemes: BTreeMap::new(),
            visiting_fns: BTreeSet::new(),
        };

        // Seed omitted/inferred record field types from expression & invariant
        // constraints across module functions (O(fields) no-op when all fields
        // are explicitly typed).
        self.seed_inferred_record_fields(&mut scope);

        // Freshen omitted/inferred parameter types (`"_"` / `"Inferred"`) on the
        // current function so bidirectional unification resolves them from body
        // expressions and guards.
        let mut fn_env = parent_env.clone();
        let empty_tps = BTreeMap::new();
        for param in &self.current_fn.params {
            let raw_ty = lower_ast_type(&param.ty, &empty_tps);
            if ty_contains_inferred(&raw_ty) {
                let fresh_ty = freshen_inferred_ty(self.engine, self.unifier, &raw_ty);
                fn_env.insert_mono(param.name.clone(), fresh_ty);
            }
        }

        let tail_ty = self.check_block_inner(&fn_env, block, &mut scope);
        let ends_with_return = matches!(block.stmts.last(), Some(Stmt::Return { .. }));

        if ty_contains_inferred(self.expected_ret) {
            if let Some(ref actual_ty) = tail_ty {
                let _ = self.unify_with_expected_return(&scope, actual_ty, block.span, true);
            } else if !ends_with_return {
                let _ = self.unify_with_expected_return(&scope, &Ty::Unit, block.span, true);
            }
            return Some(self.resolve_with_uf(&scope.active_expected_ret));
        }

        if scope.has_implicit_outcome {
            return match tail_ty {
                Some(actual_ty) => {
                    let resolved_actual = self.engine.apply(&actual_ty);
                    if is_outcome_ty(self.expected_ret) || is_outcome_ty(&resolved_actual) {
                        let lifted = self.unify_with_expected_return(
                            &scope,
                            &resolved_actual,
                            block.span,
                            true,
                        );
                        Some(lifted)
                    } else {
                        Some(resolved_actual)
                    }
                }
                None => {
                    if !ends_with_return && is_outcome_ty(self.expected_ret) {
                        let lifted =
                            self.unify_with_expected_return(&scope, &Ty::Unit, block.span, true);
                        Some(lifted)
                    } else {
                        None
                    }
                }
            };
        }

        tail_ty.map(|t| self.engine.apply(&t))
    }

    // ========================================================================
    // Constraint Harvesting for Omitted/Inferred Field & Function Types
    // ========================================================================

    fn seed_inferred_record_fields(&mut self, scope: &mut InferenceScope) {
        let record_table = self.record_table;
        let fn_table = self.fn_table;
        let empty_tps = BTreeMap::new();

        for rec in record_table.values() {
            for field in &rec.fields {
                let raw = lower_ast_type(&field.ty, &empty_tps);
                if ty_contains_inferred(&raw) {
                    let fresh = freshen_inferred_ty(self.engine, self.unifier, &raw);
                    scope
                        .inferred_field_tys
                        .insert((rec.name.clone(), field.name.clone()), fresh);
                }
            }
        }

        if scope.inferred_field_tys.is_empty() {
            return;
        }

        for func in fn_table.values() {
            let mut local_env: BTreeMap<String, Ty> = BTreeMap::new();
            for param in &func.params {
                let raw = lower_ast_type(&param.ty, &empty_tps);
                let ty = freshen_inferred_ty(self.engine, self.unifier, &raw);
                local_env.insert(param.name.clone(), ty);
            }
            let fn_ret = freshen_inferred_ty(
                self.engine,
                self.unifier,
                &lower_ast_type(&func.ret_ty, &empty_tps),
            );
            let fn_has_outcome = block_has_implicit_outcome_check(&func.body);
            let _ = self.harvest_block_constraints(
                &func.body,
                &mut local_env,
                &fn_ret,
                fn_has_outcome,
                scope,
            );
        }

        for ty in scope.inferred_field_tys.values_mut() {
            let eng = self.engine.apply(ty);
            *ty = self.unifier.resolve(&eng);
        }
    }

    fn resolve_inferred_fn_scheme(
        &mut self,
        callee_name: &str,
        scope: &mut InferenceScope,
    ) -> Option<TypeScheme> {
        if let Some(cached) = scope.inferred_fn_schemes.get(callee_name) {
            return Some(cached.clone());
        }
        let callee_decl = *self.fn_table.get(callee_name)?;
        if !scope.visiting_fns.insert(callee_name.to_string()) {
            return None;
        }

        let empty_tps = BTreeMap::new();
        let mut local_env: BTreeMap<String, Ty> = BTreeMap::new();
        let mut param_tys: Vec<Ty> = Vec::with_capacity(callee_decl.params.len());
        for param in &callee_decl.params {
            let raw = lower_ast_type(&param.ty, &empty_tps);
            let ty = freshen_inferred_ty(self.engine, self.unifier, &raw);
            local_env.insert(param.name.clone(), ty.clone());
            param_tys.push(ty);
        }

        let ret_ty = freshen_inferred_ty(
            self.engine,
            self.unifier,
            &lower_ast_type(&callee_decl.ret_ty, &empty_tps),
        );
        let has_outcome = block_has_implicit_outcome_check(&callee_decl.body);
        if let Some(tail_ty) = self.harvest_block_constraints(
            &callee_decl.body,
            &mut local_env,
            &ret_ty,
            has_outcome,
            scope,
        ) {
            self.harvest_unify_return(&ret_ty, &tail_ty, has_outcome);
        }

        let resolved_params: Vec<Ty> = param_tys.iter().map(|t| self.resolve_with_uf(t)).collect();
        let resolved_ret = self.resolve_with_uf(&ret_ty);
        let fn_ty = Ty::Fn {
            params: resolved_params,
            ret: Box::new(resolved_ret),
            effects: callee_decl.effects.clone(),
        };
        let quantified: Vec<u32> = fn_ty.free_vars().into_iter().collect();
        let scheme = if quantified.is_empty() {
            TypeScheme::mono(fn_ty)
        } else {
            TypeScheme::poly(quantified, fn_ty)
        };

        scope.visiting_fns.remove(callee_name);
        scope
            .inferred_fn_schemes
            .insert(callee_name.to_string(), scheme.clone());
        Some(scheme)
    }

    fn harvest_unify_return(&mut self, expected_ret: &Ty, actual_ty: &Ty, has_outcome: bool) {
        let exp = self.resolve_with_uf(expected_ret);
        let act = self.resolve_with_uf(actual_ty);
        match (&exp, &act) {
            (Ty::Named(en, eargs), Ty::Named(an, aargs)) if en == "Outcome" && an == "Outcome" => {
                if eargs.len() == aargs.len() {
                    let _ = self.unify_with_uf(&exp, &act);
                } else if let (Some(e_ok), Some(a_ok)) = (eargs.first(), aargs.first()) {
                    let _ = self.unify_with_uf(e_ok, a_ok);
                }
            }
            (Ty::Named(en, eargs), _) if en == "Outcome" && has_outcome => {
                if let Some(e_ok) = eargs.first() {
                    let _ = self.unify_with_uf(e_ok, &act);
                }
            }
            (_, Ty::Named(an, aargs)) if an == "Outcome" && has_outcome => {
                if let Some(a_ok) = aargs.first() {
                    let _ = self.unify_with_uf(&exp, a_ok);
                }
            }
            _ => {
                let _ = self.unify_with_uf(&exp, &act);
            }
        }
    }

    fn harvest_block_constraints(
        &mut self,
        block: &Block,
        local_env: &mut BTreeMap<String, Ty>,
        expected_ret: &Ty,
        has_outcome: bool,
        scope: &mut InferenceScope,
    ) -> Option<Ty> {
        let empty_tps = BTreeMap::new();
        for stmt in &block.stmts {
            match stmt {
                Stmt::Let {
                    name, ty, value, ..
                }
                | Stmt::Var {
                    name, ty, value, ..
                } => {
                    let bound = match ty {
                        Some(ann) => {
                            let expected = freshen_inferred_ty(
                                self.engine,
                                self.unifier,
                                &lower_ast_type(ann, &empty_tps),
                            );
                            let resolved_exp = self.resolve_with_uf(&expected);
                            let val_ty = if is_total_f64_ty(&resolved_exp)
                                && is_narrowable_dec_literal(value)
                            {
                                total_f64_ty()
                            } else {
                                self.harvest_expr_constraints(
                                    value,
                                    local_env,
                                    expected_ret,
                                    has_outcome,
                                    scope,
                                )
                            };
                            let _ = self.engine.unify(&expected, &val_ty);
                            self.engine.apply(&expected)
                        }
                        None => {
                            let val_ty = self.harvest_expr_constraints(
                                value,
                                local_env,
                                expected_ret,
                                has_outcome,
                                scope,
                            );
                            self.engine.apply(&val_ty)
                        }
                    };
                    local_env.insert(name.clone(), bound);
                }
                Stmt::Assign { name, value, .. } => {
                    let val_ty = self.harvest_expr_constraints(
                        value,
                        local_env,
                        expected_ret,
                        has_outcome,
                        scope,
                    );
                    if let Some(target_ty) = local_env.get(name).cloned() {
                        let _ = self.engine.unify(&target_ty, &val_ty);
                    }
                }
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    let s_ty = self.harvest_expr_constraints(
                        start,
                        local_env,
                        expected_ret,
                        has_outcome,
                        scope,
                    );
                    let _ = self.engine.unify(&Ty::Int, &s_ty);
                    let e_ty = self.harvest_expr_constraints(
                        end,
                        local_env,
                        expected_ret,
                        has_outcome,
                        scope,
                    );
                    let _ = self.engine.unify(&Ty::Int, &e_ty);
                    let mut loop_env = local_env.clone();
                    loop_env.insert(var.clone(), Ty::Int);
                    let _ = self.harvest_block_constraints(
                        body,
                        &mut loop_env,
                        expected_ret,
                        has_outcome,
                        scope,
                    );
                }
                Stmt::Return { value, .. } => {
                    let ret_val_ty = self.harvest_expr_constraints(
                        value,
                        local_env,
                        expected_ret,
                        has_outcome,
                        scope,
                    );
                    self.harvest_unify_return(expected_ret, &ret_val_ty, has_outcome);
                }
                Stmt::Expr { expr, .. } => {
                    let _ = self.harvest_expr_constraints(
                        expr,
                        local_env,
                        expected_ret,
                        has_outcome,
                        scope,
                    );
                }
            }
        }
        block.tail.as_ref().map(|tail| {
            self.harvest_expr_constraints(tail, local_env, expected_ret, has_outcome, scope)
        })
    }

    fn harvest_expr_constraints(
        &mut self,
        expr: &Expr,
        local_env: &BTreeMap<String, Ty>,
        expected_ret: &Ty,
        has_outcome: bool,
        scope: &mut InferenceScope,
    ) -> Ty {
        let empty_tps = BTreeMap::new();
        match expr {
            Expr::IntLit(_) | Expr::DecimalLit { .. } | Expr::DurationLit { .. } => Ty::Int,
            Expr::BoolLit(_) => Ty::Bool,
            Expr::StrLit(_) => Ty::Str,
            Expr::Var(name) => local_env
                .get(name)
                .map(|t| self.engine.apply(t))
                .unwrap_or_else(|| self.engine.fresh_var()),
            Expr::UnaryNeg(inner) => {
                let t = self.harvest_expr_constraints(
                    inner,
                    local_env,
                    expected_ret,
                    has_outcome,
                    scope,
                );
                let resolved = self.resolve_with_uf(&t);
                if is_total_f64_ty(&resolved) {
                    total_f64_ty()
                } else {
                    let _ = self.engine.unify(&Ty::Int, &t);
                    Ty::Int
                }
            }
            Expr::UnaryNot(inner) => {
                let t = self.harvest_expr_constraints(
                    inner,
                    local_env,
                    expected_ret,
                    has_outcome,
                    scope,
                );
                let _ = self.engine.unify(&Ty::Bool, &t);
                Ty::Bool
            }
            Expr::BinOp { op, lhs, rhs } => {
                let (lt, rt) = if is_narrowable_dec_literal(lhs) && !is_narrowable_dec_literal(rhs)
                {
                    let rt = self.harvest_expr_constraints(
                        rhs,
                        local_env,
                        expected_ret,
                        has_outcome,
                        scope,
                    );
                    let rt_res = self.resolve_with_uf(&rt);
                    let lt = if is_total_f64_ty(&rt_res) {
                        total_f64_ty()
                    } else {
                        self.harvest_expr_constraints(
                            lhs,
                            local_env,
                            expected_ret,
                            has_outcome,
                            scope,
                        )
                    };
                    (lt, rt)
                } else {
                    let lt = self.harvest_expr_constraints(
                        lhs,
                        local_env,
                        expected_ret,
                        has_outcome,
                        scope,
                    );
                    let lt_res = self.resolve_with_uf(&lt);
                    let rt = if is_total_f64_ty(&lt_res) && is_narrowable_dec_literal(rhs) {
                        total_f64_ty()
                    } else {
                        self.harvest_expr_constraints(
                            rhs,
                            local_env,
                            expected_ret,
                            has_outcome,
                            scope,
                        )
                    };
                    (lt, rt)
                };
                let either_tf64 = is_total_f64_ty(&self.resolve_with_uf(&lt))
                    || is_total_f64_ty(&self.resolve_with_uf(&rt));
                match op {
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul
                    | BinOp::CheckedDiv
                    | BinOp::CheckedMod => {
                        if either_tf64 {
                            let tf64 = total_f64_ty();
                            let _ = self.engine.unify(&tf64, &lt);
                            let _ = self.engine.unify(&tf64, &rt);
                            tf64
                        } else {
                            let _ = self.engine.unify(&Ty::Int, &lt);
                            let _ = self.engine.unify(&Ty::Int, &rt);
                            Ty::Int
                        }
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if either_tf64 {
                            let tf64 = total_f64_ty();
                            let _ = self.engine.unify(&tf64, &lt);
                            let _ = self.engine.unify(&tf64, &rt);
                        } else {
                            let _ = self.engine.unify(&Ty::Int, &lt);
                            let _ = self.engine.unify(&Ty::Int, &rt);
                        }
                        Ty::Bool
                    }
                    BinOp::And | BinOp::Or => {
                        let _ = self.engine.unify(&Ty::Bool, &lt);
                        let _ = self.engine.unify(&Ty::Bool, &rt);
                        Ty::Bool
                    }
                    BinOp::Eq | BinOp::Ne => {
                        let _ = self.engine.unify(&lt, &rt);
                        Ty::Bool
                    }
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let ct = self.harvest_expr_constraints(
                    cond,
                    local_env,
                    expected_ret,
                    has_outcome,
                    scope,
                );
                let _ = self.engine.unify(&Ty::Bool, &ct);
                let tt = self.harvest_expr_constraints(
                    then_expr,
                    local_env,
                    expected_ret,
                    has_outcome,
                    scope,
                );
                let et = self.harvest_expr_constraints(
                    else_expr,
                    local_env,
                    expected_ret,
                    has_outcome,
                    scope,
                );
                let _ = self.engine.unify(&tt, &et);
                self.engine.apply(&tt)
            }
            Expr::Call { name, args } => {
                let arg_tys: Vec<Ty> = args
                    .iter()
                    .map(|a| {
                        self.harvest_expr_constraints(
                            a,
                            local_env,
                            expected_ret,
                            has_outcome,
                            scope,
                        )
                    })
                    .collect();
                if is_outcome_ctor_name(name) {
                    return if name == "Outcome::Ok" {
                        let ok_ty = arg_tys.first().cloned().unwrap_or(Ty::Unit);
                        Ty::Named("Outcome".to_string(), vec![ok_ty, self.engine.fresh_var()])
                    } else {
                        let err_ty = arg_tys.first().cloned().unwrap_or(Ty::Unit);
                        Ty::Named("Outcome".to_string(), vec![self.engine.fresh_var(), err_ty])
                    };
                }
                if is_dot_variant_ctor_name(name) {
                    let variant_name = name.trim_start_matches('.');
                    return self.resolve_dot_variant_ty(variant_name, scope);
                }
                if let Some(&callee) = self.fn_table.get(name) {
                    for (param, arg_ty) in callee.params.iter().zip(arg_tys.iter()) {
                        let p_raw = lower_ast_type(&param.ty, &empty_tps);
                        if !ty_contains_inferred(&p_raw) {
                            let _ = self.engine.unify(&p_raw, arg_ty);
                        }
                    }
                    let r_raw = lower_ast_type(&callee.ret_ty, &empty_tps);
                    return freshen_inferred_ty(self.engine, self.unifier, &r_raw);
                }
                self.engine.fresh_var()
            }
            Expr::Perform {
                effect_name,
                op,
                args,
            } => {
                let arg_tys: Vec<Ty> = args
                    .iter()
                    .map(|a| {
                        self.harvest_expr_constraints(
                            a,
                            local_env,
                            expected_ret,
                            has_outcome,
                            scope,
                        )
                    })
                    .collect();
                if let Some(&eff) = self.effect_table.get(effect_name)
                    && let Some(op_decl) = eff.ops.iter().find(|o| o.name == *op)
                {
                    for (param, arg_ty) in op_decl.params.iter().zip(arg_tys.iter()) {
                        let p_ty = freshen_inferred_ty(
                            self.engine,
                            self.unifier,
                            &lower_ast_type(&param.ty, &empty_tps),
                        );
                        let _ = self.engine.unify(&p_ty, arg_ty);
                    }
                    return freshen_inferred_ty(
                        self.engine,
                        self.unifier,
                        &lower_ast_type(&op_decl.ret_ty, &empty_tps),
                    );
                }
                Ty::Int
            }
            Expr::RecordLit { type_name, fields } => {
                for (fname, fexpr) in fields {
                    let fty = self.harvest_expr_constraints(
                        fexpr,
                        local_env,
                        expected_ret,
                        has_outcome,
                        scope,
                    );
                    if let Some(field_var) = scope
                        .inferred_field_tys
                        .get(&(type_name.clone(), fname.clone()))
                        .cloned()
                    {
                        let _ = self.engine.unify(&field_var, &fty);
                    } else if let Some(&rec_decl) = self.record_table.get(type_name)
                        && let Some(decl_field) = rec_decl.fields.iter().find(|f| f.name == *fname)
                    {
                        let expected_ty = lower_ast_type(&decl_field.ty, &empty_tps);
                        if !ty_contains_inferred(&expected_ty) {
                            let _ = self.engine.unify(&expected_ty, &fty);
                        }
                    }
                }
                Ty::Named(type_name.clone(), Vec::new())
            }
            Expr::FieldAccess { target, field } => {
                let t_ty = self.harvest_expr_constraints(
                    target,
                    local_env,
                    expected_ret,
                    has_outcome,
                    scope,
                );
                let resolved = self.engine.apply(&t_ty);
                match resolved {
                    Ty::Named(ref rec_name, _) => {
                        if let Some(&rec_decl) = self.record_table.get(rec_name)
                            && let Some(decl_field) =
                                rec_decl.fields.iter().find(|f| f.name == *field)
                        {
                            return self.resolve_record_field_ty(
                                rec_name,
                                field,
                                &decl_field.ty,
                                scope,
                            );
                        }
                        self.engine.fresh_var()
                    }
                    Ty::Var(_) => {
                        let matching: Vec<&RecordDecl> = self
                            .record_table
                            .values()
                            .copied()
                            .filter(|rec| rec.fields.iter().any(|f| f.name == *field))
                            .collect();
                        if let [rec_decl] = matching.as_slice() {
                            let _ = self
                                .engine
                                .unify(&resolved, &Ty::Named(rec_decl.name.clone(), Vec::new()));
                            if let Some(decl_field) =
                                rec_decl.fields.iter().find(|f| f.name == *field)
                            {
                                return self.resolve_record_field_ty(
                                    &rec_decl.name,
                                    field,
                                    &decl_field.ty,
                                    scope,
                                );
                            }
                        }
                        self.engine.fresh_var()
                    }
                    _ => self.engine.fresh_var(),
                }
            }
            Expr::EnumVariant { enum_name, variant } => {
                if enum_name == "_" {
                    self.resolve_dot_variant_ty(variant, scope)
                } else {
                    Ty::Named(enum_name.clone(), Vec::new())
                }
            }
            Expr::Match { scrutinee, arms } => {
                let s_ty = self.harvest_expr_constraints(
                    scrutinee,
                    local_env,
                    expected_ret,
                    has_outcome,
                    scope,
                );
                let resolved_s = self.engine.apply(&s_ty);
                if matches!(resolved_s, Ty::Var(_))
                    && let Some(decl) = self.infer_enum_from_match_arms(arms)
                {
                    let _ = self
                        .engine
                        .unify(&resolved_s, &Ty::Named(decl.name.clone(), Vec::new()));
                }
                let mut res_ty: Option<Ty> = None;
                for arm in arms {
                    let arm_ty = self.harvest_expr_constraints(
                        &arm.body,
                        local_env,
                        expected_ret,
                        has_outcome,
                        scope,
                    );
                    match &res_ty {
                        Some(prev) => {
                            let _ = self.engine.unify(prev, &arm_ty);
                        }
                        None => res_ty = Some(arm_ty),
                    }
                }
                res_ty
                    .map(|t| self.engine.apply(&t))
                    .unwrap_or_else(|| self.engine.fresh_var())
            }
            Expr::Block(block) => {
                let mut child_env = local_env.clone();
                let res = self.harvest_block_constraints(
                    block,
                    &mut child_env,
                    expected_ret,
                    has_outcome,
                    scope,
                );
                match res {
                    Some(t) => t,
                    None if matches!(block.stmts.last(), Some(Stmt::Return { .. })) => {
                        self.engine.fresh_var()
                    }
                    None => Ty::Unit,
                }
            }
        }
    }

    fn resolve_record_field_ty(
        &mut self,
        rec_name: &str,
        field_name: &str,
        decl_ty: &Type,
        scope: &mut InferenceScope,
    ) -> Ty {
        let empty_tps = BTreeMap::new();
        let raw = lower_ast_type(decl_ty, &empty_tps);
        if ty_contains_inferred(&raw) {
            let key = (rec_name.to_string(), field_name.to_string());
            if let Some(existing) = scope.inferred_field_tys.get(&key) {
                self.engine.apply(existing)
            } else {
                let fresh = freshen_inferred_ty(self.engine, self.unifier, &raw);
                scope.inferred_field_tys.insert(key, fresh.clone());
                fresh
            }
        } else {
            raw
        }
    }

    fn resolve_dot_variant_ty(&mut self, variant_name: &str, scope: &InferenceScope) -> Ty {
        let resolved_ret = self.engine.apply(&scope.active_expected_ret);
        if let Ty::Named(ref name, ref args) = resolved_ret {
            if name == "Outcome"
                && let Some(Ty::Named(err_enum, _)) = args.get(1)
                && let Some(&decl) = self.enum_table.get(err_enum)
                && decl.variants.iter().any(|v| v == variant_name)
            {
                return Ty::Named(decl.name.clone(), Vec::new());
            }
            if let Some(&decl) = self.enum_table.get(name)
                && decl.variants.iter().any(|v| v == variant_name)
            {
                return Ty::Named(decl.name.clone(), Vec::new());
            }
        }

        let matching: Vec<&EnumDecl> = self
            .enum_table
            .values()
            .copied()
            .filter(|decl| decl.variants.iter().any(|v| v == variant_name))
            .collect();
        if let [decl] = matching.as_slice() {
            Ty::Named(decl.name.clone(), Vec::new())
        } else {
            self.engine.fresh_var()
        }
    }

    fn infer_enum_from_match_arms(&self, arms: &[crate::MatchArm]) -> Option<&'a EnumDecl> {
        for arm in arms {
            if arm.enum_name != "_"
                && let Some(&decl) = self.enum_table.get(&arm.enum_name)
            {
                return Some(decl);
            }
        }
        let variant_names: Vec<&str> = arms
            .iter()
            .map(|a| a.variant.trim_start_matches('.'))
            .filter(|v| !v.is_empty() && *v != "_")
            .collect();
        if variant_names.is_empty() {
            return None;
        }
        let matching: Vec<&EnumDecl> = self
            .enum_table
            .values()
            .copied()
            .filter(|decl| {
                variant_names
                    .iter()
                    .all(|vn| decl.variants.iter().any(|dv| dv == vn))
            })
            .collect();
        if let [decl] = matching.as_slice() {
            Some(decl)
        } else {
            None
        }
    }

    fn unify_with_expected_return(
        &mut self,
        scope: &InferenceScope,
        actual_ty: &Ty,
        span: Span,
        emit_mismatch_diag: bool,
    ) -> Ty {
        let expected = self.resolve_with_uf(&scope.active_expected_ret);
        let actual = self.resolve_with_uf(actual_ty);

        match (&expected, &actual) {
            (Ty::Named(en, eargs), Ty::Named(an, aargs)) if en == "Outcome" && an == "Outcome" => {
                let unify_res = if eargs.len() == aargs.len() {
                    self.unify_with_uf(&expected, &actual)
                } else if let (Some(e_ok), Some(a_ok)) = (eargs.first(), aargs.first()) {
                    self.engine.unify(e_ok, a_ok)
                } else {
                    self.engine.unify(&expected, &actual)
                };
                if let Err(err) = unify_res
                    && emit_mismatch_diag
                {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!("return expression has type `{actual}`, expected `{expected}`"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("declared return type: {expected}"),
                            format!("return expression inferred as `{actual}`"),
                        ],
                    ));
                }
                self.engine.apply(&expected)
            }
            (Ty::Named(en, eargs), _)
                if en == "Outcome" && scope.has_implicit_outcome && !eargs.is_empty() =>
            {
                if let Some(e_ok) = eargs.first()
                    && let Err(err) = self.engine.unify(e_ok, &actual)
                    && emit_mismatch_diag
                {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!(
                            "return expression has type `{actual}`, expected `Outcome` success payload `{e_ok}`"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("declared return type: {expected}"),
                            format!("implicit `Outcome::Ok` lifting expects `{e_ok}`"),
                            format!("expression inferred as `{actual}`"),
                        ],
                    ));
                }
                self.engine.apply(&expected)
            }
            (_, Ty::Named(an, aargs))
                if an == "Outcome" && scope.has_implicit_outcome && !aargs.is_empty() =>
            {
                if let Some(a_ok) = aargs.first()
                    && let Err(err) = self.engine.unify(&expected, a_ok)
                    && emit_mismatch_diag
                {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!(
                            "`Outcome` success payload `{a_ok}` does not match declared return type `{expected}`"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("declared return type: {expected}"),
                            format!("implicit `Outcome` return inferred as `{actual}`"),
                        ],
                    ));
                }
                self.engine.apply(&expected)
            }
            _ => {
                if emit_mismatch_diag && let Err(err) = self.engine.unify(&expected, &actual) {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!("return expression has type `{actual}`, expected `{expected}`"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("declared return type: {expected}"),
                            format!("return expression inferred as `{actual}`"),
                        ],
                    ));
                }
                self.engine.apply(&actual)
            }
        }
    }

    // ========================================================================
    // Block & Statement Checking
    // ========================================================================

    fn check_block_inner(
        &mut self,
        parent_env: &TypeEnv,
        block: &Block,
        scope: &mut InferenceScope,
    ) -> Option<Ty> {
        let mut env = parent_env.clone();
        let rigid_tps = BTreeMap::new();

        for stmt in &block.stmts {
            match stmt {
                Stmt::Let {
                    name,
                    ty,
                    value,
                    span,
                } => {
                    let bound_ty = match ty {
                        Some(ann) => {
                            validate_ast_type(
                                ann,
                                *span,
                                &format!("let binding `{name}` in `{}`", self.current_fn.name),
                                self.record_table,
                                self.enum_table,
                                self.current_fn_tps,
                                self.diags,
                            );
                            let expected = freshen_inferred_ty(
                                self.engine,
                                self.unifier,
                                &lower_ast_type(ann, &rigid_tps),
                            );
                            let val_ty = self.check_expr_with_expected(
                                &env,
                                value,
                                Some(&expected),
                                *span,
                                scope,
                            );
                            if let Err(err) = self.engine.unify(&expected, &val_ty) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    *span,
                                    format!(
                                        "let binding `{name}` annotated as `{expected}` but initialized with `{val_ty}`"
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("let `{name}: {expected}`"),
                                        format!("initializer inferred as `{val_ty}`"),
                                    ],
                                ));
                            }
                            self.engine.apply(&expected)
                        }
                        None => {
                            let val_ty = self.infer_expr(&env, value, *span, scope);
                            self.engine.apply(&val_ty)
                        }
                    };
                    let scheme = self.engine.generalize(&env, &bound_ty);
                    env.insert(name.clone(), scheme);
                }
                Stmt::Var {
                    name,
                    ty,
                    value,
                    span,
                } => {
                    let bound_ty = match ty {
                        Some(ann) => {
                            validate_ast_type(
                                ann,
                                *span,
                                &format!("var binding `{name}` in `{}`", self.current_fn.name),
                                self.record_table,
                                self.enum_table,
                                self.current_fn_tps,
                                self.diags,
                            );
                            let expected = freshen_inferred_ty(
                                self.engine,
                                self.unifier,
                                &lower_ast_type(ann, &rigid_tps),
                            );
                            let val_ty = self.check_expr_with_expected(
                                &env,
                                value,
                                Some(&expected),
                                *span,
                                scope,
                            );
                            if let Err(err) = self.engine.unify(&expected, &val_ty) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    *span,
                                    format!(
                                        "var binding `{name}` annotated as `{expected}` but initialized with `{val_ty}`"
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("var `{name}: {expected}`"),
                                        format!("initializer inferred as `{val_ty}`"),
                                    ],
                                ));
                            }
                            self.engine.apply(&expected)
                        }
                        None => {
                            let val_ty = self.infer_expr(&env, value, *span, scope);
                            self.engine.apply(&val_ty)
                        }
                    };
                    env.insert_mono(name.clone(), bound_ty);
                }
                Stmt::Assign { name, value, span } => {
                    match env.get(name).cloned() {
                        Some(scheme) => {
                            let target_ty = self.engine.instantiate(&scheme);
                            let val_ty = self.check_expr_with_expected(
                                &env,
                                value,
                                Some(&target_ty),
                                *span,
                                scope,
                            );
                            if let Err(err) = self.engine.unify(&target_ty, &val_ty) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    *span,
                                    format!(
                                        "cannot assign `{val_ty}` to variable `{name}` of type `{target_ty}`"
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("assignment target `{name}` has type `{target_ty}`"),
                                        format!("rhs inferred as `{val_ty}`"),
                                    ],
                                ));
                            }
                        }
                        None => {
                            let _ = self.infer_expr(&env, value, *span, scope);
                            self.diags.push(ThirDiagnostic::new(
                                ERR_E_NAM_UNDEFINED,
                                *span,
                                format!("undefined variable `{name}` in assignment"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("lookup `{name}` in lexical TypeEnv failed"),
                                ],
                                format!(
                                    "Declare `var {name} = ...;` before assigning to `{name}`."
                                ),
                            ));
                        }
                    }
                }
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    span,
                } => {
                    let start_ty = self.infer_expr(&env, start, *span, scope);
                    if let Err(err) = self.engine.unify(&Ty::Int, &start_ty) {
                        self.diags.push(type_error_to_diag(
                            &err,
                            *span,
                            format!("`for` range start requires `Int`, found `{start_ty}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("for-loop `{var}` start bound inferred as `{start_ty}`"),
                            ],
                        ));
                    }
                    let end_ty = self.infer_expr(&env, end, *span, scope);
                    if let Err(err) = self.engine.unify(&Ty::Int, &end_ty) {
                        self.diags.push(type_error_to_diag(
                            &err,
                            *span,
                            format!("`for` range end requires `Int`, found `{end_ty}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("for-loop `{var}` end bound inferred as `{end_ty}`"),
                            ],
                        ));
                    }
                    let loop_env = env.extend(var.clone(), TypeScheme::mono(Ty::Int));
                    let _ = self.check_block_inner(&loop_env, body, scope);
                }
                Stmt::Return { value, span } => {
                    let expected_ret = scope.active_expected_ret.clone();
                    let ret_ty = self.check_expr_with_expected(
                        &env,
                        value,
                        Some(&expected_ret),
                        *span,
                        scope,
                    );
                    let _ = self.unify_with_expected_return(scope, &ret_ty, *span, true);
                }
                Stmt::Expr { expr, span } => {
                    let _ = self.infer_expr(&env, expr, *span, scope);
                }
            }
        }

        let expected_tail = scope.active_expected_ret.clone();
        block.tail.as_ref().map(|tail_expr| {
            self.check_expr_with_expected(&env, tail_expr, Some(&expected_tail), block.span, scope)
        })
    }

    fn verify_effect_containment(
        &mut self,
        required_effects: &BTreeSet<String>,
        trigger: EffectTrigger<'_>,
        span: Span,
    ) {
        if required_effects.is_empty() {
            return;
        }
        // Check `required_effects ⊆ declared_row` via Rémy row unification with an
        // open slack tail variable on the required row.
        let required_open = EffectRow::open(required_effects.iter().cloned(), "_slack");
        if let Err(row_err) = unify_effect_rows(self.declared_row, &required_open) {
            let missing_effects: BTreeSet<String> = required_effects
                .iter()
                .filter(|eff| !self.declared_row.contains(eff))
                .cloned()
                .collect();
            let missing_for_hint = if missing_effects.is_empty() {
                required_effects
            } else {
                &missing_effects
            };

            let context = match trigger {
                EffectTrigger::Call { callee } => format!("calling `{callee}`"),
                EffectTrigger::Perform { effect_name, op } => {
                    format!("performing `{effect_name}.{op}`")
                }
            };

            let (code, fix_hint) = match &row_err {
                RowSolveError::PureViolation(_) => (
                    ERR_E_EFF_PURE_VIOLATION,
                    format!(
                        "Add `with {}` to function `{}` or move the effectful call out of pure code.",
                        join_effect_set(missing_for_hint),
                        self.current_fn.name
                    ),
                ),
                RowSolveError::UnhandledEffect(_) | RowSolveError::RowUnificationConflict(_) => (
                    ERR_E_EFF_CONTAINMENT,
                    format!(
                        "Extend `{}`'s `with` clause to include `{}` or handle the effect locally.",
                        self.current_fn.name,
                        join_effect_set(missing_for_hint)
                    ),
                ),
            };

            let caller_row_label = format_fn_effect_label(self.declared_row);
            let mut derivation = vec![
                format!(
                    "function `{}` declared effect row: {}",
                    self.current_fn.name, self.declared_row
                ),
                format!(
                    "required effects for {context}: {}",
                    EffectRow::closed(required_effects.iter().cloned())
                ),
            ];

            for missing_eff in missing_for_hint {
                let chain = match trigger {
                    EffectTrigger::Perform { effect_name, op } => format!(
                        "fn {} ({}) -> performs {}.{} -> effect {}",
                        self.current_fn.name, caller_row_label, effect_name, op, missing_eff
                    ),
                    EffectTrigger::Call { callee } => build_call_effect_chain(
                        &self.current_fn.name,
                        &caller_row_label,
                        callee,
                        missing_eff,
                        self.fn_table,
                        self.effect_call_graph,
                    ),
                };
                derivation.push(chain);
            }
            derivation.push(format!("Rémy row solver: {row_err}"));

            self.diags.push(ThirDiagnostic::new(
                code,
                span,
                format!(
                    "effect containment error in `{}` ({context}): {row_err}",
                    self.current_fn.name
                ),
                derivation,
                fix_hint,
            ));
        }
    }

    fn check_literal_binop_coherence(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, span: Span) {
        match (lhs, rhs) {
            (
                Expr::DecimalLit {
                    raw: raw_l,
                    scale: scale_l,
                    ..
                },
                Expr::DecimalLit {
                    raw: raw_r,
                    scale: scale_r,
                    ..
                },
            ) => {
                let requires_same_scale = matches!(
                    op,
                    BinOp::Add
                        | BinOp::Sub
                        | BinOp::CheckedAdd
                        | BinOp::CheckedSub
                        | BinOp::Eq
                        | BinOp::Ne
                        | BinOp::Lt
                        | BinOp::Le
                        | BinOp::Gt
                        | BinOp::Ge
                );
                if requires_same_scale && scale_l != scale_r {
                    self.diags.push(ThirDiagnostic::new(
                        ERR_E_LIT_DECIMAL_SCALE_MISMATCH,
                        span,
                        format!(
                            "fixed-point decimal scale mismatch in `{op:?}`: `{raw_l}` (scale {scale_l}) vs `{raw_r}` (scale {scale_r})"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("left operand `{raw_l}` has fixed decimal scale {scale_l}"),
                            format!("right operand `{raw_r}` has fixed decimal scale {scale_r}"),
                            format!("operator `{op:?}` requires identical fixed-point decimal scales"),
                        ],
                        format!(
                            "Rescale both decimal literals to the same number of fractional digits (e.g., scale {}).",
                            (*scale_l).max(*scale_r)
                        ),
                    ));
                }
            }
            (Expr::DecimalLit { raw: dec_raw, .. }, Expr::DurationLit { raw: dur_raw, .. })
            | (Expr::DurationLit { raw: dur_raw, .. }, Expr::DecimalLit { raw: dec_raw, .. }) => {
                self.diags.push(ThirDiagnostic::new(
                    ERR_E_LIT_UNIT_MISMATCH,
                    span,
                    format!(
                        "unit dimension mismatch in `{op:?}`: cannot combine decimal `{dec_raw}` with duration `{dur_raw}`"
                    ),
                    vec![
                        format!("in function `{}`", self.current_fn.name),
                        format!("fixed-point decimal operand: `{dec_raw}`"),
                        format!("SI duration operand: `{dur_raw}`"),
                        "dimensional analysis forbids mixing currency/decimal and time duration literals"
                            .to_string(),
                    ],
                    "Convert both operands to compatible units before applying arithmetic or comparisons."
                        .to_string(),
                ));
            }
            (
                Expr::IntLit(_)
                | Expr::DecimalLit { .. }
                | Expr::DurationLit { .. }
                | Expr::BoolLit(_)
                | Expr::StrLit(_)
                | Expr::Var(_)
                | Expr::UnaryNeg(_)
                | Expr::UnaryNot(_)
                | Expr::BinOp { .. }
                | Expr::If { .. }
                | Expr::Call { .. }
                | Expr::Perform { .. }
                | Expr::RecordLit { .. }
                | Expr::FieldAccess { .. }
                | Expr::EnumVariant { .. }
                | Expr::Match { .. }
                | Expr::Block(_),
                _,
            ) => {}
        }
    }

    /// Bidirectional check-mode entrypoint: when `expected` resolves to `TotalF64` and
    /// `expr` is a syntactic decimal literal (or negated decimal literal), narrows the
    /// literal directly to `TotalF64` at compile time while still enforcing decimal scale
    /// validity. Runtime `Decimal` variables never narrow and still require explicit
    /// `TotalF64.from_dec(...)`.
    fn check_expr_with_expected(
        &mut self,
        env: &TypeEnv,
        expr: &Expr,
        expected: Option<&Ty>,
        span: Span,
        scope: &mut InferenceScope,
    ) -> Ty {
        if let Some(exp) = expected {
            let resolved_exp = self.resolve_with_uf(exp);
            if is_total_f64_ty(&resolved_exp) && is_narrowable_dec_literal(expr) {
                self.checked_expr_count += 1;
                let inner_dec = match expr {
                    Expr::UnaryNeg(inner) => inner.as_ref(),
                    other => other,
                };
                if let Expr::DecimalLit {
                    raw,
                    mantissa,
                    scale,
                } = inner_dec
                    && *scale > 18
                {
                    self.diags.push(ThirDiagnostic::new(
                        ERR_E_LIT_DECIMAL_INVALID,
                        span,
                        format!(
                            "decimal literal `{raw}` has scale {scale}, exceeding maximum supported scale 18"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!(
                                "decimal literal `{raw}` parsed with mantissa {mantissa}, scale {scale}"
                            ),
                        ],
                        "Reduce the fractional precision of the decimal literal to at most 18 digits."
                            .to_string(),
                    ));
                }
                return total_f64_ty();
            }
        }
        self.infer_expr(env, expr, span, scope)
    }

    fn infer_expr(
        &mut self,
        env: &TypeEnv,
        expr: &Expr,
        span: Span,
        scope: &mut InferenceScope,
    ) -> Ty {
        self.checked_expr_count += 1;
        let rigid_tps = BTreeMap::new();

        match expr {
            Expr::IntLit(v) => self
                .engine
                .infer_expr(env, &InferExpr::IntLit(*v))
                .unwrap_or(Ty::Int),
            Expr::DecimalLit {
                raw,
                mantissa,
                scale,
            } => {
                if *scale > 18 {
                    self.diags.push(ThirDiagnostic::new(
                        ERR_E_LIT_DECIMAL_INVALID,
                        span,
                        format!(
                            "decimal literal `{raw}` has scale {scale}, exceeding maximum supported scale 18"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("decimal literal `{raw}` parsed with mantissa {mantissa}, scale {scale}"),
                        ],
                        "Reduce the fractional precision of the decimal literal to at most 18 digits."
                            .to_string(),
                    ));
                }
                self.engine
                    .infer_expr(env, &InferExpr::IntLit(*mantissa))
                    .unwrap_or(Ty::Int)
            }
            Expr::DurationLit { raw, millis } => {
                if *millis < 0 {
                    self.diags.push(ThirDiagnostic::new(
                        ERR_E_LIT_DURATION_INVALID,
                        span,
                        format!("duration literal `{raw}` cannot have negative milliseconds ({millis})"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("SI duration literal `{raw}` lowered to {millis}ms"),
                        ],
                        "Use a non-negative SI duration literal with suffix `ms`, `s`, `m`, or `h`."
                            .to_string(),
                    ));
                }
                self.engine
                    .infer_expr(env, &InferExpr::IntLit(*millis))
                    .unwrap_or(Ty::Int)
            }
            Expr::BoolLit(b) => self
                .engine
                .infer_expr(env, &InferExpr::BoolLit(*b))
                .unwrap_or(Ty::Bool),
            Expr::StrLit(s) => self
                .engine
                .infer_expr(env, &InferExpr::StrLit(s.clone()))
                .unwrap_or(Ty::Str),
            Expr::Var(name) => {
                if name == "_" && env.get(name).is_none() {
                    return self.engine.fresh_var();
                }
                match self.engine.infer_expr(env, &InferExpr::Var(name.clone())) {
                    Ok(ty) => ty,
                    Err(err) => {
                        self.diags.push(type_error_to_diag(
                            &err,
                            span,
                            format!("undefined variable `{name}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("HM variable lookup for `{name}` failed"),
                            ],
                        ));
                        self.engine.fresh_var()
                    }
                }
            }
            Expr::UnaryNeg(inner) => {
                let inner_ty = self.infer_expr(env, inner, span, scope);
                let resolved_inner = self.resolve_with_uf(&inner_ty);
                if is_total_f64_ty(&resolved_inner) {
                    total_f64_ty()
                } else {
                    if let Err(err) = self.engine.unify(&Ty::Int, &inner_ty) {
                        self.diags.push(type_error_to_diag(
                            &err,
                            span,
                            format!("unary `-` requires `Int`, found `{inner_ty}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("unary negation operand inferred as `{inner_ty}`"),
                            ],
                        ));
                    }
                    Ty::Int
                }
            }
            Expr::UnaryNot(inner) => {
                let inner_ty = self.infer_expr(env, inner, span, scope);
                if let Err(err) = self.engine.unify(&Ty::Bool, &inner_ty) {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!("unary `!` requires `Bool`, found `{inner_ty}`"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("unary logical negation operand inferred as `{inner_ty}`"),
                        ],
                    ));
                }
                Ty::Bool
            }
            Expr::BinOp { op, lhs, rhs } => {
                self.check_literal_binop_coherence(*op, lhs, rhs, span);
                let (lhs_ty, rhs_ty) =
                    if is_narrowable_dec_literal(lhs) && !is_narrowable_dec_literal(rhs) {
                        let rhs_ty = self.infer_expr(env, rhs, span, scope);
                        let rhs_resolved = self.resolve_with_uf(&rhs_ty);
                        let lhs_ty = self.check_expr_with_expected(
                            env,
                            lhs,
                            is_total_f64_ty(&rhs_resolved).then_some(&rhs_resolved),
                            span,
                            scope,
                        );
                        (lhs_ty, rhs_ty)
                    } else {
                        let lhs_ty = self.infer_expr(env, lhs, span, scope);
                        let lhs_resolved = self.resolve_with_uf(&lhs_ty);
                        let rhs_ty = self.check_expr_with_expected(
                            env,
                            rhs,
                            is_total_f64_ty(&lhs_resolved).then_some(&lhs_resolved),
                            span,
                            scope,
                        );
                        (lhs_ty, rhs_ty)
                    };
                let either_tf64 = is_total_f64_ty(&self.resolve_with_uf(&lhs_ty))
                    || is_total_f64_ty(&self.resolve_with_uf(&rhs_ty));
                match op {
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul => {
                        let expected_num = if either_tf64 { total_f64_ty() } else { Ty::Int };
                        if let Err(err) = self.engine.unify(&expected_num, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "arithmetic left operand requires `{expected_num}`, found `{lhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&expected_num, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "arithmetic right operand requires `{expected_num}`, found `{rhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` right operand: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        expected_num
                    }
                    BinOp::CheckedDiv | BinOp::CheckedMod => {
                        let expected_num = if either_tf64 { total_f64_ty() } else { Ty::Int };
                        if let Err(err) = self.engine.unify(&expected_num, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "arithmetic left operand requires `{expected_num}`, found `{lhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&expected_num, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "arithmetic right operand requires `{expected_num}`, found `{rhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` right operand: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        if matches!(
                            rhs.as_ref(),
                            Expr::IntLit(0) | Expr::DecimalLit { mantissa: 0, .. }
                        ) {
                            let op_sym = if matches!(op, BinOp::CheckedDiv) {
                                "/"
                            } else {
                                "%"
                            };
                            self.diags.push(ThirDiagnostic::new(
                                ERR_E_VER_DIV_ZERO,
                                span,
                                format!(
                                    "division by literal zero in `{op_sym}`: divisor must be provably non-zero"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!(
                                        "binary operator `{op:?}` has constant right-hand divisor `0`"
                                    ),
                                    "Gift checked division/remainder forbids zero divisors"
                                        .to_string(),
                                ],
                                format!(
                                    "Replace the literal `0` divisor in `{op_sym}` with a non-zero `{expected_num}` or guard against zero before dividing."
                                ),
                            ));
                        }
                        expected_num
                    }
                    BinOp::And | BinOp::Or => {
                        if let Err(err) = self.engine.unify(&Ty::Bool, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("logical left operand requires `Bool`, found `{lhs_ty}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("logical operator `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&Ty::Bool, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("logical right operand requires `Bool`, found `{rhs_ty}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("logical operator `{op:?}` right operand: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        Ty::Bool
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        let expected_num = if either_tf64 { total_f64_ty() } else { Ty::Int };
                        if let Err(err) = self.engine.unify(&expected_num, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "ordering comparison left operand requires `{expected_num}`, found `{lhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("comparison `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&expected_num, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "ordering comparison right operand requires `{expected_num}`, found `{rhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("comparison `{op:?}` right operand: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        Ty::Bool
                    }
                    BinOp::Eq | BinOp::Ne => {
                        if let Err(err) = self.engine.unify(&lhs_ty, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "equality comparison requires matching types, found `{lhs_ty}` and `{rhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("lhs type: `{lhs_ty}`, rhs type: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        Ty::Bool
                    }
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let cond_ty = self.infer_expr(env, cond, span, scope);
                if let Err(err) = self.engine.unify(&Ty::Bool, &cond_ty) {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!("`if` condition requires `Bool`, found `{cond_ty}`"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("if-condition inferred as `{cond_ty}`"),
                        ],
                    ));
                }
                let then_ty = self.infer_expr(env, then_expr, span, scope);
                let else_ty = self.infer_expr(env, else_expr, span, scope);
                if let Err(err) = self.engine.unify(&then_ty, &else_ty) {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!(
                            "`if` branches must have matching types, found `{then_ty}` and `{else_ty}`"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("then-branch type: `{then_ty}`"),
                            format!("else-branch type: `{else_ty}`"),
                        ],
                    ));
                }
                self.engine.apply(&then_ty)
            }
            Expr::Call { name, args } => {
                let arg_tys: Vec<Ty> = args
                    .iter()
                    .map(|arg| self.infer_expr(env, arg, span, scope))
                    .collect();

                // Built-in `Outcome` constructors (`Outcome::Ok`, `Outcome::Fail`,
                // `Outcome::Cancel`, `Outcome::Halt`) used by ADR-074
                // `check cond else .Variant(...)` implicit Outcome lifting.
                if is_outcome_ctor_name(name) {
                    return if name == "Outcome::Ok" {
                        let ok_ty = arg_tys.first().cloned().unwrap_or(Ty::Unit);
                        Ty::Named("Outcome".to_string(), vec![ok_ty, self.engine.fresh_var()])
                    } else {
                        let err_ty = arg_tys.first().cloned().unwrap_or(Ty::Unit);
                        Ty::Named("Outcome".to_string(), vec![self.engine.fresh_var(), err_ty])
                    };
                }

                // Leading-dot payload variant constructor `.Variant(args...)` from
                // ADR-074 `check cond else .Variant(...)` or dot-shorthand expressions.
                if is_dot_variant_ctor_name(name) {
                    let variant_name = name.trim_start_matches('.');
                    return self.resolve_dot_variant_ty(variant_name, scope);
                }

                let Some(scheme) = env.get(name).cloned() else {
                    if is_forbidden_runtime_type_inspect(name) {
                        self.diags.push(ThirDiagnostic::new(
                            ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT,
                            span,
                            format!(
                                "runtime type inspection `{name}` is forbidden in Gift v1.0"
                            ),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("call to forbidden runtime type inspection `{name}`"),
                            ],
                            "Use static sum types and exhaustive `match` instead of runtime type inspection."
                                .to_string(),
                        ));
                        return self.engine.fresh_var();
                    }
                    self.diags.push(ThirDiagnostic::new(
                        ERR_E_NAM_UNDEFINED,
                        span,
                        format!("undefined function `{name}`"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("callee `{name}` not found in global/local TypeEnv"),
                        ],
                        format!("Define `fn {name}(...) -> ...` or check spelling."),
                    ));
                    return self.engine.fresh_var();
                };

                // For declared generic functions, instantiate with explicitly tracked
                // fresh type variables so we can validate instantiation bindings,
                // report exact generic conflict derivations, and record concrete
                // monomorphization instances.
                let mut generic_tp_bindings: Vec<(String, Ty)> = Vec::new();
                let raw_inst_callee = if let Some(&callee_decl) = self.fn_table.get(name) {
                    if !callee_decl.type_params.is_empty() {
                        let mut fresh_map: BTreeMap<String, u32> = BTreeMap::new();
                        for tp in &callee_decl.type_params {
                            let var_id = self.engine.fresh_var_id();
                            fresh_map.insert(tp.clone(), var_id);
                            generic_tp_bindings.push((tp.clone(), Ty::Var(var_id)));
                        }
                        let param_tys: Vec<Ty> = callee_decl
                            .params
                            .iter()
                            .map(|p| {
                                freshen_inferred_ty(
                                    self.engine,
                                    self.unifier,
                                    &lower_ast_type(&p.ty, &fresh_map),
                                )
                            })
                            .collect();
                        let ret_ty = freshen_inferred_ty(
                            self.engine,
                            self.unifier,
                            &lower_ast_type(&callee_decl.ret_ty, &fresh_map),
                        );
                        Ty::Fn {
                            params: param_tys,
                            ret: Box::new(ret_ty),
                            effects: callee_decl.effects.clone(),
                        }
                    } else if ty_contains_inferred(&scheme.ty) {
                        if let Some(inferred_scheme) = self.resolve_inferred_fn_scheme(name, scope)
                        {
                            self.engine.instantiate(&inferred_scheme)
                        } else {
                            let inst = self.engine.instantiate(&scheme);
                            freshen_inferred_ty(self.engine, self.unifier, &inst)
                        }
                    } else {
                        self.engine.instantiate(&scheme)
                    }
                } else {
                    let inst = self.engine.instantiate(&scheme);
                    if ty_contains_inferred(&inst) {
                        freshen_inferred_ty(self.engine, self.unifier, &inst)
                    } else {
                        inst
                    }
                };
                let inst_callee = if ty_contains_inferred(&raw_inst_callee) {
                    freshen_inferred_ty(self.engine, self.unifier, &raw_inst_callee)
                } else {
                    raw_inst_callee
                };

                match inst_callee {
                    Ty::Fn {
                        params,
                        ret,
                        effects,
                    } => {
                        self.verify_effect_containment(
                            &effects,
                            EffectTrigger::Call { callee: name },
                            span,
                        );

                        if params.len() != arg_tys.len() {
                            self.diags.push(ThirDiagnostic::new(
                                ERR_E_TYP_MISMATCH,
                                span,
                                format!(
                                    "function `{name}` expects {} argument(s), found {}",
                                    params.len(),
                                    arg_tys.len()
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("calling `{name}` with {} argument(s)", arg_tys.len()),
                                ],
                                format!("Pass exactly {} argument(s) to `{name}`.", params.len()),
                            ));
                        }

                        for (idx, (expected_param, actual_arg)) in
                            params.iter().zip(arg_tys.iter()).enumerate()
                        {
                            let expected_resolved = self.resolve_with_uf(expected_param);
                            let narrowed_arg = if is_total_f64_ty(&expected_resolved)
                                && args.get(idx).is_some_and(is_narrowable_dec_literal)
                            {
                                total_f64_ty()
                            } else {
                                actual_arg.clone()
                            };
                            if let Err(err) = self.engine.unify(&expected_resolved, &narrowed_arg) {
                                let mut deriv = vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("calling `{name}`"),
                                    format!("parameter #{idx} expects `{expected_resolved}`"),
                                    format!("argument #{idx} inferred as `{actual_arg}`"),
                                ];
                                if !generic_tp_bindings.is_empty() {
                                    let resolved_bindings: Vec<String> = generic_tp_bindings
                                        .iter()
                                        .map(|(tp, tv)| format!("{tp} = {}", self.engine.apply(tv)))
                                        .collect();
                                    deriv.push(format!(
                                        "generic instantiation of `{name}`: [{}]",
                                        resolved_bindings.join(", ")
                                    ));
                                }
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    span,
                                    format!(
                                        "argument #{idx} to `{name}` has type `{actual_arg}`, expected `{expected_resolved}`"
                                    ),
                                    deriv,
                                ));
                            }
                        }

                        if !generic_tp_bindings.is_empty() {
                            let mut concrete_args: Vec<String> =
                                Vec::with_capacity(generic_tp_bindings.len());
                            let mut all_concrete = true;
                            for (tp_name, tv) in &generic_tp_bindings {
                                let resolved = self.engine.apply(tv);
                                if matches!(resolved, Ty::Var(_)) {
                                    all_concrete = false;
                                    if self.strict_protocol_coherence {
                                        self.diags.push(ThirDiagnostic::new(
                                            ERR_E_TYP_ARITY_MISMATCH,
                                            span,
                                            format!(
                                                "generic type parameter `{tp_name}` of `{name}` could not be instantiated from call arguments"
                                            ),
                                            vec![
                                                format!("in function `{}`", self.current_fn.name),
                                                format!("calling generic function `{name}`"),
                                                format!(
                                                    "type parameter `{tp_name}` remained unconstrained (`{resolved}`)"
                                                ),
                                            ],
                                            format!(
                                                "Constrain `{tp_name}` via a parameter of `{name}` or supply an explicit type annotation."
                                            ),
                                        ));
                                    }
                                } else {
                                    concrete_args.push(ty_to_mono_str(&resolved));
                                }
                            }
                            if all_concrete {
                                self.generic_instantiations.push((
                                    name.clone(),
                                    concrete_args,
                                    span,
                                ));
                            }
                        }

                        self.engine.apply(&ret)
                    }
                    other => {
                        self.diags.push(ThirDiagnostic::new(
                            ERR_E_TYP_MISMATCH,
                            span,
                            format!("cannot call non-function `{name}` of type `{other}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("callee `{name}` resolved to `{other}`"),
                            ],
                            format!("Ensure `{name}` refers to a callable function."),
                        ));
                        self.engine.fresh_var()
                    }
                }
            }
            Expr::Perform {
                effect_name,
                op,
                args,
            } => {
                let mut required = BTreeSet::new();
                required.insert(effect_name.clone());
                self.verify_effect_containment(
                    &required,
                    EffectTrigger::Perform { effect_name, op },
                    span,
                );

                let arg_tys: Vec<Ty> = args
                    .iter()
                    .map(|arg| self.infer_expr(env, arg, span, scope))
                    .collect();

                if let Some(&eff_decl) = self.effect_table.get(effect_name) {
                    if let Some(op_decl) = eff_decl.ops.iter().find(|o| o.name == *op) {
                        if op_decl.params.len() != arg_tys.len() {
                            self.diags.push(ThirDiagnostic::new(
                                ERR_E_TYP_MISMATCH,
                                span,
                                format!(
                                    "effect operation `{effect_name}.{op}` expects {} argument(s), found {}",
                                    op_decl.params.len(),
                                    arg_tys.len()
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("performing `{effect_name}.{op}`"),
                                ],
                                format!(
                                    "Pass {} argument(s) to `{effect_name}.{op}`.",
                                    op_decl.params.len()
                                ),
                            ));
                        }
                        for (param, actual_arg) in op_decl.params.iter().zip(arg_tys.iter()) {
                            let expected_ty = freshen_inferred_ty(
                                self.engine,
                                self.unifier,
                                &lower_ast_type(&param.ty, &rigid_tps),
                            );
                            if let Err(err) = self.engine.unify(&expected_ty, actual_arg) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    span,
                                    format!(
                                        "argument `{}` to `{effect_name}.{op}` has type `{actual_arg}`, expected `{expected_ty}`",
                                        param.name
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("performing `{effect_name}.{op}`"),
                                        format!("parameter `{}` expects `{expected_ty}`", param.name),
                                    ],
                                ));
                            }
                        }
                        return freshen_inferred_ty(
                            self.engine,
                            self.unifier,
                            &lower_ast_type(&op_decl.ret_ty, &rigid_tps),
                        );
                    } else if self.strict_protocol_coherence {
                        self.diags.push(ThirDiagnostic::new(
                            ERR_E_COH_UNKNOWN_METHOD,
                            span,
                            format!(
                                "protocol/effect `{effect_name}` has no operation `{op}`"
                            ),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("performing `{effect_name}.{op}`"),
                                format!(
                                    "declared operations on `{effect_name}`: [{}]",
                                    eff_decl
                                        .ops
                                        .iter()
                                        .map(|o| o.name.as_str())
                                        .collect::<Vec<&str>>()
                                        .join(", ")
                                ),
                            ],
                            format!("Declare `fn {op}(...) -> ...;` in `effect {effect_name}` or fix the operation name."),
                        ));
                    }
                } else if self.strict_protocol_coherence {
                    self.diags.push(ThirDiagnostic::new(
                        ERR_E_COH_UNKNOWN_PROTOCOL,
                        span,
                        format!(
                            "cannot perform `{effect_name}.{op}`: undeclared protocol/effect `{effect_name}`"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("effect `{effect_name}` is not declared in this module"),
                        ],
                        format!("Declare `effect {effect_name} {{ fn {op}(...) -> ...; }}` before performing it."),
                    ));
                }

                Ty::Int
            }
            Expr::RecordLit { type_name, fields } => {
                let mut inferred_fields: Vec<(String, Ty)> = Vec::with_capacity(fields.len());
                for (fname, fexpr) in fields {
                    let fty = self.infer_expr(env, fexpr, span, scope);
                    inferred_fields.push((fname.clone(), fty));
                }

                let (struct_ty, expected_fields) =
                    match self.engine.instantiate_struct_fields(type_name) {
                        Ok(pair) => pair,
                        Err(err) => {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("unknown record type `{type_name}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("record literal `{type_name}` not registered"),
                                ],
                            ));
                            return self.engine.fresh_var();
                        }
                    };

                let mut seen = BTreeSet::new();
                for (fname, actual_ty) in &inferred_fields {
                    if !seen.insert(fname.clone()) {
                        self.diags.push(ThirDiagnostic::new(
                            ERR_E_NAM_DUPLICATE,
                            span,
                            format!("duplicate field `{fname}` in `{type_name}` literal"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("constructing `{type_name}`"),
                            ],
                            format!("Remove duplicate initialization of field `{fname}`."),
                        ));
                        continue;
                    }
                    match expected_fields.get(fname) {
                        Some(expected_ty) => {
                            let resolved_expected = if ty_contains_inferred(expected_ty) {
                                let key = (type_name.clone(), fname.clone());
                                if let Some(shared_ty) = scope.inferred_field_tys.get(&key) {
                                    self.engine.apply(shared_ty)
                                } else {
                                    let fresh =
                                        freshen_inferred_ty(self.engine, self.unifier, expected_ty);
                                    scope.inferred_field_tys.insert(key, fresh.clone());
                                    fresh
                                }
                            } else {
                                self.engine.apply(expected_ty)
                            };
                            if let Err(err) = self.engine.unify(&resolved_expected, actual_ty) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    span,
                                    format!(
                                        "field `{fname}` of `{type_name}` expects `{resolved_expected}`, found `{actual_ty}`"
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("constructing `{type_name}`"),
                                        format!("field `{fname}` expects `{resolved_expected}`"),
                                    ],
                                ));
                            }
                        }
                        None => {
                            self.diags.push(ThirDiagnostic::new(
                                ERR_E_TYP_UNKNOWN_FIELD,
                                span,
                                format!("record `{type_name}` has no field `{fname}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("constructing `{type_name}`"),
                                    format!("field `{fname}` is not declared on `{type_name}`"),
                                ],
                                format!(
                                    "Remove `{fname}` or declare it in `type {type_name} = {{ ... }};`."
                                ),
                            ));
                        }
                    }
                }

                for req_field in expected_fields.keys() {
                    if !seen.contains(req_field) {
                        self.diags.push(ThirDiagnostic::new(
                            ERR_E_TYP_MISSING_FIELD,
                            span,
                            format!("missing field `{req_field}` in `{type_name}` literal"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("constructing `{type_name}`"),
                            ],
                            format!("Provide `{req_field}: <value>` in `{type_name} {{ ... }}`."),
                        ));
                    }
                }

                self.engine.apply(&struct_ty)
            }
            Expr::FieldAccess { target, field } => {
                let target_ty = self.infer_expr(env, target, span, scope);
                let resolved_target = self.engine.apply(&target_ty);
                match resolved_target {
                    Ty::Named(ref rec_name, _) => match self.record_table.get(rec_name) {
                        Some(&rec_decl) => {
                            if let Some(decl_field) =
                                rec_decl.fields.iter().find(|f| f.name == *field)
                            {
                                self.resolve_record_field_ty(rec_name, field, &decl_field.ty, scope)
                            } else {
                                self.diags.push(ThirDiagnostic::new(
                                    ERR_E_TYP_UNKNOWN_FIELD,
                                    span,
                                    format!("record `{rec_name}` has no field `{field}`"),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("accessing `.{field}` on record `{rec_name}`"),
                                    ],
                                    format!("Use one of the declared fields on `{rec_name}`."),
                                ));
                                self.engine.fresh_var()
                            }
                        }
                        None => {
                            self.diags.push(ThirDiagnostic::new(
                                ERR_E_TYP_UNKNOWN_FIELD,
                                span,
                                format!(
                                    "cannot access field `{field}` on non-record type `{rec_name}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("target type `{rec_name}` is not a record"),
                                ],
                                format!("Check the receiver type before accessing `.{field}`."),
                            ));
                            self.engine.fresh_var()
                        }
                    },
                    Ty::Var(_) => {
                        // Bidirectional receiver inference for omitted/inferred parameter
                        // types: resolve the record type when a unique declared record
                        // carries `field`.
                        let matching: Vec<&RecordDecl> = self
                            .record_table
                            .values()
                            .copied()
                            .filter(|rec| rec.fields.iter().any(|f| f.name == *field))
                            .collect();
                        if let [rec_decl] = matching.as_slice() {
                            let _ = self.engine.unify(
                                &resolved_target,
                                &Ty::Named(rec_decl.name.clone(), Vec::new()),
                            );
                            if let Some(decl_field) =
                                rec_decl.fields.iter().find(|f| f.name == *field)
                            {
                                return self.resolve_record_field_ty(
                                    &rec_decl.name,
                                    field,
                                    &decl_field.ty,
                                    scope,
                                );
                            }
                            self.engine.fresh_var()
                        } else if !matching.is_empty() {
                            let mut agreed_ty: Option<Ty> = None;
                            let mut all_agree = true;
                            for rec_decl in &matching {
                                if let Some(decl_field) =
                                    rec_decl.fields.iter().find(|f| f.name == *field)
                                {
                                    let f_ty = self.resolve_record_field_ty(
                                        &rec_decl.name,
                                        field,
                                        &decl_field.ty,
                                        scope,
                                    );
                                    if matches!(f_ty, Ty::Var(_)) {
                                        all_agree = false;
                                        break;
                                    }
                                    match &agreed_ty {
                                        Some(prev) if *prev != f_ty => {
                                            all_agree = false;
                                            break;
                                        }
                                        None => agreed_ty = Some(f_ty),
                                        _ => {}
                                    }
                                }
                            }
                            if all_agree {
                                agreed_ty.unwrap_or_else(|| self.engine.fresh_var())
                            } else {
                                self.engine.fresh_var()
                            }
                        } else {
                            self.diags.push(ThirDiagnostic::new(
                                ERR_E_TYP_UNKNOWN_FIELD,
                                span,
                                format!("no declared record has field `{field}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("receiver has inferred type `{resolved_target}`"),
                                    format!("accessing `.{field}`"),
                                ],
                                format!(
                                    "Declare field `{field}` on the target record or annotate the receiver type."
                                ),
                            ));
                            self.engine.fresh_var()
                        }
                    }
                    other => {
                        self.diags.push(ThirDiagnostic::new(
                            ERR_E_TYP_UNKNOWN_FIELD,
                            span,
                            format!("cannot access field `{field}` on type `{other}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("receiver inferred as `{other}`"),
                            ],
                            format!("Field access `.{field}` requires a record value."),
                        ));
                        self.engine.fresh_var()
                    }
                }
            }
            Expr::EnumVariant { enum_name, variant } => {
                // Leading-dot shorthand `.Variant` (lowered with `enum_name == "_"`),
                // including unit failure variants in `check cond else .Variant`.
                if enum_name == "_" {
                    return self.resolve_dot_variant_ty(variant, scope);
                }

                if let Ok((enum_ty, _)) = self
                    .engine
                    .instantiate_enum_variant_fields(enum_name, variant)
                {
                    return self.engine.apply(&enum_ty);
                }

                // Fallback: uppercase local variable holding a record (matches lib.rs).
                if let Some(scheme) = env.get(enum_name).cloned() {
                    let var_ty = self.engine.instantiate(&scheme);
                    if let Ty::Named(ref rec_name, _) = self.engine.apply(&var_ty)
                        && let Some(&rec_decl) = self.record_table.get(rec_name)
                    {
                        if let Some(decl_field) =
                            rec_decl.fields.iter().find(|f| f.name == *variant)
                        {
                            return self.resolve_record_field_ty(
                                rec_name,
                                variant,
                                &decl_field.ty,
                                scope,
                            );
                        }
                        self.diags.push(ThirDiagnostic::new(
                            ERR_E_TYP_UNKNOWN_FIELD,
                            span,
                            format!("record `{rec_name}` has no field `{variant}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("accessing `.{variant}` on `{enum_name}: {rec_name}`"),
                            ],
                            format!("Use a declared field of `{rec_name}`."),
                        ));
                        return self.engine.fresh_var();
                    }
                }

                let msg = if self.enum_table.contains_key(enum_name) {
                    format!("enum `{enum_name}` has no variant `{variant}`")
                } else {
                    format!("unknown enum `{enum_name}` for variant `{enum_name}.{variant}`")
                };
                self.diags.push(ThirDiagnostic::new(
                    ERR_E_TYP_UNKNOWN_VARIANT,
                    span,
                    msg,
                    vec![
                        format!("in function `{}`", self.current_fn.name),
                        format!("resolving enum variant `{enum_name}.{variant}`"),
                    ],
                    format!("Verify that `{variant}` is declared on enum `{enum_name}`."),
                ));
                self.engine.fresh_var()
            }
            Expr::Match { scrutinee, arms } => {
                let scrutinee_ty = self.infer_expr(env, scrutinee, span, scope);
                let resolved_scrutinee = self.engine.apply(&scrutinee_ty);
                let enum_decl = match &resolved_scrutinee {
                    Ty::Named(enum_name, _) => match self.enum_table.get(enum_name) {
                        Some(&decl) => Some(decl),
                        None => {
                            self.diags.push(ThirDiagnostic::new(
                                ERR_E_TYP_MISMATCH,
                                span,
                                format!(
                                    "`match` scrutinee must be an enum type, found `{enum_name}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("scrutinee inferred as `{enum_name}`"),
                                ],
                                "Match only on declared enum types.".to_string(),
                            ));
                            None
                        }
                    },
                    Ty::Var(_) => {
                        if let Some(decl) = self.infer_enum_from_match_arms(arms) {
                            let _ = self.engine.unify(
                                &resolved_scrutinee,
                                &Ty::Named(decl.name.clone(), Vec::new()),
                            );
                            Some(decl)
                        } else {
                            None
                        }
                    }
                    other => {
                        self.diags.push(ThirDiagnostic::new(
                            ERR_E_TYP_MISMATCH,
                            span,
                            format!("`match` scrutinee must be an enum type, found `{other}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("scrutinee inferred as `{other}`"),
                            ],
                            "Match only on declared enum types.".to_string(),
                        ));
                        None
                    }
                };

                let mut covered = BTreeSet::new();
                let mut result_ty: Option<Ty> = None;

                for arm in arms {
                    if let Some(decl) = enum_decl {
                        if arm.enum_name == "_" && arm.variant == "_" {
                            for v in &decl.variants {
                                covered.insert(v.clone());
                            }
                        } else if arm.enum_name == "_" {
                            let vname = arm.variant.trim_start_matches('.');
                            if decl.variants.iter().any(|v| v == vname) {
                                covered.insert(vname.to_string());
                            } else {
                                self.diags.push(ThirDiagnostic::new(
                                    ERR_E_TYP_UNKNOWN_VARIANT,
                                    arm.span,
                                    format!("enum `{}` has no variant `{vname}`", decl.name),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("checking dot-shorthand match arm `.{vname}`"),
                                    ],
                                    format!("Use a declared variant of `{}`.", decl.name),
                                ));
                            }
                        } else if arm.enum_name != decl.name {
                            self.diags.push(ThirDiagnostic::new(
                                ERR_E_TYP_MISMATCH,
                                arm.span,
                                format!(
                                    "match arm pattern `{}.{}` does not match scrutinee enum `{}`",
                                    arm.enum_name, arm.variant, decl.name
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("scrutinee enum is `{}`", decl.name),
                                ],
                                format!("Use `{}.<Variant>` patterns.", decl.name),
                            ));
                        } else if !decl.variants.iter().any(|v| v == &arm.variant) {
                            self.diags.push(ThirDiagnostic::new(
                                ERR_E_TYP_UNKNOWN_VARIANT,
                                arm.span,
                                format!("enum `{}` has no variant `{}`", decl.name, arm.variant),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!(
                                        "checking match arm `{}.{}`",
                                        arm.enum_name, arm.variant
                                    ),
                                ],
                                format!("Use a declared variant of `{}`.", decl.name),
                            ));
                        } else {
                            covered.insert(arm.variant.clone());
                        }
                    }

                    let arm_ty = self.infer_expr(env, &arm.body, arm.span, scope);
                    match &result_ty {
                        Some(expected) => {
                            let resolved_expected = self.engine.apply(expected);
                            if let Err(err) = self.engine.unify(&resolved_expected, &arm_ty) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    arm.span,
                                    format!(
                                        "match arm produces `{arm_ty}`, expected `{resolved_expected}`"
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!(
                                            "arm `{}.{}` inferred as `{arm_ty}`",
                                            arm.enum_name, arm.variant
                                        ),
                                        format!("prior arms inferred as `{resolved_expected}`"),
                                    ],
                                ));
                            }
                        }
                        None => {
                            result_ty = Some(arm_ty);
                        }
                    }
                }

                if let Some(decl) = enum_decl {
                    let missing: Vec<&str> = decl
                        .variants
                        .iter()
                        .filter(|v| !covered.contains(v.as_str()))
                        .map(String::as_str)
                        .collect();
                    if !missing.is_empty() {
                        self.diags.push(ThirDiagnostic::new(
                            ERR_E_PAT_NONEXHAUSTIVE,
                            span,
                            format!(
                                "non-exhaustive `match` on `{}`: missing variant(s) {}",
                                decl.name,
                                missing.join(", ")
                            ),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!(
                                    "enum `{}` variants: {}",
                                    decl.name,
                                    decl.variants.join(", ")
                                ),
                            ],
                            format!(
                                "Add match arms for: {}.",
                                missing
                                    .iter()
                                    .map(|v| format!("{}.{v}", decl.name))
                                    .collect::<Vec<String>>()
                                    .join(", ")
                            ),
                        ));
                    }
                }

                result_ty
                    .map(|t| self.engine.apply(&t))
                    .unwrap_or_else(|| self.engine.fresh_var())
            }
            Expr::Block(block) => match self.check_block_inner(env, block, scope) {
                Some(ty) => ty,
                None if matches!(block.stmts.last(), Some(Stmt::Return { .. })) => {
                    self.engine.fresh_var()
                }
                None => Ty::Unit,
            },
        }
    }
}
