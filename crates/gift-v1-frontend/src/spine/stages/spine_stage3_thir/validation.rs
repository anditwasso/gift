//! @spec(SPEC-M4)
//! Deterministic collection, AST type validation, inferred-type & implicit
//! `Outcome` predicates, GAP-02 FinalParadigm bridge, and effect call-chain
//! derivation helpers.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use crate::diagnostic_catalog_ssot::ERR_E_COL_NONDETERMINISTIC;

const ERR_E_COL_INVALID_TYPE: &str = "E-COL-INVALID-TYPE";
const ERR_E_COL_KEY_NOT_ORD: &str = "E-COL-KEY-NOT-ORD";
const ERR_PREFIX_E_PAR: &str = "E-PAR-";
const ERR_E_TYP_NO_FLOAT: &str = "E-TYP-NO-FLOAT";
const ERR_E_TYP_PUB_ANNOTATION_REQUIRED: &str = "E-TYP-PUB-ANNOTATION-REQUIRED";
const ERR_E_TYP_RUNTIME_TYPE_INSPECT: &str = "E-TYP-RUNTIME-TYPE-INSPECT";
const ERR_E_TYP_UNKNOWN_TYPE: &str = "E-TYP-UNKNOWN-TYPE";

// ============================================================================
// Inferred Type & Implicit Outcome Lifting Predicates
// ============================================================================

/// Returns `true` when an AST or HM nominal type name denotes an omitted /
/// compiler-inferred type placeholder (`"_"` or `"Inferred"`).
pub(super) fn is_inferred_type_name(name: &str) -> bool {
    matches!(name, "_" | "Inferred")
}

/// Validates that a public/port/effect boundary type does not leave an omitted
/// `"_"` / `"Inferred"` placeholder (emitting `E-TYP-PUB-ANNOTATION-REQUIRED`).
pub(super) fn reject_inferred_on_boundary(
    ty: &Type,
    span: Span,
    context: &str,
    diags: &mut Vec<ThirDiagnostic>,
) {
    match ty {
        Type::Named(name) if is_inferred_type_name(name) => {
            diags.push(ThirDiagnostic::new(
                ERR_E_TYP_PUB_ANNOTATION_REQUIRED,
                span,
                format!("omitted type `{name}` is forbidden on public/port boundary in {context}"),
                vec![
                    format!("checking boundary type annotation in {context}"),
                    "zero-annotation inference is restricted to private/internal items".to_string(),
                ],
                "Provide an explicit concrete type annotation on this boundary signature."
                    .to_string(),
            ));
        }
        Type::Generic { args, .. } => {
            for arg in args {
                reject_inferred_on_boundary(arg, span, context, diags);
            }
        }
        Type::Fn { params, ret } => {
            for param in params {
                reject_inferred_on_boundary(param, span, context, diags);
            }
            reject_inferred_on_boundary(ret, span, context, diags);
        }
        Type::Int | Type::Bool | Type::Named(_) => {}
    }
}

/// Returns `true` when `ty` is or recursively contains an omitted / inferred
/// placeholder (`Ty::Named("_" | "Inferred", [])`).
pub(super) fn ty_contains_inferred(ty: &Ty) -> bool {
    match ty {
        Ty::Named(name, args) => {
            (args.is_empty() && is_inferred_type_name(name))
                || args.iter().any(ty_contains_inferred)
        }
        Ty::Fn { params, ret, .. } => {
            params.iter().any(ty_contains_inferred) || ty_contains_inferred(ret)
        }
        Ty::Tuple(elems) => elems.iter().any(ty_contains_inferred),
        Ty::Int | Ty::Bool | Ty::Str | Ty::Decimal(_) | Ty::Unit | Ty::Var(_) => false,
    }
}

/// Returns `true` when a call target name is a built-in `Outcome` constructor
/// (`Outcome::Ok`, `Outcome::Fail`, `Outcome::Cancel`, or `Outcome::Halt`).
pub(super) fn is_outcome_ctor_name(name: &str) -> bool {
    matches!(
        name,
        "Outcome::Ok" | "Outcome::Fail" | "Outcome::Cancel" | "Outcome::Halt"
    )
}

/// Returns `true` when a call target name is a leading-dot shorthand variant
/// constructor such as `.InvalidAmount` (from ADR-074 `check ... else .Variant(...)`).
pub(super) fn is_dot_variant_ctor_name(name: &str) -> bool {
    name.starts_with('.') && name.len() > 1
}

/// Detects whether a block contains an implicit `Outcome`-lifting construct:
/// `check cond else .Variant(...)` (desugared to `return Outcome::Fail(...)`),
/// any `Outcome::Fail`/`Cancel`/`Halt` call, or a `return` of an `Outcome::*`
/// or leading-dot `.Variant` expression.
pub(super) fn block_has_implicit_outcome_check(block: &Block) -> bool {
    for stmt in &block.stmts {
        let found = match stmt {
            Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Assign { value, .. } => {
                expr_has_implicit_outcome_check(value)
            }
            Stmt::Return { value, .. } => {
                is_implicit_outcome_return_expr(value) || expr_has_implicit_outcome_check(value)
            }
            Stmt::For {
                start, end, body, ..
            } => {
                expr_has_implicit_outcome_check(start)
                    || expr_has_implicit_outcome_check(end)
                    || block_has_implicit_outcome_check(body)
            }
            Stmt::Expr { expr, .. } => expr_has_implicit_outcome_check(expr),
        };
        if found {
            return true;
        }
    }
    block
        .tail
        .as_ref()
        .is_some_and(|tail| expr_has_implicit_outcome_check(tail))
}

fn is_implicit_outcome_return_expr(expr: &Expr) -> bool {
    match expr {
        Expr::Call { name, .. } => is_outcome_ctor_name(name) || is_dot_variant_ctor_name(name),
        Expr::EnumVariant { enum_name, .. } => enum_name == "_",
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
        | Expr::Perform { .. }
        | Expr::RecordLit { .. }
        | Expr::FieldAccess { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => false,
    }
}

fn expr_has_implicit_outcome_check(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => expr_has_implicit_outcome_check(inner),
        Expr::BinOp { lhs, rhs, .. } => {
            expr_has_implicit_outcome_check(lhs) || expr_has_implicit_outcome_check(rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_has_implicit_outcome_check(cond)
                || expr_has_implicit_outcome_check(then_expr)
                || expr_has_implicit_outcome_check(else_expr)
        }
        Expr::Call { name, args } => {
            matches!(
                name.as_str(),
                "Outcome::Fail" | "Outcome::Cancel" | "Outcome::Halt"
            ) || args.iter().any(expr_has_implicit_outcome_check)
        }
        Expr::Perform { args, .. } => args.iter().any(expr_has_implicit_outcome_check),
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, fexpr)| expr_has_implicit_outcome_check(fexpr)),
        Expr::FieldAccess { target, .. } => expr_has_implicit_outcome_check(target),
        Expr::Match { scrutinee, arms } => {
            expr_has_implicit_outcome_check(scrutinee)
                || arms
                    .iter()
                    .any(|arm| expr_has_implicit_outcome_check(&arm.body))
        }
        Expr::Block(block) => block_has_implicit_outcome_check(block),
    }
}

// ============================================================================
// Deterministic Collection & Type Validation Helpers
// ============================================================================

fn is_banned_nondeterministic_collection(name: &str) -> bool {
    matches!(
        name,
        "HashMap" | "HashSet" | "LinkedHashMap" | "IndexMap" | "DashMap"
    )
}

fn is_banned_float_type(name: &str) -> bool {
    matches!(name, "f32" | "f64" | "Float" | "Float32" | "Float64")
}

pub(super) fn is_forbidden_runtime_type_inspect(name: &str) -> bool {
    matches!(
        name,
        "typeof" | "instanceof" | "type_id" | "type_name_of_val" | "is_instance"
    )
}

pub(super) fn merge_final_paradigm_diagnostics(program: &Program, diags: &mut Vec<ThirDiagnostic>) {
    let mut seen: BTreeSet<(String, usize, usize)> = diags
        .iter()
        .map(|d| (d.code.clone(), d.span.line, d.span.col))
        .collect();
    for pdiag in crate::unified_paradigm_checker::check_hir_with_final_paradigm("<hir>", program) {
        let code = pdiag.code.full_code();
        let line = (pdiag.span.line as usize).max(1);
        let col = (pdiag.span.col as usize).max(1);
        if seen.insert((code.clone(), line, col)) {
            let fix_hint = pdiag.fix_hint.map(|h| h.summary).unwrap_or_else(|| {
                "Fix the paradigm or type violation at the reported span.".to_string()
            });
            diags.push(ThirDiagnostic::new(
                code,
                Span::new(0, 0, line, col),
                pdiag.message,
                vec!["Stage 3 native HIR -> FinalParadigmChecker bridge".to_string()],
                fix_hint,
            ));
        }
    }
}

/// Runs [`crate::unified_paradigm_checker::check_hir_with_final_paradigm`] on a
/// P-1 lowered [`Program`] and merges deduplicated MVS-2A paradigm diagnostics
/// (`E-PAR-*` and `E-TYP-RUNTIME-TYPE-INSPECT`) into the P-1 Stage 3 diagnostic
/// stream (`OPEN_GAPS.md §3.6` single source of truth).
pub(super) fn merge_p1_final_paradigm_diagnostics(program: &Program, diags: &mut Vec<String>) {
    let mut seen: BTreeSet<(String, usize, usize)> = BTreeSet::new();
    for pdiag in crate::unified_paradigm_checker::check_hir_with_final_paradigm("<p1-hir>", program)
    {
        let code = pdiag.code.full_code();
        if !code.starts_with(ERR_PREFIX_E_PAR) && code != ERR_E_TYP_RUNTIME_TYPE_INSPECT {
            continue;
        }
        let line = (pdiag.span.line as usize).max(1);
        let col = (pdiag.span.col as usize).max(1);
        if seen.insert((code.clone(), line, col)) {
            let formatted = format!("[{code}] line {line}, col {col}: {}", pdiag.message);
            if !diags.iter().any(|existing| existing == &formatted) {
                diags.push(formatted);
            }
        }
    }
}

pub(super) fn validate_ast_type(
    ty: &Type,
    span: Span,
    context: &str,
    record_table: &BTreeMap<String, &RecordDecl>,
    enum_table: &BTreeMap<String, &EnumDecl>,
    type_params: &BTreeSet<String>,
    diags: &mut Vec<ThirDiagnostic>,
) {
    match ty {
        Type::Int | Type::Bool => {}
        Type::Named(name) => {
            if is_inferred_type_name(name) {
                return;
            }
            if is_banned_float_type(name) {
                diags.push(ThirDiagnostic::new(
                    ERR_E_TYP_NO_FLOAT,
                    span,
                    format!("floating-point type `{name}` is forbidden in {context}"),
                    vec![
                        format!("checking type `{name}` in {context}"),
                        "Gift v1.0 forbids IEEE-754 floating-point types for bit-exact determinism"
                            .to_string(),
                    ],
                    "Replace floating-point types with `Int` or fixed-point decimal literals (`...d`)."
                        .to_string(),
                ));
            } else if is_banned_nondeterministic_collection(name) {
                let replacement = if name.contains("Set") {
                    "BTreeSet"
                } else {
                    "BTreeMap"
                };
                diags.push(ThirDiagnostic::new(
                    ERR_E_COL_NONDETERMINISTIC,
                    span,
                    format!("non-deterministic collection `{name}` is forbidden in {context}"),
                    vec![
                        format!("checking collection type `{name}` in {context}"),
                        "hash-based collections have randomized iteration order".to_string(),
                    ],
                    format!("Replace `{name}` with deterministic `{replacement}`."),
                ));
            } else if matches!(
                name.as_str(),
                "BTreeMap" | "BTreeSet" | "Vec" | "Option" | "Result"
            ) {
                diags.push(ThirDiagnostic::new(
                    ERR_E_COL_INVALID_TYPE,
                    span,
                    format!(
                        "collection `{name}` in {context} is missing required type argument(s)"
                    ),
                    vec![
                        format!("checking generic collection `{name}` in {context}"),
                        format!("`{name}` cannot be used without explicit type parameters"),
                    ],
                    "Supply explicit type arguments, e.g., `BTreeMap<K, V>` or `BTreeSet<K>`."
                        .to_string(),
                ));
            }
        }
        Type::Generic { name, args } => {
            if is_banned_nondeterministic_collection(name) {
                let replacement = if name.contains("Set") {
                    "BTreeSet<K>"
                } else {
                    "BTreeMap<K, V>"
                };
                diags.push(ThirDiagnostic::new(
                    ERR_E_COL_NONDETERMINISTIC,
                    span,
                    format!(
                        "non-deterministic collection `{}` is forbidden in {context}",
                        ty.to_gift_string()
                    ),
                    vec![
                        format!(
                            "checking generic collection `{}` in {context}",
                            ty.to_gift_string()
                        ),
                        "hash-based collections break deterministic replay".to_string(),
                    ],
                    format!("Replace `{name}` with deterministic `{replacement}`."),
                ));
                return;
            }

            match name.as_str() {
                "BTreeMap" => {
                    if let [key_ty, val_ty] = args.as_slice() {
                        let mut visiting = BTreeSet::new();
                        if let Err(reason) = check_btree_key_ord(
                            key_ty,
                            record_table,
                            enum_table,
                            type_params,
                            &mut visiting,
                        ) {
                            diags.push(ThirDiagnostic::new(
                                ERR_E_COL_KEY_NOT_ORD,
                                span,
                                format!(
                                    "`BTreeMap` key type `{}` in {context} does not satisfy deterministic total order (`Ord`): {reason}",
                                    key_ty.to_gift_string()
                                ),
                                vec![
                                    format!("checking `{}` in {context}", ty.to_gift_string()),
                                    format!("BTreeMap key type: `{}`", key_ty.to_gift_string()),
                                    format!("Ord verification failed: {reason}"),
                                ],
                                "Use a deterministic totally-ordered key type (`Int`, `Bool`, `String`, enum, or record of `Ord` fields)."
                                    .to_string(),
                            ));
                        }
                        validate_ast_type(
                            key_ty,
                            span,
                            &format!("key of `BTreeMap` in {context}"),
                            record_table,
                            enum_table,
                            type_params,
                            diags,
                        );
                        validate_ast_type(
                            val_ty,
                            span,
                            &format!("value of `BTreeMap` in {context}"),
                            record_table,
                            enum_table,
                            type_params,
                            diags,
                        );
                        return;
                    }
                    diags.push(ThirDiagnostic::new(
                        ERR_E_COL_INVALID_TYPE,
                        span,
                        format!(
                            "`BTreeMap` in {context} requires exactly 2 type arguments (key, value), found {}",
                            args.len()
                        ),
                        vec![
                            format!("checking `{}` in {context}", ty.to_gift_string()),
                            "expected `BTreeMap<K, V>` with 2 type arguments".to_string(),
                        ],
                        "Write `BTreeMap<K, V>` with both an ordered key type `K` and a value type `V`."
                            .to_string(),
                    ));
                }
                "BTreeSet" => {
                    if let [key_ty] = args.as_slice() {
                        let mut visiting = BTreeSet::new();
                        if let Err(reason) = check_btree_key_ord(
                            key_ty,
                            record_table,
                            enum_table,
                            type_params,
                            &mut visiting,
                        ) {
                            diags.push(ThirDiagnostic::new(
                                ERR_E_COL_KEY_NOT_ORD,
                                span,
                                format!(
                                    "`BTreeSet` element type `{}` in {context} does not satisfy deterministic total order (`Ord`): {reason}",
                                    key_ty.to_gift_string()
                                ),
                                vec![
                                    format!("checking `{}` in {context}", ty.to_gift_string()),
                                    format!("BTreeSet key type: `{}`", key_ty.to_gift_string()),
                                    format!("Ord verification failed: {reason}"),
                                ],
                                "Use a deterministic totally-ordered element type (`Int`, `Bool`, `String`, enum, or record of `Ord` fields)."
                                    .to_string(),
                            ));
                        }
                        validate_ast_type(
                            key_ty,
                            span,
                            &format!("element of `BTreeSet` in {context}"),
                            record_table,
                            enum_table,
                            type_params,
                            diags,
                        );
                        return;
                    }
                    diags.push(ThirDiagnostic::new(
                        ERR_E_COL_INVALID_TYPE,
                        span,
                        format!(
                            "`BTreeSet` in {context} requires exactly 1 key type argument, found {}",
                            args.len()
                        ),
                        vec![
                            format!("checking `{}` in {context}", ty.to_gift_string()),
                            "expected `BTreeSet<K>` with 1 type argument".to_string(),
                        ],
                        "Write `BTreeSet<K>` with a single ordered key type `K`.".to_string(),
                    ));
                }
                "Vec" | "Option" => {
                    if args.len() != 1 {
                        diags.push(ThirDiagnostic::new(
                            ERR_E_COL_INVALID_TYPE,
                            span,
                            format!(
                                "`{name}` in {context} requires exactly 1 type argument, found {}",
                                args.len()
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                format!("expected `{name}<T>` with 1 type argument"),
                            ],
                            format!("Pass exactly 1 type argument to `{name}<T>`."),
                        ));
                    }
                }
                "Result" => {
                    if args.len() != 2 {
                        diags.push(ThirDiagnostic::new(
                            ERR_E_COL_INVALID_TYPE,
                            span,
                            format!(
                                "`Result` in {context} requires exactly 2 type arguments (Ok, Err), found {}",
                                args.len()
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                "expected `Result<T, E>` with 2 type arguments".to_string(),
                            ],
                            "Write `Result<T, E>` with both success and error types.".to_string(),
                        ));
                    }
                }
                "Outcome" => {
                    if args.is_empty() || args.len() > 2 {
                        diags.push(ThirDiagnostic::new(
                            ERR_E_COL_INVALID_TYPE,
                            span,
                            format!(
                                "`Outcome` in {context} requires 1 or 2 type arguments (Ok, optional Err), found {}",
                                args.len()
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                "expected `Outcome<T>` or `Outcome<T, E>`".to_string(),
                            ],
                            "Write `Outcome<T>` or `Outcome<T, E>` with success type `T` (and optional error type `E`)."
                                .to_string(),
                        ));
                    }
                }
                "BoundedVec" => {
                    if args.is_empty() || args.len() > 2 {
                        diags.push(ThirDiagnostic::new(
                            ERR_E_COL_INVALID_TYPE,
                            span,
                            format!(
                                "`BoundedVec` in {context} requires 1 or 2 type arguments, found {}",
                                args.len()
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                "expected `BoundedVec<T>` or `BoundedVec<T, CAP>`".to_string(),
                            ],
                            "Supply element type `T` (and optional capacity bound) to `BoundedVec`."
                                .to_string(),
                        ));
                    }
                }
                other_generic => {
                    if !record_table.contains_key(other_generic)
                        && !enum_table.contains_key(other_generic)
                    {
                        diags.push(ThirDiagnostic::new(
                            ERR_E_TYP_UNKNOWN_TYPE,
                            span,
                            format!(
                                "unknown generic type `{other_generic}` in {context}"
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                format!("`{other_generic}` is not a built-in container or declared nominal type"),
                            ],
                            format!(
                                "Declare `type {other_generic} = ...;` or use a supported container (`BTreeMap`, `BTreeSet`, `Vec`, `Option`, `Result`, `Outcome`)."
                            ),
                        ));
                    }
                }
            }

            for arg in args {
                validate_ast_type(
                    arg,
                    span,
                    &format!("type argument of `{name}` in {context}"),
                    record_table,
                    enum_table,
                    type_params,
                    diags,
                );
            }
        }
        Type::Fn { params, ret } => {
            for param in params {
                validate_ast_type(
                    param,
                    span,
                    &format!("parameter type of `{}` in {context}", ty.to_gift_string()),
                    record_table,
                    enum_table,
                    type_params,
                    diags,
                );
            }
            validate_ast_type(
                ret,
                span,
                &format!("return type of `{}` in {context}", ty.to_gift_string()),
                record_table,
                enum_table,
                type_params,
                diags,
            );
        }
    }
}

fn check_btree_key_ord(
    ty: &Type,
    record_table: &BTreeMap<String, &RecordDecl>,
    enum_table: &BTreeMap<String, &EnumDecl>,
    type_params: &BTreeSet<String>,
    visiting: &mut BTreeSet<String>,
) -> Result<(), String> {
    match ty {
        Type::Int | Type::Bool => Ok(()),
        Type::Named(name) => {
            if is_inferred_type_name(name) {
                return Ok(());
            }
            if is_banned_float_type(name) {
                return Err(format!(
                    "floating-point type `{name}` has no total order (NaN)"
                ));
            }
            if is_banned_nondeterministic_collection(name) {
                return Err(format!(
                    "non-deterministic collection `{name}` is not `Ord`"
                ));
            }
            if matches!(
                name.as_str(),
                "String" | "Text" | "Str" | "Unit" | "Decimal" | "Duration"
            ) || enum_table.contains_key(name)
                || type_params.contains(name)
            {
                return Ok(());
            }
            if let Some(&rec_decl) = record_table.get(name) {
                if !visiting.insert(name.clone()) {
                    return Ok(());
                }
                for field in &rec_decl.fields {
                    check_btree_key_ord(&field.ty, record_table, enum_table, type_params, visiting)
                        .map_err(|e| format!("field `{}` of record `{name}`: {e}", field.name))?;
                }
                visiting.remove(name);
                return Ok(());
            }
            Err(format!("unknown or unordered nominal type `{name}`"))
        }
        Type::Generic { name, args } => {
            if is_banned_nondeterministic_collection(name) {
                return Err(format!(
                    "non-deterministic collection `{name}` is not `Ord`"
                ));
            }
            if matches!(
                name.as_str(),
                "BTreeMap" | "BTreeSet" | "Vec" | "Option" | "Result" | "Outcome" | "BoundedVec"
            ) {
                for arg in args {
                    check_btree_key_ord(arg, record_table, enum_table, type_params, visiting)?;
                }
                Ok(())
            } else {
                Err(format!(
                    "generic type `{}` does not guarantee deterministic `Ord`",
                    ty.to_gift_string()
                ))
            }
        }
        Type::Fn { .. } => Err(format!(
            "function type `{}` does not implement deterministic `Ord`",
            ty.to_gift_string()
        )),
    }
}

// ============================================================================
// Effect Call-Chain Derivation Helpers
// ============================================================================

pub(super) fn format_fn_effect_label(row: &EffectRow) -> String {
    if row.is_pure() {
        "pure".to_string()
    } else {
        format!("with {}", join_effect_set(&row.concrete))
    }
}

fn format_decl_effect_label(decl: &FnDecl) -> String {
    if decl.effects.is_empty() {
        "pure".to_string()
    } else {
        format!("with {}", join_effect_set(&decl.effects))
    }
}

pub(super) fn build_call_effect_chain(
    caller_name: &str,
    caller_label: &str,
    first_callee: &str,
    target_effect: &str,
    fn_table: &BTreeMap<String, &FnDecl>,
    call_graph: &BTreeMap<String, Vec<EffectEdge>>,
) -> String {
    // Deterministic BFS from `first_callee` to find the shortest chain to
    // `Perform { effect_name == target_effect, op }` or a function declaring `target_effect`.
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<(String, Vec<String>)> = Vec::new();

    let first_step = if let Some(&decl) = fn_table.get(first_callee) {
        format!(
            "calls fn {} ({})",
            decl.name,
            format_decl_effect_label(decl)
        )
    } else {
        format!("calls fn {first_callee}")
    };
    visited.insert(first_callee.to_string());
    queue.push((first_callee.to_string(), vec![first_step]));

    let mut fallback_chain: Option<Vec<String>> = None;
    let mut head = 0usize;

    while let Some((curr_fn, path)) = queue.get(head).cloned() {
        head += 1;

        if let Some(edges) = call_graph.get(&curr_fn) {
            for edge in edges {
                if let EffectEdge::Perform { effect_name, op } = edge
                    && effect_name == target_effect
                {
                    let mut full = Vec::with_capacity(path.len() + 3);
                    full.push(format!("fn {caller_name} ({caller_label})"));
                    full.extend(path);
                    full.push(format!("performs {effect_name}.{op}"));
                    full.push(format!("effect {target_effect}"));
                    return full.join(" -> ");
                }
            }

            if fallback_chain.is_none()
                && let Some(&decl) = fn_table.get(&curr_fn)
                && decl.effects.contains(target_effect)
            {
                fallback_chain = Some(path.clone());
            }

            for edge in edges {
                if let EffectEdge::Call(next_callee) = edge
                    && let Some(&next_decl) = fn_table.get(next_callee)
                    && next_decl.effects.contains(target_effect)
                    && visited.insert(next_callee.clone())
                {
                    let mut next_path = path.clone();
                    next_path.push(format!(
                        "calls fn {} ({})",
                        next_decl.name,
                        format_decl_effect_label(next_decl)
                    ));
                    queue.push((next_callee.clone(), next_path));
                }
            }
        }
    }

    let mut full = Vec::new();
    full.push(format!("fn {caller_name} ({caller_label})"));
    if let Some(path) = fallback_chain {
        full.extend(path);
    } else if let Some(&decl) = fn_table.get(first_callee) {
        full.push(format!(
            "calls fn {} ({})",
            decl.name,
            format_decl_effect_label(decl)
        ));
    } else {
        full.push(format!("calls fn {first_callee}"));
    }
    full.push(format!("effect {target_effect}"));
    full.join(" -> ")
}

pub(super) fn collect_effect_edges_in_block(block: &Block, edges: &mut Vec<EffectEdge>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => collect_effect_edges_in_expr(value, edges),
            Stmt::For {
                start, end, body, ..
            } => {
                collect_effect_edges_in_expr(start, edges);
                collect_effect_edges_in_expr(end, edges);
                collect_effect_edges_in_block(body, edges);
            }
            Stmt::Expr { expr, .. } => collect_effect_edges_in_expr(expr, edges),
        }
    }
    if let Some(tail) = &block.tail {
        collect_effect_edges_in_expr(tail, edges);
    }
}

fn collect_effect_edges_in_expr(expr: &Expr, edges: &mut Vec<EffectEdge>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_effect_edges_in_expr(inner, edges),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_effect_edges_in_expr(lhs, edges);
            collect_effect_edges_in_expr(rhs, edges);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_effect_edges_in_expr(cond, edges);
            collect_effect_edges_in_expr(then_expr, edges);
            collect_effect_edges_in_expr(else_expr, edges);
        }
        Expr::Call { name, args } => {
            edges.push(EffectEdge::Call(name.clone()));
            for arg in args {
                collect_effect_edges_in_expr(arg, edges);
            }
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            edges.push(EffectEdge::Perform {
                effect_name: effect_name.clone(),
                op: op.clone(),
            });
            for arg in args {
                collect_effect_edges_in_expr(arg, edges);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                collect_effect_edges_in_expr(fexpr, edges);
            }
        }
        Expr::FieldAccess { target, .. } => collect_effect_edges_in_expr(target, edges),
        Expr::Match { scrutinee, arms } => {
            collect_effect_edges_in_expr(scrutinee, edges);
            for arm in arms {
                collect_effect_edges_in_expr(&arm.body, edges);
            }
        }
        Expr::Block(block) => collect_effect_edges_in_block(block, edges),
    }
}
