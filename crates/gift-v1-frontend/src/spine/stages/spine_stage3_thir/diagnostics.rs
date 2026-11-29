//! @spec(SPEC-M4)
//! AST type lowering, generic call-edge collection, and diagnostic classification.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use crate::diagnostic_catalog_ssot::{
    ERR_E_COL_NONDETERMINISTIC, ERR_E_LIT_DURATION_NO_DAYS, ERR_E_TYP_MISSING_FIELD,
    ERR_E_TYP_NON_EXHAUSTIVE_MATCH, ERR_E_TYP_POLY_RECURSION, ERR_E_TYP_UNKNOWN_IDENT,
    ERR_E_VER_WALL2_REJECTED,
};

// Local Stage-3 THIR diagnostic codes not yet present in `diagnostic_catalog_ssot`.
pub(super) const ERR_E_CHK_FAILED: &str = "E-CHK-FAILED";
pub(super) const ERR_E_COH_AMBIGUOUS: &str = "E-COH-AMBIGUOUS";
pub(super) const ERR_E_COH_INCOMPLETE: &str = "E-COH-INCOMPLETE";
pub(super) const ERR_E_COH_ORPHAN: &str = "E-COH-ORPHAN";
pub(super) const ERR_E_COH_ORPHAN_IMPL: &str = "E-COH-ORPHAN-IMPL";
pub(super) const ERR_E_COH_OVERLAP: &str = "E-COH-OVERLAP";
pub(super) const ERR_E_COH_OVERLAP_IMPL: &str = "E-COH-OVERLAP-IMPL";
pub(super) const ERR_E_COH_UNKNOWN_METHOD: &str = "E-COH-UNKNOWN-METHOD";
pub(super) const ERR_E_COH_UNKNOWN_PROTOCOL: &str = "E-COH-UNKNOWN-PROTOCOL";
pub(super) const ERR_E_COL_BOUND_EXCEEDED: &str = "E-COL-BOUND-EXCEEDED";
pub(super) const ERR_E_COL_EMPTY_REDUCE: &str = "E-COL-EMPTY-REDUCE";
pub(super) const ERR_E_COL_INDEX_UNCHECKED: &str = "E-COL-INDEX-UNCHECKED";
pub(super) const ERR_E_COL_INVALID_TYPE: &str = "E-COL-INVALID-TYPE";
pub(super) const ERR_E_COL_KEY_NOT_ORD: &str = "E-COL-KEY-NOT-ORD";
pub(super) const ERR_E_COL_MUTATE_WHILE_ITER: &str = "E-COL-MUTATE-WHILE-ITER";
pub(super) const ERR_E_EFF_COHERENCE_ORPHAN: &str = "E-EFF-COHERENCE-ORPHAN";
pub(super) const ERR_E_EFF_COHERENCE_OVERLAP: &str = "E-EFF-COHERENCE-OVERLAP";
pub(super) const ERR_E_EFF_CONTAINMENT: &str = "E-EFF-CONTAINMENT";
pub(super) const ERR_E_EFF_DUPLICATE_HANDLER: &str = "E-EFF-DUPLICATE-HANDLER";
pub(super) const ERR_E_EFF_PURE_IO: &str = "E-EFF-PURE-IO";
pub(super) const ERR_E_EFF_PURE_VIOLATION: &str = "E-EFF-PURE-VIOLATION";
pub(super) const ERR_E_EFF_RESUME_TWICE: &str = "E-EFF-RESUME-TWICE";
pub(super) const ERR_E_EFF_UNHANDLED: &str = "E-EFF-UNHANDLED";
pub(super) const ERR_E_EFF_UNKNOWN_EFFECT: &str = "E-EFF-UNKNOWN-EFFECT";
pub(super) const ERR_E_EFF_UNKNOWN_OP: &str = "E-EFF-UNKNOWN-OP";
pub(super) const ERR_E_LIT_DECIMAL_INVALID: &str = "E-LIT-DECIMAL-INVALID";
pub(super) const ERR_E_LIT_DECIMAL_SCALE_MISMATCH: &str = "E-LIT-DECIMAL-SCALE-MISMATCH";
pub(super) const ERR_E_LIT_DURATION_INVALID: &str = "E-LIT-DURATION-INVALID";
pub(super) const ERR_E_LIT_INT_OVERFLOW: &str = "E-LIT-INT-OVERFLOW";
pub(super) const ERR_E_LIT_UNIT_MISMATCH: &str = "E-LIT-UNIT-MISMATCH";
pub(super) const ERR_E_LIT_ZERO_DIVISOR: &str = "E-LIT-ZERO-DIVISOR";
pub(super) const ERR_E_MOD_CYCLE: &str = "E-MOD-CYCLE";
pub(super) const ERR_E_MOD_IMPORT_CYCLE: &str = "E-MOD-IMPORT-CYCLE";
pub(super) const ERR_E_MOD_PRIVATE_ACCESS: &str = "E-MOD-PRIVATE-ACCESS";
pub(super) const ERR_E_MOD_UNKNOWN_ITEM: &str = "E-MOD-UNKNOWN-ITEM";
pub(super) const ERR_E_MOD_UNKNOWN_MODULE: &str = "E-MOD-UNKNOWN-MODULE";
pub(super) const ERR_E_MOD_UNKNOWN_STD: &str = "E-MOD-UNKNOWN-STD";
pub(super) const ERR_E_MOD_UNKNOWN_SYMBOL: &str = "E-MOD-UNKNOWN-SYMBOL";
pub(super) const ERR_E_MONO_ARITY: &str = "E-MONO-ARITY";
pub(super) const ERR_E_MONO_UNKNOWN_GENERIC: &str = "E-MONO-UNKNOWN-GENERIC";
pub(super) const ERR_E_MUT_IMMUTABLE: &str = "E-MUT-IMMUTABLE";
pub(super) const ERR_E_NAM_DUPLICATE: &str = "E-NAM-DUPLICATE";
pub(super) const ERR_E_NAM_UNDEFINED: &str = "E-NAM-UNDEFINED";
pub(super) const ERR_E_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";
pub(super) const ERR_E_PAT_NONEXHAUSTIVE: &str = "E-PAT-NONEXHAUSTIVE";
pub(super) const ERR_E_TYP_ARITY_MISMATCH: &str = "E-TYP-ARITY-MISMATCH";
pub(super) const ERR_E_TYP_FIELD_MISSING: &str = "E-TYP-FIELD-MISSING";
pub(super) const ERR_E_TYP_FIELD_UNKNOWN: &str = "E-TYP-FIELD-UNKNOWN";
pub(super) const ERR_E_TYP_HOST_LEAK: &str = "E-TYP-HOST-LEAK";
pub(super) const ERR_E_TYP_INFINITE_TYPE: &str = "E-TYP-INFINITE-TYPE";
pub(super) const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
pub(super) const ERR_E_TYP_NO_FLOAT: &str = "E-TYP-NO-FLOAT";
pub(super) const ERR_E_TYP_UNBOUND_VAR: &str = "E-TYP-UNBOUND-VAR";
pub(super) const ERR_E_TYP_UNKNOWN_FIELD: &str = "E-TYP-UNKNOWN-FIELD";
pub(super) const ERR_E_TYP_UNKNOWN_TYPE: &str = "E-TYP-UNKNOWN-TYPE";
pub(super) const ERR_E_TYP_UNKNOWN_VARIANT: &str = "E-TYP-UNKNOWN-VARIANT";
pub(super) const ERR_E_TYP_UNREACHABLE_ARM: &str = "E-TYP-UNREACHABLE-ARM";
pub(super) const ERR_E_TYP_UNTRUSTED_BYPASS: &str = "E-TYP-UNTRUSTED-BYPASS";
pub(super) const ERR_E_VER_CONSERVATION_VIOLATED: &str = "E-VER-CONSERVATION-VIOLATED";
pub(super) const ERR_E_VER_DIV_ZERO: &str = "E-VER-DIV-ZERO";
pub(super) const ERR_E_VER_MUST_VIOLATION: &str = "E-VER-MUST-VIOLATION";
pub(super) const ERR_E_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";

// ============================================================================
// Helper Functions
// ============================================================================

pub(super) fn lower_ast_type(ty: &Type, type_param_vars: &BTreeMap<String, u32>) -> Ty {
    match ty {
        Type::Int => Ty::Int,
        Type::Bool => Ty::Bool,
        Type::Named(name) => {
            if let Some(&var_id) = type_param_vars.get(name) {
                Ty::Var(var_id)
            } else {
                match name.as_str() {
                    "Int" => Ty::Int,
                    "Bool" => Ty::Bool,
                    "String" | "Text" | "Str" => Ty::Str,
                    "Unit" => Ty::Unit,
                    nominal => Ty::Named(nominal.to_string(), Vec::new()),
                }
            }
        }
        Type::Generic { name, args } => {
            let lowered_args: Vec<Ty> = args
                .iter()
                .map(|a| lower_ast_type(a, type_param_vars))
                .collect();
            Ty::Named(name.clone(), lowered_args)
        }
        Type::Fn { params, ret } => Ty::Fn {
            params: params
                .iter()
                .map(|p| lower_ast_type(p, type_param_vars))
                .collect(),
            ret: Box::new(lower_ast_type(ret, type_param_vars)),
            effects: BTreeSet::new(),
        },
    }
}

pub(super) fn ty_to_mono_str(ty: &Ty) -> String {
    match ty {
        Ty::Int => "i128".to_string(),
        Ty::Bool => "bool".to_string(),
        Ty::Str => "String".to_string(),
        Ty::Decimal(scale) => format!("Decimal<{scale}>"),
        Ty::Unit => "()".to_string(),
        Ty::Var(id) => format!("T{id}"),
        Ty::Fn { params, ret, .. } => {
            let ps: Vec<String> = params.iter().map(ty_to_mono_str).collect();
            format!("fn({}) -> {}", ps.join(", "), ty_to_mono_str(ret))
        }
        Ty::Named(name, args) => {
            if args.is_empty() {
                name.clone()
            } else {
                let inner: Vec<String> = args.iter().map(ty_to_mono_str).collect();
                format!("{name}<{}>", inner.join(", "))
            }
        }
        Ty::Tuple(elems) => {
            let inner: Vec<String> = elems.iter().map(ty_to_mono_str).collect();
            format!("({})", inner.join(", "))
        }
    }
}

pub(super) fn join_effect_set(effects: &BTreeSet<String>) -> String {
    effects.iter().cloned().collect::<Vec<String>>().join(" + ")
}

pub(super) fn collect_generic_call_edges(
    block: &Block,
    fn_table: &BTreeMap<String, &FnDecl>,
) -> Vec<GenericCallEdge> {
    let mut edges = Vec::new();
    collect_edges_in_block(block, fn_table, &mut edges);
    edges
}

fn collect_edges_in_block(
    block: &Block,
    fn_table: &BTreeMap<String, &FnDecl>,
    edges: &mut Vec<GenericCallEdge>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => collect_edges_in_expr(value, fn_table, edges),
            Stmt::For {
                start, end, body, ..
            } => {
                collect_edges_in_expr(start, fn_table, edges);
                collect_edges_in_expr(end, fn_table, edges);
                collect_edges_in_block(body, fn_table, edges);
            }
            Stmt::Expr { expr, .. } => collect_edges_in_expr(expr, fn_table, edges),
        }
    }
    if let Some(tail) = &block.tail {
        collect_edges_in_expr(tail, fn_table, edges);
    }
}

fn collect_edges_in_expr(
    expr: &Expr,
    fn_table: &BTreeMap<String, &FnDecl>,
    edges: &mut Vec<GenericCallEdge>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_edges_in_expr(inner, fn_table, edges)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_edges_in_expr(lhs, fn_table, edges);
            collect_edges_in_expr(rhs, fn_table, edges);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_edges_in_expr(cond, fn_table, edges);
            collect_edges_in_expr(then_expr, fn_table, edges);
            collect_edges_in_expr(else_expr, fn_table, edges);
        }
        Expr::Call { name, args } => {
            if let Some(&callee) = fn_table.get(name)
                && !callee.type_params.is_empty()
            {
                edges.push(GenericCallEdge {
                    callee: name.clone(),
                    type_arg_exprs: callee.type_params.clone(),
                });
            }
            for arg in args {
                collect_edges_in_expr(arg, fn_table, edges);
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                collect_edges_in_expr(arg, fn_table, edges);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                collect_edges_in_expr(fexpr, fn_table, edges);
            }
        }
        Expr::FieldAccess { target, .. } => collect_edges_in_expr(target, fn_table, edges),
        Expr::Match { scrutinee, arms } => {
            collect_edges_in_expr(scrutinee, fn_table, edges);
            for arm in arms {
                collect_edges_in_expr(&arm.body, fn_table, edges);
            }
        }
        Expr::Block(block) => collect_edges_in_block(block, fn_table, edges),
    }
}

pub(super) fn type_error_to_diag(
    err: &TypeError,
    span: Span,
    message: String,
    mut derivation: Vec<String>,
) -> ThirDiagnostic {
    derivation.push(format!("HM solver: {err}"));
    let fix_hint = match err {
        TypeError::InfiniteType { .. } => {
            "Break the cyclic type equation with an explicit nominal type annotation.".to_string()
        }
        TypeError::Mismatch {
            expected, found, ..
        } => {
            format!("Convert or update the expression from `{found}` to match `{expected}`.")
        }
        TypeError::TypeArityMismatch {
            type_name,
            expected,
            ..
        } => format!("Supply exactly {expected} type argument(s) to `{type_name}`."),
        TypeError::UnboundVar { name } => {
            format!("Bind `{name}` with `let {name} = ...;` or add it as a parameter.")
        }
        TypeError::UnknownType { name } => {
            format!("Declare `type {name} = ...;` before referencing it.")
        }
        TypeError::MissingField { type_name, field } => {
            format!("Add missing field `{field}` to `{type_name}`.")
        }
        TypeError::UnknownField { type_name, field } => {
            format!("Remove unknown field `{field}` from `{type_name}`.")
        }
    };
    ThirDiagnostic::new(err.code(), span, message, derivation, fix_hint)
}

pub(super) fn coherence_error_to_diag(err: &CoherenceError, span: Span) -> ThirDiagnostic {
    let (code, fix_hint) = match err {
        CoherenceError::PolyRecursionCycle { generic_name, .. } => (
            ERR_E_TYP_POLY_RECURSION,
            format!("Eliminate type-growing polymorphic recursion in `{generic_name}`."),
        ),
        CoherenceError::DuplicateImpl { protocol, .. } => (
            ERR_E_COH_OVERLAP,
            format!("Remove overlapping implementation of protocol `{protocol}`."),
        ),
        CoherenceError::MissingProtocolMethod {
            protocol,
            missing_methods,
            ..
        } => (
            ERR_E_COH_INCOMPLETE,
            format!(
                "Implement missing method(s) {} for protocol `{protocol}`.",
                missing_methods.join(", ")
            ),
        ),
        CoherenceError::OrphanImpl { protocol, .. } => (
            ERR_E_COH_ORPHAN,
            format!(
                "Define the impl for `{protocol}` in the crate that owns the protocol or target type."
            ),
        ),
        CoherenceError::AmbiguousMethodCall { method_name, .. } => (
            ERR_E_COH_AMBIGUOUS,
            format!("Qualify the call to `{method_name}` with its protocol name."),
        ),
        CoherenceError::UnknownProtocol { protocol } => (
            ERR_E_COH_UNKNOWN_PROTOCOL,
            format!("Declare protocol or effect `{protocol}` before implementing it."),
        ),
        CoherenceError::UnknownMethod { method_name, .. } => (
            ERR_E_COH_UNKNOWN_METHOD,
            format!("Check that method `{method_name}` is declared on the receiver protocol."),
        ),
        CoherenceError::UnknownGeneric { generic_name } => (
            ERR_E_MONO_UNKNOWN_GENERIC,
            format!("Declare generic item `{generic_name}` before instantiating it."),
        ),
        CoherenceError::ArityMismatch {
            generic_name,
            expected,
            ..
        } => (
            ERR_E_MONO_ARITY,
            format!("Pass {expected} type argument(s) to `{generic_name}`."),
        ),
    };
    ThirDiagnostic::new(
        code,
        span,
        err.to_string(),
        vec![format!("protocol/monomorphizer coherence check: {err}")],
        fix_hint,
    )
}

fn classify_frontend_diag(code: &str, message: &str, span: Span) -> (Vec<String>, String) {
    match code {
        // ---- E-TYP-* ----
        ERR_E_TYP_MISMATCH => (
            vec![
                "Stage 2->3 type checking: expected vs. inferred type unification failed".to_string(),
                format!("type mismatch detail: {message}"),
            ],
            "Align the expression type with the declared annotation or function signature.".to_string(),
        ),
        ERR_E_TYP_UNKNOWN_TYPE => (
            vec![
                "Stage 2->3 nominal type lookup failed in module type tables".to_string(),
                format!("unresolved type detail: {message}"),
            ],
            "Declare `type <Name> = ...;` or import the nominal type before referencing it.".to_string(),
        ),
        ERR_E_TYP_UNKNOWN_FIELD | ERR_E_TYP_FIELD_UNKNOWN => (
            vec![
                "Stage 2->3 record field projection/initialization check failed".to_string(),
                format!("unknown field detail: {message}"),
            ],
            "Check the record declaration for the exact field name or declare the field.".to_string(),
        ),
        ERR_E_TYP_MISSING_FIELD | ERR_E_TYP_FIELD_MISSING => (
            vec![
                "Stage 2->3 record literal completeness check failed".to_string(),
                format!("missing field detail: {message}"),
            ],
            "Initialize every declared field in the record literal.".to_string(),
        ),
        ERR_E_TYP_UNKNOWN_VARIANT => (
            vec![
                "Stage 2->3 enum variant lookup failed".to_string(),
                format!("unknown variant detail: {message}"),
            ],
            "Check the enum declaration for the exact variant name.".to_string(),
        ),
        ERR_E_TYP_ARITY_MISMATCH => (
            vec![
                "Stage 2->3 generic type-parameter arity check failed".to_string(),
                format!("arity mismatch detail: {message}"),
            ],
            "Supply the exact number of generic type arguments required by the declaration.".to_string(),
        ),
        ERR_E_TYP_INFINITE_TYPE => (
            vec![
                "Stage 2->3 HM occurs-check detected a cyclic type equation".to_string(),
                format!("infinite type detail: {message}"),
            ],
            "Break the recursive type cycle using an explicit nominal record or enum wrapper.".to_string(),
        ),
        ERR_E_TYP_POLY_RECURSION => (
            vec![
                "Stage 2->3 monomorphizer detected unbounded polymorphic recursion".to_string(),
                format!("polymorphic recursion detail: {message}"),
            ],
            "Ensure recursive generic calls do not wrap type parameters in growing constructors.".to_string(),
        ),
        ERR_E_TYP_UNBOUND_VAR | ERR_E_TYP_UNKNOWN_IDENT => (
            vec![
                "Stage 2->3 lexical identifier lookup failed".to_string(),
                format!("unbound identifier detail: {message}"),
            ],
            "Bind the identifier with `let`/`var` or add it to the function parameter list.".to_string(),
        ),
        ERR_E_TYP_NO_FLOAT => (
            vec![
                "Stage 2->3 determinism check rejected IEEE-754 floating-point type".to_string(),
                format!("forbidden float detail: {message}"),
            ],
            "Replace floating-point types with `Int` or fixed-point decimal literals (`...d`).".to_string(),
        ),
        ERR_E_TYP_NON_EXHAUSTIVE_MATCH => (
            vec![
                "Stage 2->3 match exhaustiveness proof found uncovered enum variants".to_string(),
                format!("missing variant detail: {message}"),
            ],
            "Add explicit match arms for every missing enum variant.".to_string(),
        ),
        ERR_E_TYP_UNREACHABLE_ARM => (
            vec![
                "Stage 2->3 match redundancy analysis found an unreachable arm".to_string(),
                format!("unreachable arm detail: {message}"),
            ],
            "Remove the duplicate or shadowed match arm.".to_string(),
        ),
        ERR_E_TYP_HOST_LEAK => (
            vec![
                "Stage 2->3 Zone C boundary check detected a host-only type leaking into pure code".to_string(),
                format!("host-leak detail: {message}"),
            ],
            "Keep host-bound types inside Zone C adapters and pass pure value types across the boundary.".to_string(),
        ),
        ERR_E_TYP_UNTRUSTED_BYPASS => (
            vec![
                "Stage 2->3 taint/IFC type gate rejected unvalidated untrusted input".to_string(),
                format!("untrusted bypass detail: {message}"),
            ],
            "Validate or sanitize the untrusted value before passing it to a trusted sink.".to_string(),
        ),

        // ---- E-EFF-* ----
        ERR_E_EFF_PURE_VIOLATION => (
            vec![
                "Stage 2->3 Rémy effect row check: pure function attempted an effectful action".to_string(),
                format!("pure violation detail: {message}"),
            ],
            "Add a `with <Effect>` clause to the function signature or remove the effectful call.".to_string(),
        ),
        ERR_E_EFF_PURE_IO => (
            vec![
                "Stage 2->3 pure-zone I/O gate rejected direct I/O in a pure function".to_string(),
                format!("pure I/O detail: {message}"),
            ],
            "Route I/O through a declared `effect` and annotate the function with `with <Effect>`.".to_string(),
        ),
        ERR_E_EFF_CONTAINMENT => (
            vec![
                "Stage 2->3 Rémy effect row containment check failed (required ⊈ declared)".to_string(),
                format!("containment detail: {message}"),
            ],
            "Add the missing effect(s) to the caller's `with` clause or handle them locally.".to_string(),
        ),
        ERR_E_EFF_UNHANDLED => (
            vec![
                "Stage 2->3 effect discharge check found an unhandled effect at program boundary".to_string(),
                format!("unhandled effect detail: {message}"),
            ],
            "Attach a handler for the effect or propagate it in the enclosing function's `with` clause.".to_string(),
        ),
        ERR_E_EFF_UNKNOWN_EFFECT => (
            vec![
                "Stage 2->3 effect registry lookup failed".to_string(),
                format!("unknown effect detail: {message}"),
            ],
            "Declare `effect <Name> { ... }` before referencing it in a `with` clause or operation.".to_string(),
        ),
        ERR_E_EFF_UNKNOWN_OP => (
            vec![
                "Stage 2->3 effect operation lookup failed".to_string(),
                format!("unknown operation detail: {message}"),
            ],
            "Declare the operation inside the target `effect` block or correct the operation name.".to_string(),
        ),
        ERR_E_EFF_COHERENCE_ORPHAN => (
            vec![
                "Stage 2->3 effect coherence orphan check failed".to_string(),
                format!("orphan effect handler detail: {message}"),
            ],
            "Define the effect implementation in the crate owning either the effect or target type.".to_string(),
        ),
        ERR_E_EFF_COHERENCE_OVERLAP => (
            vec![
                "Stage 2->3 effect coherence overlap check detected conflicting implementations".to_string(),
                format!("overlapping effect detail: {message}"),
            ],
            "Remove the duplicate/overlapping effect implementation so dispatch is unambiguous.".to_string(),
        ),
        ERR_E_EFF_DUPLICATE_HANDLER => (
            vec![
                "Stage 2->3 handler scope check detected duplicate handlers for the same effect".to_string(),
                format!("duplicate handler detail: {message}"),
            ],
            "Provide at most one handler per effect in the same handler block.".to_string(),
        ),
        ERR_E_EFF_RESUME_TWICE => (
            vec![
                "Stage 2->3 one-shot continuation linearity check detected multiple resumptions".to_string(),
                format!("multi-shot resume detail: {message}"),
            ],
            "Invoke `resume(...)` at most once along each control-flow path of the effect handler.".to_string(),
        ),

        // ---- E-COL-* ----
        ERR_E_COL_NONDETERMINISTIC => (
            vec![
                "Stage 2->3 deterministic collection gate rejected hash-based container".to_string(),
                format!("nondeterministic collection detail: {message}"),
            ],
            "Replace `HashMap`/`HashSet` with deterministic `BTreeMap`/`BTreeSet`.".to_string(),
        ),
        ERR_E_COL_INVALID_TYPE => (
            vec![
                "Stage 2->3 collection type well-formedness check failed".to_string(),
                format!("invalid collection type detail: {message}"),
            ],
            "Supply valid type arguments for the collection (e.g., `BTreeMap<K, V>`, `BTreeSet<K>`, `Vec<T>`).".to_string(),
        ),
        ERR_E_COL_KEY_NOT_ORD => (
            vec![
                "Stage 2->3 BTree key ordering proof failed: key type lacks deterministic total `Ord`".to_string(),
                format!("unordered key detail: {message}"),
            ],
            "Use a totally-ordered key type (`Int`, `Bool`, `String`, enum, or record of `Ord` fields).".to_string(),
        ),
        ERR_E_COL_BOUND_EXCEEDED => (
            vec![
                "Stage 2->3 bounded collection capacity proof failed".to_string(),
                format!("capacity bound detail: {message}"),
            ],
            "Increase the `@cap`/const-generic capacity bound or guard insertions with `try_push`.".to_string(),
        ),
        ERR_E_COL_EMPTY_REDUCE => (
            vec![
                "Stage 2->3 total collection reduction check rejected potentially empty input".to_string(),
                format!("empty reduce detail: {message}"),
            ],
            "Supply an explicit initial accumulator with `fold` or handle the empty `Option` case.".to_string(),
        ),
        ERR_E_COL_INDEX_UNCHECKED => (
            vec![
                "Stage 2->3 total indexing check rejected unchecked direct subscripting".to_string(),
                format!("unchecked index detail: {message}"),
            ],
            "Use `.get(index)` returning `Option<T>` or prove the index is in bounds.".to_string(),
        ),
        ERR_E_COL_MUTATE_WHILE_ITER => (
            vec![
                "Stage 2->3 borrow/aliasing check rejected mutating a collection during iteration".to_string(),
                format!("mutate-while-iter detail: {message}"),
            ],
            "Collect updates separately and apply them after the iteration loop finishes.".to_string(),
        ),

        // ---- E-LIT-* ----
        ERR_E_LIT_DECIMAL_INVALID => (
            vec![
                "Stage 2->3 fixed-point decimal literal validation failed".to_string(),
                format!("decimal literal detail: {message}"),
            ],
            "Format fixed-point decimals with digits and trailing `d` suffix (e.g., `12.50d`, scale <= 18).".to_string(),
        ),
        ERR_E_LIT_DECIMAL_SCALE_MISMATCH => (
            vec![
                "Stage 2->3 fixed-point decimal scale unification failed".to_string(),
                format!("decimal scale detail: {message}"),
            ],
            "Align both fixed-point decimal operands to the same fractional scale before combining them.".to_string(),
        ),
        ERR_E_LIT_DURATION_INVALID => (
            vec![
                "Stage 2->3 SI duration literal validation failed".to_string(),
                format!("duration literal detail: {message}"),
            ],
            "Use a non-negative integer duration with SI suffix `ms`, `s`, `m`, or `h`.".to_string(),
        ),
        ERR_E_LIT_DURATION_NO_DAYS => (
            vec![
                "Stage 2->3 SI duration literal check rejected ambiguous calendar day suffix `d`".to_string(),
                format!("duration days detail: {message}"),
            ],
            "Express durations in exact SI hours (`24h`), minutes (`m`), seconds (`s`), or milliseconds (`ms`).".to_string(),
        ),
        ERR_E_LIT_INT_OVERFLOW => (
            vec![
                "Stage 2->3 integer literal range check detected `i128` overflow".to_string(),
                format!("integer overflow detail: {message}"),
            ],
            "Ensure the integer literal fits within signed 128-bit `Int` bounds.".to_string(),
        ),
        ERR_E_LIT_UNIT_MISMATCH => (
            vec![
                "Stage 2->3 dimensional analysis rejected incompatible literal units".to_string(),
                format!("unit mismatch detail: {message}"),
            ],
            "Convert operands to matching physical or monetary units before applying the operator.".to_string(),
        ),
        ERR_E_LIT_ZERO_DIVISOR => (
            vec![
                "Stage 2->3 static zero-divisor proof rejected division by literal zero".to_string(),
                format!("zero divisor detail: {message}"),
            ],
            "Guard against zero divisors or replace the literal `0` divisor with a non-zero value.".to_string(),
        ),

        // ---- Other Frontend / Pattern / Naming / Module / Verification / Coherence ----
        ERR_E_PAT_NONEXHAUSTIVE | ERR_E_PAT_NON_EXHAUSTIVE => (
            vec![
                "Stage 2->3 pattern exhaustiveness check found uncovered enum variants".to_string(),
                format!("non-exhaustive match detail: {message}"),
            ],
            "Add match arms covering every declared variant of the scrutinee enum.".to_string(),
        ),
        ERR_E_NAM_UNDEFINED => (
            vec![
                "Stage 2->3 name resolution failed to locate symbol in scope".to_string(),
                format!("undefined symbol detail: {message}"),
            ],
            "Declare the variable, function, or type in scope or check its spelling.".to_string(),
        ),
        ERR_E_NAM_DUPLICATE => (
            vec![
                "Stage 2->3 uniqueness check detected a duplicate declaration".to_string(),
                format!("duplicate symbol detail: {message}"),
            ],
            "Rename or remove the duplicate declaration in the same scope.".to_string(),
        ),
        ERR_E_MUT_IMMUTABLE => (
            vec![
                "Stage 2->3 mutability check rejected assignment to an immutable `let` binding".to_string(),
                format!("immutability detail: {message}"),
            ],
            "Change `let` to `var` if the binding must be mutated, or return a new value.".to_string(),
        ),
        ERR_E_MOD_UNKNOWN_STD | ERR_E_MOD_UNKNOWN_SYMBOL | ERR_E_MOD_UNKNOWN_MODULE | ERR_E_MOD_UNKNOWN_ITEM => (
            vec![
                "Stage 2->3 module import resolution failed".to_string(),
                format!("import resolution detail: {message}"),
            ],
            "Verify the `use` module path and exported symbol name against `std` or workspace modules.".to_string(),
        ),
        ERR_E_MOD_CYCLE | ERR_E_MOD_IMPORT_CYCLE => (
            vec![
                "Stage 2->3 module dependency graph detected an import cycle".to_string(),
                format!("import cycle detail: {message}"),
            ],
            "Break the circular `use` dependency by extracting shared types into a lower-layer module.".to_string(),
        ),
        ERR_E_MOD_PRIVATE_ACCESS => (
            vec![
                "Stage 2->3 visibility check rejected access to a private item".to_string(),
                format!("visibility detail: {message}"),
            ],
            "Mark the referenced item public or access it through an exported module API.".to_string(),
        ),
        ERR_E_VER_DIV_ZERO => (
            vec![
                "Stage 2->3 static division-by-zero verification rejected zero divisor".to_string(),
                format!("zero divisor detail: {message}"),
            ],
            "Replace the literal `0` divisor with a non-zero `Int` or guard against zero before dividing.".to_string(),
        ),
        ERR_E_VER_WALL2_REJECTED | ERR_E_VER_CONSERVATION_VIOLATED | ERR_E_VER_NONNEG_VIOLATED | ERR_E_VER_MUST_VIOLATION => (
            vec![
                "Stage 2->3 Wall 2 conservation/invariant verification failed".to_string(),
                format!("verification detail: {message}"),
            ],
            "Strengthen transition guards (`when ...`) or fix state updates to preserve all `spec` invariants.".to_string(),
        ),
        ERR_E_COH_OVERLAP | ERR_E_COH_OVERLAP_IMPL => (
            vec![
                "Stage 2->3 protocol coherence check detected overlapping declarations".to_string(),
                format!("coherence overlap detail: {message}"),
            ],
            "Remove or disambiguate the overlapping protocol/type implementation.".to_string(),
        ),
        ERR_E_COH_ORPHAN | ERR_E_COH_ORPHAN_IMPL => (
            vec![
                "Stage 2->3 protocol coherence orphan rule violation".to_string(),
                format!("orphan impl detail: {message}"),
            ],
            "Place the implementation in the crate that defines the protocol or the target type.".to_string(),
        ),
        ERR_E_COH_INCOMPLETE | ERR_E_COH_AMBIGUOUS | ERR_E_COH_UNKNOWN_PROTOCOL | ERR_E_COH_UNKNOWN_METHOD => (
            vec![
                "Stage 2->3 protocol registry coherence check failed".to_string(),
                format!("protocol coherence detail: {message}"),
            ],
            "Ensure the protocol and all of its required operations are declared and unambiguously referenced.".to_string(),
        ),
        ERR_E_MONO_ARITY | ERR_E_MONO_UNKNOWN_GENERIC => (
            vec![
                "Stage 2->3 monomorphizer generic instantiation check failed".to_string(),
                format!("monomorphization detail: {message}"),
            ],
            "Match the generic declaration name and supply the exact required number of type arguments.".to_string(),
        ),
        ERR_E_CHK_FAILED => (
            vec![
                "Stage 2->3 static check aggregate failure".to_string(),
                format!("checker detail: {message}"),
            ],
            "Resolve the preceding static type, effect, and verification diagnostics.".to_string(),
        ),
        unclassified => {
            if unclassified.starts_with("E-TYP-") {
                (
                    vec![
                        format!("Stage 2->3 type system diagnostic `{unclassified}`"),
                        format!("detail: {message}"),
                    ],
                    format!(
                        "Fix the type constraint reported by `{unclassified}` at line {}, col {}.",
                        span.line, span.col
                    ),
                )
            } else if unclassified.starts_with("E-EFF-") {
                (
                    vec![
                        format!("Stage 2->3 effect system diagnostic `{unclassified}`"),
                        format!("detail: {message}"),
                    ],
                    format!(
                        "Update the `with` effect row or effect handler for `{unclassified}` at line {}, col {}.",
                        span.line, span.col
                    ),
                )
            } else if unclassified.starts_with("E-COL-") {
                (
                    vec![
                        format!("Stage 2->3 deterministic collection diagnostic `{unclassified}`"),
                        format!("detail: {message}"),
                    ],
                    format!(
                        "Use deterministic `BTreeMap`/`BTreeSet`/`Vec` with valid ordered types for `{unclassified}` at line {}, col {}.",
                        span.line, span.col
                    ),
                )
            } else if unclassified.starts_with("E-LIT-") {
                (
                    vec![
                        format!("Stage 2->3 literal/unit diagnostic `{unclassified}`"),
                        format!("detail: {message}"),
                    ],
                    format!(
                        "Correct the literal format, scale, or SI unit for `{unclassified}` at line {}, col {}.",
                        span.line, span.col
                    ),
                )
            } else {
                (
                    vec![
                        format!("Stage 2->3 frontend diagnostic `{unclassified}`"),
                        format!("detail: {message}"),
                    ],
                    format!(
                        "Resolve diagnostic `{unclassified}` at line {}, col {} based on the reported message.",
                        span.line, span.col
                    ),
                )
            }
        }
    }
}

pub(super) fn frontend_diag_to_thir(diag: FrontendDiag) -> ThirDiagnostic {
    let (derivation, fix_hint) = classify_frontend_diag(&diag.code, &diag.message, diag.span);
    ThirDiagnostic::new(diag.code, diag.span, diag.message, derivation, fix_hint)
}
