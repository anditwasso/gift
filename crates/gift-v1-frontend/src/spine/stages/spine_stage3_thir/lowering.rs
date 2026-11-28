//! @spec(SPEC-M4)
//! Function body lowering and bidirectional Hindley-Milner / effect-row checking.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;

// ============================================================================
// Function Body Lowering & Bidirectional HM / Effect Row Context
// ============================================================================

pub(super) struct FnLowerCtx<'a> {
    pub(super) engine: &'a mut TypeInferEngine,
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
    pub(super) fn check_block(&mut self, parent_env: &TypeEnv, block: &Block) -> Option<Ty> {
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
                    let val_ty = self.infer_expr(&env, value, *span);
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
                            let expected = lower_ast_type(ann, &rigid_tps);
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
                        None => self.engine.apply(&val_ty),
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
                    let val_ty = self.infer_expr(&env, value, *span);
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
                            let expected = lower_ast_type(ann, &rigid_tps);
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
                        None => self.engine.apply(&val_ty),
                    };
                    env.insert_mono(name.clone(), bound_ty);
                }
                Stmt::Assign { name, value, span } => {
                    let val_ty = self.infer_expr(&env, value, *span);
                    match env.get(name).cloned() {
                        Some(scheme) => {
                            let target_ty = self.engine.instantiate(&scheme);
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
                            self.diags.push(ThirDiagnostic::new(
                                "E-NAM-UNDEFINED",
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
                    let start_ty = self.infer_expr(&env, start, *span);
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
                    let end_ty = self.infer_expr(&env, end, *span);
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
                    let _ = self.check_block(&loop_env, body);
                }
                Stmt::Return { value, span } => {
                    let ret_ty = self.infer_expr(&env, value, *span);
                    if let Err(err) = self.engine.unify(self.expected_ret, &ret_ty) {
                        self.diags.push(type_error_to_diag(
                            &err,
                            *span,
                            format!(
                                "return expression has type `{ret_ty}`, expected `{}`",
                                self.expected_ret
                            ),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("declared return type: {}", self.expected_ret),
                                format!("return expression inferred as `{ret_ty}`"),
                            ],
                        ));
                    }
                }
                Stmt::Expr { expr, span } => {
                    let _ = self.infer_expr(&env, expr, *span);
                }
            }
        }

        block
            .tail
            .as_ref()
            .map(|tail_expr| self.infer_expr(&env, tail_expr, block.span))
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
                    "E-EFF-PURE-VIOLATION",
                    format!(
                        "Add `with {}` to function `{}` or move the effectful call out of pure code.",
                        join_effect_set(missing_for_hint),
                        self.current_fn.name
                    ),
                ),
                RowSolveError::UnhandledEffect(_) | RowSolveError::RowUnificationConflict(_) => (
                    "E-EFF-CONTAINMENT",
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
                        "E-LIT-DECIMAL-SCALE-MISMATCH",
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
                    "E-LIT-UNIT-MISMATCH",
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

    fn infer_expr(&mut self, env: &TypeEnv, expr: &Expr, span: Span) -> Ty {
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
                        "E-LIT-DECIMAL-INVALID",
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
                        "E-LIT-DURATION-INVALID",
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
            Expr::Var(name) => match self.engine.infer_expr(env, &InferExpr::Var(name.clone())) {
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
            },
            Expr::UnaryNeg(inner) => {
                let inner_ty = self.infer_expr(env, inner, span);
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
            Expr::UnaryNot(inner) => {
                let inner_ty = self.infer_expr(env, inner, span);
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
                let lhs_ty = self.infer_expr(env, lhs, span);
                let rhs_ty = self.infer_expr(env, rhs, span);
                match op {
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul => {
                        if let Err(err) = self.engine.unify(&Ty::Int, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("arithmetic left operand requires `Int`, found `{lhs_ty}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&Ty::Int, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "arithmetic right operand requires `Int`, found `{rhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` right operand: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        Ty::Int
                    }
                    BinOp::CheckedDiv | BinOp::CheckedMod => {
                        if let Err(err) = self.engine.unify(&Ty::Int, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("arithmetic left operand requires `Int`, found `{lhs_ty}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&Ty::Int, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "arithmetic right operand requires `Int`, found `{rhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` right operand: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        if matches!(rhs.as_ref(), Expr::IntLit(0)) {
                            let op_sym = if matches!(op, BinOp::CheckedDiv) {
                                "/"
                            } else {
                                "%"
                            };
                            self.diags.push(ThirDiagnostic::new(
                                "E-VER-DIV-ZERO",
                                span,
                                format!(
                                    "division by literal zero in `{op_sym}`: divisor must be provably non-zero"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!(
                                        "binary operator `{op:?}` has constant right-hand divisor `0`"
                                    ),
                                    "Gift checked integer division/remainder forbids zero divisors"
                                        .to_string(),
                                ],
                                format!(
                                    "Replace the literal `0` divisor in `{op_sym}` with a non-zero `Int` or guard against zero before dividing."
                                ),
                            ));
                        }
                        Ty::Int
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
                        if let Err(err) = self.engine.unify(&Ty::Int, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "ordering comparison left operand requires `Int`, found `{lhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("comparison `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&Ty::Int, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "ordering comparison right operand requires `Int`, found `{rhs_ty}`"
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
                let cond_ty = self.infer_expr(env, cond, span);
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
                let then_ty = self.infer_expr(env, then_expr, span);
                let else_ty = self.infer_expr(env, else_expr, span);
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
                    .map(|arg| self.infer_expr(env, arg, span))
                    .collect();

                let Some(scheme) = env.get(name).cloned() else {
                    if is_forbidden_runtime_type_inspect(name) {
                        self.diags.push(ThirDiagnostic::new(
                            "E-TYP-NO-RUNTIME-TYPE-INSPECT",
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
                        "E-NAM-UNDEFINED",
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
                let inst_callee = if let Some(&callee_decl) = self.fn_table.get(name) {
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
                            .map(|p| lower_ast_type(&p.ty, &fresh_map))
                            .collect();
                        let ret_ty = lower_ast_type(&callee_decl.ret_ty, &fresh_map);
                        Ty::Fn {
                            params: param_tys,
                            ret: Box::new(ret_ty),
                            effects: callee_decl.effects.clone(),
                        }
                    } else {
                        self.engine.instantiate(&scheme)
                    }
                } else {
                    self.engine.instantiate(&scheme)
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
                                "E-TYP-MISMATCH",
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
                            let expected_resolved = self.engine.apply(expected_param);
                            if let Err(err) = self.engine.unify(&expected_resolved, actual_arg) {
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
                                            "E-TYP-ARITY-MISMATCH",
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
                            "E-TYP-MISMATCH",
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
                    .map(|arg| self.infer_expr(env, arg, span))
                    .collect();

                if let Some(&eff_decl) = self.effect_table.get(effect_name) {
                    if let Some(op_decl) = eff_decl.ops.iter().find(|o| o.name == *op) {
                        if op_decl.params.len() != arg_tys.len() {
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-MISMATCH",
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
                            let expected_ty = lower_ast_type(&param.ty, &rigid_tps);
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
                        return lower_ast_type(&op_decl.ret_ty, &rigid_tps);
                    } else if self.strict_protocol_coherence {
                        self.diags.push(ThirDiagnostic::new(
                            "E-COH-UNKNOWN-METHOD",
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
                        "E-COH-UNKNOWN-PROTOCOL",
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
                    let fty = self.infer_expr(env, fexpr, span);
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
                            "E-NAM-DUPLICATE",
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
                            let resolved_expected = self.engine.apply(expected_ty);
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
                                "E-TYP-UNKNOWN-FIELD",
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
                            "E-TYP-MISSING-FIELD",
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
                let target_ty = self.infer_expr(env, target, span);
                let resolved_target = self.engine.apply(&target_ty);
                match resolved_target {
                    Ty::Named(ref rec_name, _) => match self.record_table.get(rec_name) {
                        Some(&rec_decl) => {
                            if let Some(decl_field) =
                                rec_decl.fields.iter().find(|f| f.name == *field)
                            {
                                lower_ast_type(&decl_field.ty, &rigid_tps)
                            } else {
                                self.diags.push(ThirDiagnostic::new(
                                    "E-TYP-UNKNOWN-FIELD",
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
                                "E-TYP-UNKNOWN-FIELD",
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
                    other => {
                        self.diags.push(ThirDiagnostic::new(
                            "E-TYP-UNKNOWN-FIELD",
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
                            return lower_ast_type(&decl_field.ty, &rigid_tps);
                        }
                        self.diags.push(ThirDiagnostic::new(
                            "E-TYP-UNKNOWN-FIELD",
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
                    "E-TYP-UNKNOWN-VARIANT",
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
                let scrutinee_ty = self.infer_expr(env, scrutinee, span);
                let resolved_scrutinee = self.engine.apply(&scrutinee_ty);
                let enum_decl = match &resolved_scrutinee {
                    Ty::Named(enum_name, _) => match self.enum_table.get(enum_name) {
                        Some(&decl) => Some(decl),
                        None => {
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-MISMATCH",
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
                    other => {
                        self.diags.push(ThirDiagnostic::new(
                            "E-TYP-MISMATCH",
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
                        if arm.enum_name != decl.name {
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-MISMATCH",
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
                                "E-TYP-UNKNOWN-VARIANT",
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

                    let arm_ty = self.infer_expr(env, &arm.body, arm.span);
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
                            "E-PAT-NONEXHAUSTIVE",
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
            Expr::Block(block) => self.check_block(env, block).unwrap_or(Ty::Unit),
        }
    }
}

