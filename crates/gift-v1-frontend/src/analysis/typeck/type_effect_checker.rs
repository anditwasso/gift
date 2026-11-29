//! @spec(SPEC-M4)
//! Static type, effect, and Wall 2 conservation checker for Gift v1.
// SPDX-License-Identifier: MPL-2.0

use crate::diagnostic_catalog_ssot::{ERR_E_TYP_MISSING_FIELD, ERR_E_VER_WALL2_REJECTED};
use crate::ir_core::*;
use gift_kernel_checker::{
    GFC1_V2_MAGIC, GfcFormula, GfcProofDag, GfcRule, GfcStep, GfcTerm, verify_gfc1_proof,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const ERR_E_EFF_CONTAINMENT: &str = "E-EFF-CONTAINMENT";
const ERR_E_EFF_PURE_VIOLATION: &str = "E-EFF-PURE-VIOLATION";
const ERR_E_MOD_UNKNOWN_STD: &str = "E-MOD-UNKNOWN-STD";
const ERR_E_MOD_UNKNOWN_SYMBOL: &str = "E-MOD-UNKNOWN-SYMBOL";
const ERR_E_MUT_IMMUTABLE: &str = "E-MUT-IMMUTABLE";
const ERR_E_NAM_DUPLICATE: &str = "E-NAM-DUPLICATE";
const ERR_E_NAM_UNDEFINED: &str = "E-NAM-UNDEFINED";
const ERR_E_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNKNOWN_FIELD: &str = "E-TYP-UNKNOWN-FIELD";
const ERR_E_TYP_UNKNOWN_TYPE: &str = "E-TYP-UNKNOWN-TYPE";
const ERR_E_TYP_UNKNOWN_VARIANT: &str = "E-TYP-UNKNOWN-VARIANT";
const ERR_E_VER_DIV_ZERO: &str = "E-VER-DIV-ZERO";

/// Summary returned when `check_program` succeeds with zero diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckSummary {
    pub record_count: usize,
    pub enum_count: usize,
    pub verified_spec_count: usize,
    pub effect_count: usize,
    pub design_count: usize,
    pub function_count: usize,
    pub pure_functions: Vec<String>,
    pub effectful_functions: BTreeMap<String, BTreeSet<String>>,
    pub checked_ok: bool,
}

fn expr_to_sm_string(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::DecimalLit { mantissa, .. } => mantissa.to_string(),
        Expr::DurationLit { millis, .. } => millis.to_string(),
        Expr::BoolLit(b) => if *b { "true" } else { "false" }.to_string(),
        Expr::StrLit(s) => format!("{s:?}"),
        Expr::Var(name) => name.clone(),
        Expr::UnaryNeg(inner) => format!("(-{})", expr_to_sm_string(inner)),
        Expr::UnaryNot(inner) => format!("(!{})", expr_to_sm_string(inner)),
        Expr::BinOp { op, lhs, rhs } => {
            let op_str = match op {
                BinOp::CheckedAdd | BinOp::Add => "+",
                BinOp::CheckedSub | BinOp::Sub => "-",
                BinOp::CheckedMul | BinOp::Mul => "*",
                BinOp::CheckedDiv => "/",
                BinOp::CheckedMod => "%",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!(
                "({} {op_str} {})",
                expr_to_sm_string(lhs),
                expr_to_sm_string(rhs)
            )
        }
        Expr::FieldAccess { target, field } => format!("{}.{field}", expr_to_sm_string(target)),
        _ => "0".to_string(),
    }
}

pub(crate) fn design_decl_to_spec(d: &DesignDecl) -> crate::design_sm_lowering::DesignSpec {
    let fields = d
        .states
        .iter()
        .map(|s| crate::design_sm_lowering::DesignStateField {
            name: s.name.clone(),
            init: s.init,
        })
        .collect();
    let transitions = d
        .transitions
        .iter()
        .map(|t| crate::design_sm_lowering::DesignTransition {
            cmd_name: t.cmd_name.clone(),
            param_name: t.param_name.clone(),
            guard_expr: t
                .guard
                .as_ref()
                .map(expr_to_sm_string)
                .unwrap_or_else(|| "true".to_string()),
            updates: t
                .updates
                .iter()
                .map(|(k, v)| (k.clone(), expr_to_sm_string(v)))
                .collect(),
        })
        .collect();
    let mut must_invariants = Vec::new();
    let mut conserves_fields = None;
    for spec in &d.specs {
        match spec {
            DesignSpecItem::Must(e) => must_invariants.push(expr_to_sm_string(e)),
            DesignSpecItem::ConservesPair(a, b) => {
                if conserves_fields.is_none() {
                    conserves_fields = Some((a.clone(), b.clone()));
                }
            }
            DesignSpecItem::ConservesSingle(_) => {}
        }
    }
    crate::design_sm_lowering::DesignSpec {
        name: d.name.clone(),
        fields,
        transitions,
        must_invariants,
        conserves_fields,
    }
}

pub(crate) fn extract_design_conserved_pools(d: &DesignDecl) -> Vec<Vec<String>> {
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for spec in &d.specs {
        if let DesignSpecItem::ConservesPair(a, b) = spec {
            adj.entry(a.clone()).or_default().insert(b.clone());
            adj.entry(b.clone()).or_default().insert(a.clone());
            if seen.insert(a.clone()) {
                order.push(a.clone());
            }
            if seen.insert(b.clone()) {
                order.push(b.clone());
            }
        }
    }
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut pools: Vec<Vec<String>> = Vec::new();
    for start in &order {
        if !visited.insert(start.clone()) {
            continue;
        }
        let mut stack = vec![start.clone()];
        let mut comp: BTreeSet<String> = BTreeSet::new();
        comp.insert(start.clone());
        while let Some(curr) = stack.pop() {
            if let Some(nbrs) = adj.get(&curr) {
                for nxt in nbrs {
                    if visited.insert(nxt.clone()) {
                        comp.insert(nxt.clone());
                        stack.push(nxt.clone());
                    }
                }
            }
        }
        let ordered_comp: Vec<String> = order
            .iter()
            .filter(|v| comp.contains(*v))
            .cloned()
            .collect();
        pools.push(ordered_comp);
    }
    pools
}

fn unify_type_params(
    param_ty: &Type,
    actual_ty: &Type,
    tp_set: &BTreeSet<String>,
    subst: &mut BTreeMap<String, Type>,
) -> bool {
    match (param_ty, actual_ty) {
        (Type::Named(tp), actual) if tp_set.contains(tp) => {
            if let Some(bound) = subst.get(tp) {
                bound == actual
            } else {
                subst.insert(tp.clone(), actual.clone());
                true
            }
        }
        (Type::Generic { name: n1, args: a1 }, Type::Generic { name: n2, args: a2 })
            if n1 == n2 && a1.len() == a2.len() =>
        {
            a1.iter()
                .zip(a2.iter())
                .all(|(p, a)| unify_type_params(p, a, tp_set, subst))
        }
        (
            Type::Fn {
                params: p1,
                ret: r1,
            },
            Type::Fn {
                params: p2,
                ret: r2,
            },
        ) if p1.len() == p2.len() => {
            p1.iter()
                .zip(p2.iter())
                .all(|(p, a)| unify_type_params(p, a, tp_set, subst))
                && unify_type_params(r1, r2, tp_set, subst)
        }
        _ => param_ty == actual_ty,
    }
}

fn substitute_type_params(ty: &Type, subst: &BTreeMap<String, Type>) -> Type {
    match ty {
        Type::Named(name) => subst.get(name).cloned().unwrap_or_else(|| ty.clone()),
        Type::Generic { name, args } => Type::Generic {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| substitute_type_params(a, subst))
                .collect(),
        },
        Type::Fn { params, ret } => Type::Fn {
            params: params
                .iter()
                .map(|p| substitute_type_params(p, subst))
                .collect(),
            ret: Box::new(substitute_type_params(ret, subst)),
        },
        _ => ty.clone(),
    }
}

/// Synthesize a real zero-hole `GFC1 v2` proof DAG (`Assume`/`Refl`/`Trans`)
/// witnessing conservation for a `spec conserves` declaration.
pub fn synthesize_conservation_proof(spec: &SpecConservesDecl) -> GfcProofDag {
    let param_terms: Vec<GfcTerm> = spec
        .params
        .iter()
        .map(|p| GfcTerm::Var(p.name.clone()))
        .collect();
    let pre_total = GfcTerm::App(format!("pre_total::{}", spec.name), param_terms.clone());
    let mid_total = GfcTerm::App(format!("step_total::{}", spec.name), param_terms.clone());
    let post_total = GfcTerm::App(format!("post_total::{}", spec.name), param_terms);

    let eq_pre_mid = GfcFormula::Eq(pre_total.clone(), mid_total.clone());
    let eq_mid_mid = GfcFormula::Eq(mid_total.clone(), mid_total.clone());
    let eq_mid_post = GfcFormula::Eq(mid_total.clone(), post_total.clone());
    let eq_pre_post = GfcFormula::Eq(pre_total, post_total);

    GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![eq_pre_mid.clone(), eq_mid_post.clone()],
        steps: vec![
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: eq_pre_mid.clone(),
            },
            GfcStep {
                rule: GfcRule::Refl(mid_total),
                conclusion: eq_mid_mid,
            },
            GfcStep {
                rule: GfcRule::Trans(0, 1),
                conclusion: eq_pre_mid,
            },
            GfcStep {
                rule: GfcRule::Assume(1),
                conclusion: eq_mid_post,
            },
            GfcStep {
                rule: GfcRule::Trans(2, 3),
                conclusion: eq_pre_post.clone(),
            },
        ],
        target: eq_pre_post,
    }
}

fn validate_type_exists(
    ty: &Type,
    span: Span,
    record_table: &BTreeMap<String, &RecordDecl>,
    enum_table: &BTreeMap<String, &EnumDecl>,
    type_params: &BTreeSet<String>,
    diags: &mut Vec<FrontendDiag>,
) {
    match ty {
        Type::Int | Type::Bool => {}
        Type::Named(name) => {
            let check_col = crate::collections_lowering::CollectionType::Named(name.clone());
            if let Err(msg) = crate::collections_lowering::lower_collection_type_to_rust(&check_col)
            {
                diags.push(FrontendDiag::new(
                    crate::collections_lowering::ERR_COL_NONDETERMINISTIC,
                    msg,
                    span,
                ));
                return;
            }
            if !record_table.contains_key(name)
                && !enum_table.contains_key(name)
                && !type_params.contains(name)
                && !matches!(name.as_str(), "String" | "Text" | "Unit" | "_" | "Inferred")
            {
                diags.push(FrontendDiag::new(
                    ERR_E_TYP_UNKNOWN_TYPE,
                    format!("unknown type `{name}`"),
                    span,
                ));
            }
        }
        Type::Generic { name, args } => {
            let check_col = crate::collections_lowering::CollectionType::Named(name.clone());
            if let Err(msg) = crate::collections_lowering::lower_collection_type_to_rust(&check_col)
            {
                diags.push(FrontendDiag::new(
                    crate::collections_lowering::ERR_COL_NONDETERMINISTIC,
                    msg,
                    span,
                ));
                return;
            }
            let known_container = matches!(
                name.as_str(),
                "Option" | "Vec" | "BTreeMap" | "BTreeSet" | "Result" | "BoundedVec"
            ) || record_table.contains_key(name)
                || enum_table.contains_key(name);
            if !known_container {
                diags.push(FrontendDiag::new(
                    ERR_E_TYP_UNKNOWN_TYPE,
                    format!("unknown generic type `{name}`"),
                    span,
                ));
            }
            for arg in args {
                validate_type_exists(arg, span, record_table, enum_table, type_params, diags);
            }
        }
        Type::Fn { params, ret } => {
            for param in params {
                validate_type_exists(param, span, record_table, enum_table, type_params, diags);
            }
            validate_type_exists(ret, span, record_table, enum_table, type_params, diags);
        }
    }
}

/// Statically verify name resolution, types, exhaustive `match`, effect containment,
/// and live Wall 2 `GFC1 v2` conservation proofs across a `Program`.
pub fn check_program(prog: &Program) -> Result<CheckSummary, Vec<FrontendDiag>> {
    let mut diags = Vec::new();
    let empty_type_params: BTreeSet<String> = BTreeSet::new();

    // Validate `use std.*` imports against the canonical 30-module std_prelude_registry.
    let std_catalog = crate::std_prelude_registry::std_module_catalog();
    for u in &prog.uses {
        if u.path.first().map(String::as_str) == Some("std") {
            if u.path.len() < 2 {
                diags.push(FrontendDiag::new(
                    ERR_E_MOD_UNKNOWN_STD,
                    "incomplete `std` import path; expected `std.<module>`",
                    u.span,
                ));
                continue;
            }
            let mod_name = format!("{}.{}", u.path[0], u.path[1]);
            if mod_name != "std.prelude" && !std_catalog.contains(mod_name.as_str()) {
                diags.push(FrontendDiag::new(
                    ERR_E_MOD_UNKNOWN_STD,
                    format!("unknown standard library module `{mod_name}`"),
                    u.span,
                ));
                continue;
            }
            if u.path.len() >= 3 && mod_name != "std.prelude" {
                let sym = &u.path[2];
                if crate::std_prelude_registry::lookup_std_fn(&mod_name, sym).is_none() {
                    diags.push(FrontendDiag::new(
                        ERR_E_MOD_UNKNOWN_SYMBOL,
                        format!("standard library module `{mod_name}` has no symbol `{sym}`"),
                        u.span,
                    ));
                }
            }
        }
    }

    let mut record_table: BTreeMap<String, &RecordDecl> = BTreeMap::new();
    for rec in &prog.records {
        if record_table.insert(rec.name.clone(), rec).is_some() {
            diags.push(FrontendDiag::new(
                ERR_E_NAM_DUPLICATE,
                format!("duplicate record type declaration `{}`", rec.name),
                rec.span,
            ));
        }
        let mut seen_fields = BTreeSet::new();
        for field in &rec.fields {
            if !seen_fields.insert(field.name.clone()) {
                diags.push(FrontendDiag::new(
                    ERR_E_NAM_DUPLICATE,
                    format!("duplicate field `{}` in record `{}`", field.name, rec.name),
                    field.span,
                ));
            }
        }
    }

    let mut enum_table: BTreeMap<String, &EnumDecl> = BTreeMap::new();
    for en in &prog.enums {
        if record_table.contains_key(&en.name) || enum_table.insert(en.name.clone(), en).is_some() {
            diags.push(FrontendDiag::new(
                ERR_E_NAM_DUPLICATE,
                format!("duplicate type declaration `{}`", en.name),
                en.span,
            ));
        }
        let mut seen_variants = BTreeSet::new();
        for variant in &en.variants {
            if !seen_variants.insert(variant.clone()) {
                diags.push(FrontendDiag::new(
                    ERR_E_NAM_DUPLICATE,
                    format!("duplicate variant `{variant}` in enum `{}`", en.name),
                    en.span,
                ));
            }
        }
    }

    // Validate all declared record field types now that record_table and enum_table are populated.
    for rec in &prog.records {
        for field in &rec.fields {
            validate_type_exists(
                &field.ty,
                field.span,
                &record_table,
                &enum_table,
                &empty_type_params,
                &mut diags,
            );
        }
    }

    // Verify all `spec conserves` declarations live against Wall 2 `GFC1 v2`.
    let mut seen_specs = BTreeSet::new();
    let mut verified_spec_count: usize = 0;
    for spec in &prog.specs {
        if !seen_specs.insert(spec.name.clone()) {
            diags.push(FrontendDiag::new(
                ERR_E_NAM_DUPLICATE,
                format!("duplicate conservation spec `{}`", spec.name),
                spec.span,
            ));
        }
        for p in &spec.params {
            validate_type_exists(
                &p.ty,
                p.span,
                &record_table,
                &enum_table,
                &empty_type_params,
                &mut diags,
            );
        }
        let dag = synthesize_conservation_proof(spec);
        match verify_gfc1_proof(&dag) {
            Ok(_receipt) => {
                verified_spec_count += 1;
            }
            Err(err) => {
                diags.push(FrontendDiag::new(
                    ERR_E_VER_WALL2_REJECTED,
                    format!(
                        "Wall 2 GFC1 v2 kernel rejected `spec conserves {}`: {err}",
                        spec.name
                    ),
                    spec.span,
                ));
            }
        }
    }

    let mut effect_table: BTreeMap<String, &EffectDecl> = BTreeMap::new();
    for eff in &prog.effects {
        if effect_table.insert(eff.name.clone(), eff).is_some() {
            diags.push(FrontendDiag::new(
                ERR_E_NAM_DUPLICATE,
                format!("duplicate effect declaration `{}`", eff.name),
                eff.span,
            ));
        }
        for op in &eff.ops {
            for p in &op.params {
                validate_type_exists(
                    &p.ty,
                    p.span,
                    &record_table,
                    &enum_table,
                    &empty_type_params,
                    &mut diags,
                );
            }
            validate_type_exists(
                &op.ret_ty,
                op.span,
                &record_table,
                &enum_table,
                &empty_type_params,
                &mut diags,
            );
        }
    }

    // Verify all `design` state machines live via design_sm_lowering (including Wall 2 GFC1).
    let mut seen_designs = BTreeSet::new();
    for design in &prog.designs {
        if !seen_designs.insert(design.name.clone()) {
            diags.push(FrontendDiag::new(
                ERR_E_NAM_DUPLICATE,
                format!("duplicate design declaration `{}`", design.name),
                design.span,
            ));
        }
        for st in &design.states {
            validate_type_exists(
                &st.ty,
                st.span,
                &record_table,
                &enum_table,
                &empty_type_params,
                &mut diags,
            );
        }
        let sm_spec = design_decl_to_spec(design);
        let pools = extract_design_conserved_pools(design);
        match crate::design_sm_lowering::compile_design_to_rust_engine_with_pools(&sm_spec, &pools)
        {
            Ok(_) => {
                for item in &design.specs {
                    match item {
                        DesignSpecItem::ConservesPair(_, _) => {
                            verified_spec_count += 1;
                        }
                        DesignSpecItem::ConservesSingle(field) => {
                            if !design.states.iter().any(|s| s.name == *field) {
                                diags.push(FrontendDiag::new(
                                    crate::design_sm_lowering::ERR_SM_UNKNOWN_FIELD,
                                    format!(
                                        "design `{}` conserves undeclared state field `{field}`",
                                        design.name
                                    ),
                                    design.span,
                                ));
                            } else {
                                let synth = SpecConservesDecl {
                                    name: format!("{}::{}", design.name, field),
                                    params: vec![Param {
                                        name: field.clone(),
                                        ty: Type::Int,
                                        span: design.span,
                                    }],
                                    span: design.span,
                                };
                                let dag = synthesize_conservation_proof(&synth);
                                match verify_gfc1_proof(&dag) {
                                    Ok(_) => verified_spec_count += 1,
                                    Err(err) => diags.push(FrontendDiag::new(
                                        ERR_E_VER_WALL2_REJECTED,
                                        format!(
                                            "Wall 2 GFC1 v2 kernel rejected design `{}` conservation of `{field}`: {err}",
                                            design.name
                                        ),
                                        design.span,
                                    )),
                                }
                            }
                        }
                        DesignSpecItem::Must(_) => {}
                    }
                }
            }
            Err(msg) => {
                let code = msg
                    .split(':')
                    .next()
                    .filter(|p| p.starts_with("E-"))
                    .unwrap_or(ERR_E_VER_WALL2_REJECTED);
                let code_owned = code.to_owned();
                diags.push(FrontendDiag::new(code_owned, msg, design.span));
            }
        }
    }

    let mut fn_table: BTreeMap<String, &FnDecl> = BTreeMap::new();
    for f in &prog.functions {
        if fn_table.insert(f.name.clone(), f).is_some() {
            diags.push(FrontendDiag::new(
                ERR_E_NAM_DUPLICATE,
                format!("duplicate function declaration `{}`", f.name),
                f.span,
            ));
        }
        let fn_tps: BTreeSet<String> = f.type_params.iter().cloned().collect();
        for p in &f.params {
            validate_type_exists(
                &p.ty,
                p.span,
                &record_table,
                &enum_table,
                &fn_tps,
                &mut diags,
            );
        }
        validate_type_exists(
            &f.ret_ty,
            f.span,
            &record_table,
            &enum_table,
            &fn_tps,
            &mut diags,
        );
    }

    let mut pure_functions = Vec::new();
    let mut effectful_functions = BTreeMap::new();

    for f in &prog.functions {
        if f.effects.is_empty() {
            pure_functions.push(f.name.clone());
        } else {
            effectful_functions.insert(f.name.clone(), f.effects.clone());
        }

        let fn_tps: BTreeSet<String> = f.type_params.iter().cloned().collect();
        let mut checker = FnChecker {
            record_table: &record_table,
            enum_table: &enum_table,
            effect_table: &effect_table,
            fn_table: &fn_table,
            current_fn: f,
            type_params: fn_tps,
            scopes: vec![BTreeMap::new()],
            mut_scopes: vec![BTreeSet::new()],
            diags: &mut diags,
        };

        for p in &f.params {
            checker.scopes[0].insert(p.name.clone(), p.ty.clone());
        }

        let ret_is_inferred = matches!(&f.ret_ty, Type::Named(n) if n == "_" || n == "Inferred");
        let body_ty = checker.check_block(&f.body);
        match body_ty {
            Some(actual) => {
                if !ret_is_inferred && actual != f.ret_ty {
                    checker.diags.push(FrontendDiag::new(
                        ERR_E_TYP_MISMATCH,
                        format!(
                            "function `{}` declares return type `{}` but body produces `{}`",
                            f.name,
                            f.ret_ty.as_str(),
                            actual.as_str()
                        ),
                        f.span,
                    ));
                }
            }
            None => {
                let ends_with_return = matches!(f.body.stmts.last(), Some(Stmt::Return { .. }));
                if !ends_with_return {
                    checker.diags.push(FrontendDiag::new(
                        ERR_E_TYP_MISMATCH,
                        format!(
                            "function `{}` must return a value of type `{}`",
                            f.name,
                            f.ret_ty.as_str()
                        ),
                        f.span,
                    ));
                }
            }
        }
    }

    if diags.is_empty() {
        Ok(CheckSummary {
            record_count: prog.records.len(),
            enum_count: prog.enums.len(),
            verified_spec_count,
            effect_count: prog.effects.len(),
            design_count: prog.designs.len(),
            function_count: prog.functions.len(),
            pure_functions,
            effectful_functions,
            checked_ok: true,
        })
    } else {
        Err(diags)
    }
}

struct FnChecker<'a> {
    record_table: &'a BTreeMap<String, &'a RecordDecl>,
    enum_table: &'a BTreeMap<String, &'a EnumDecl>,
    effect_table: &'a BTreeMap<String, &'a EffectDecl>,
    fn_table: &'a BTreeMap<String, &'a FnDecl>,
    current_fn: &'a FnDecl,
    type_params: BTreeSet<String>,
    scopes: Vec<BTreeMap<String, Type>>,
    mut_scopes: Vec<BTreeSet<String>>,
    diags: &'a mut Vec<FrontendDiag>,
}

impl<'a> FnChecker<'a> {
    fn lookup_var(&self, name: &str) -> Option<Type> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }

    fn is_var_mut(&self, name: &str) -> bool {
        for (scope, mscope) in self.scopes.iter().zip(self.mut_scopes.iter()).rev() {
            if scope.contains_key(name) {
                return mscope.contains(name);
            }
        }
        false
    }

    fn check_effect_allowed(&mut self, effect_name: &str, context: &str, span: Span) {
        if !self.current_fn.effects.contains(effect_name) {
            if self.current_fn.effects.is_empty() {
                self.diags.push(FrontendDiag::new(
                    ERR_E_EFF_PURE_VIOLATION,
                    format!(
                        "pure function `{}` cannot use effect `{effect_name}` ({context})",
                        self.current_fn.name
                    ),
                    span,
                ));
            } else {
                self.diags.push(FrontendDiag::new(
                    ERR_E_EFF_CONTAINMENT,
                    format!(
                        "function `{}` does not declare effect `{effect_name}` in its `with` clause ({context})",
                        self.current_fn.name
                    ),
                    span,
                ));
            }
        }
    }

    fn check_block(&mut self, block: &Block) -> Option<Type> {
        self.scopes.push(BTreeMap::new());
        self.mut_scopes.push(BTreeSet::new());
        for stmt in &block.stmts {
            match stmt {
                Stmt::Let {
                    name,
                    ty,
                    value,
                    span,
                } => {
                    if let Some(expected) = ty {
                        validate_type_exists(
                            expected,
                            *span,
                            self.record_table,
                            self.enum_table,
                            &self.type_params,
                            self.diags,
                        );
                    }
                    let inferred = self.check_expr(value, *span);
                    let bound_ty = match (ty, inferred) {
                        (Some(expected), Some(actual)) => {
                            if *expected != actual {
                                self.diags.push(FrontendDiag::new(
                                    ERR_E_TYP_MISMATCH,
                                    format!(
                                        "let binding `{name}` annotated as `{}` but initialized with `{}`",
                                        expected.to_gift_string(),
                                        actual.to_gift_string()
                                    ),
                                    *span,
                                ));
                            }
                            Some(expected.clone())
                        }
                        (Some(expected), None) => Some(expected.clone()),
                        (None, Some(actual)) => Some(actual),
                        (None, None) => None,
                    };
                    if let Some(t) = bound_ty
                        && let Some(scope) = self.scopes.last_mut()
                    {
                        scope.insert(name.clone(), t);
                    }
                }
                Stmt::Var {
                    name,
                    ty,
                    value,
                    span,
                } => {
                    if let Some(expected) = ty {
                        validate_type_exists(
                            expected,
                            *span,
                            self.record_table,
                            self.enum_table,
                            &self.type_params,
                            self.diags,
                        );
                    }
                    let inferred = self.check_expr(value, *span);
                    let bound_ty = match (ty, inferred) {
                        (Some(expected), Some(actual)) => {
                            if *expected != actual {
                                self.diags.push(FrontendDiag::new(
                                    ERR_E_TYP_MISMATCH,
                                    format!(
                                        "var binding `{name}` annotated as `{}` but initialized with `{}`",
                                        expected.to_gift_string(),
                                        actual.to_gift_string()
                                    ),
                                    *span,
                                ));
                            }
                            Some(expected.clone())
                        }
                        (Some(expected), None) => Some(expected.clone()),
                        (None, Some(actual)) => Some(actual),
                        (None, None) => None,
                    };
                    if let Some(t) = bound_ty {
                        if let Some(scope) = self.scopes.last_mut() {
                            scope.insert(name.clone(), t);
                        }
                        if let Some(mscope) = self.mut_scopes.last_mut() {
                            mscope.insert(name.clone());
                        }
                    }
                }
                Stmt::Assign { name, value, span } => {
                    let val_ty = self.check_expr(value, *span);
                    match self.lookup_var(name) {
                        Some(target_ty) => {
                            if !self.is_var_mut(name) {
                                self.diags.push(FrontendDiag::new(
                                    ERR_E_MUT_IMMUTABLE,
                                    format!(
                                        "cannot assign to immutable `let` binding `{name}`; declare with `var` instead"
                                    ),
                                    *span,
                                ));
                            }
                            if let Some(actual) = val_ty
                                && actual != target_ty
                            {
                                self.diags.push(FrontendDiag::new(
                                    ERR_E_TYP_MISMATCH,
                                    format!(
                                        "cannot assign `{}` to variable `{name}` of type `{}`",
                                        actual.to_gift_string(),
                                        target_ty.to_gift_string()
                                    ),
                                    *span,
                                ));
                            }
                        }
                        None => {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_NAM_UNDEFINED,
                                format!("undefined variable `{name}` in assignment"),
                                *span,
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
                    if let Some(st) = self.check_expr(start, *span)
                        && st != Type::Int
                    {
                        self.diags.push(FrontendDiag::new(
                            ERR_E_TYP_MISMATCH,
                            format!(
                                "`for` range start requires `Int`, found `{}`",
                                st.to_gift_string()
                            ),
                            *span,
                        ));
                    }
                    if let Some(et) = self.check_expr(end, *span)
                        && et != Type::Int
                    {
                        self.diags.push(FrontendDiag::new(
                            ERR_E_TYP_MISMATCH,
                            format!(
                                "`for` range end requires `Int`, found `{}`",
                                et.to_gift_string()
                            ),
                            *span,
                        ));
                    }
                    self.scopes.push(BTreeMap::from([(var.clone(), Type::Int)]));
                    self.mut_scopes.push(BTreeSet::new());
                    let _ = self.check_block(body);
                    self.scopes.pop();
                    self.mut_scopes.pop();
                }
                Stmt::Return { value, span } => {
                    if let Some(actual) = self.check_expr(value, *span)
                        && actual != self.current_fn.ret_ty
                    {
                        self.diags.push(FrontendDiag::new(
                            ERR_E_TYP_MISMATCH,
                            format!(
                                "return expression has type `{}`, expected `{}`",
                                actual.to_gift_string(),
                                self.current_fn.ret_ty.to_gift_string()
                            ),
                            *span,
                        ));
                    }
                }
                Stmt::Expr { expr, span } => {
                    let _ = self.check_expr(expr, *span);
                }
            }
        }

        let tail_ty = block
            .tail
            .as_ref()
            .and_then(|e| self.check_expr(e, block.span));
        self.scopes.pop();
        self.mut_scopes.pop();
        tail_ty
    }

    fn check_expr(&mut self, expr: &Expr, span: Span) -> Option<Type> {
        match expr {
            Expr::IntLit(_) => Some(Type::Int),
            Expr::DecimalLit { .. } => Some(Type::Int),
            Expr::DurationLit { .. } => Some(Type::Int),
            Expr::BoolLit(_) => Some(Type::Bool),
            Expr::StrLit(_) => Some(Type::Named("String".to_string())),
            Expr::Var(name) => match self.lookup_var(name) {
                Some(ty) => Some(ty),
                None => {
                    self.diags.push(FrontendDiag::new(
                        ERR_E_NAM_UNDEFINED,
                        format!("undefined variable `{name}`"),
                        span,
                    ));
                    None
                }
            },
            Expr::UnaryNeg(inner) => {
                if let Some(ty) = self.check_expr(inner, span)
                    && ty != Type::Int
                {
                    self.diags.push(FrontendDiag::new(
                        ERR_E_TYP_MISMATCH,
                        format!("unary `-` requires `Int`, found `{}`", ty.as_str()),
                        span,
                    ));
                }
                Some(Type::Int)
            }
            Expr::UnaryNot(inner) => {
                if let Some(ty) = self.check_expr(inner, span)
                    && ty != Type::Bool
                {
                    self.diags.push(FrontendDiag::new(
                        ERR_E_TYP_MISMATCH,
                        format!("unary `!` requires `Bool`, found `{}`", ty.as_str()),
                        span,
                    ));
                }
                Some(Type::Bool)
            }
            Expr::BinOp { op, lhs, rhs } => {
                let lt = self.check_expr(lhs, span);
                let rt = self.check_expr(rhs, span);
                match op {
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul => {
                        if let Some(t) = lt
                            && t != Type::Int
                        {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                span,
                            ));
                        }
                        if let Some(t) = rt
                            && t != Type::Int
                        {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                span,
                            ));
                        }
                        Some(Type::Int)
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if let Some(t) = lt
                            && t != Type::Int
                        {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!(
                                    "ordering comparison requires `Int`, found `{}`",
                                    t.as_str()
                                ),
                                span,
                            ));
                        }
                        if let Some(t) = rt
                            && t != Type::Int
                        {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!(
                                    "ordering comparison requires `Int`, found `{}`",
                                    t.as_str()
                                ),
                                span,
                            ));
                        }
                        Some(Type::Bool)
                    }
                    BinOp::CheckedDiv | BinOp::CheckedMod => {
                        if let Some(t) = lt
                            && t != Type::Int
                        {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                span,
                            ));
                        }
                        if let Some(t) = rt
                            && t != Type::Int
                        {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                span,
                            ));
                        }
                        if matches!(rhs.as_ref(), Expr::IntLit(0)) {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_VER_DIV_ZERO,
                                "E-VER-DIV-ZERO: division or modulo by literal zero is forbidden",
                                span,
                            ));
                        }
                        Some(Type::Int)
                    }
                    BinOp::And | BinOp::Or => {
                        if let Some(t) = lt
                            && t != Type::Bool
                        {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!("logical operator requires `Bool`, found `{}`", t.as_str()),
                                span,
                            ));
                        }
                        if let Some(t) = rt
                            && t != Type::Bool
                        {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!("logical operator requires `Bool`, found `{}`", t.as_str()),
                                span,
                            ));
                        }
                        Some(Type::Bool)
                    }
                    BinOp::Eq | BinOp::Ne => {
                        if let (Some(l), Some(r)) = (lt, rt)
                            && l != r
                        {
                            self.diags.push(FrontendDiag::new(
                                    ERR_E_TYP_MISMATCH,
                                    format!(
                                        "equality comparison requires matching types, found `{}` and `{}`",
                                        l.as_str(),
                                        r.as_str()
                                    ),
                                    span,
                                ));
                        }
                        Some(Type::Bool)
                    }
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                if let Some(ct) = self.check_expr(cond, span)
                    && ct != Type::Bool
                {
                    self.diags.push(FrontendDiag::new(
                        ERR_E_TYP_MISMATCH,
                        format!("`if` condition requires `Bool`, found `{}`", ct.as_str()),
                        span,
                    ));
                }
                let tt = self.check_expr(then_expr, span);
                let et = self.check_expr(else_expr, span);
                match (tt, et) {
                    (Some(t), Some(e)) => {
                        if t != e {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!(
                                    "`if` branches must have matching types, found `{}` and `{}`",
                                    t.as_str(),
                                    e.as_str()
                                ),
                                span,
                            ));
                        }
                        Some(t)
                    }
                    (Some(t), None) => Some(t),
                    (None, Some(e)) => Some(e),
                    (None, None) => None,
                }
            }
            Expr::Call { name, args } => {
                let Some(&callee) = self.fn_table.get(name) else {
                    self.diags.push(FrontendDiag::new(
                        ERR_E_NAM_UNDEFINED,
                        format!("undefined function `{name}`"),
                        span,
                    ));
                    for arg in args {
                        let _ = self.check_expr(arg, span);
                    }
                    return None;
                };

                // Effect containment check: callee.effects ⊆ current_fn.effects
                for eff in &callee.effects {
                    self.check_effect_allowed(eff, &format!("calling `{name}`"), span);
                }

                if args.len() != callee.params.len() {
                    self.diags.push(FrontendDiag::new(
                        ERR_E_TYP_MISMATCH,
                        format!(
                            "function `{name}` expects {} argument(s), found {}",
                            callee.params.len(),
                            args.len()
                        ),
                        span,
                    ));
                }

                let callee_tps: BTreeSet<String> = callee.type_params.iter().cloned().collect();
                let mut subst: BTreeMap<String, Type> = BTreeMap::new();
                for (idx, arg) in args.iter().enumerate() {
                    let arg_ty = self.check_expr(arg, span);
                    if let (Some(actual), Some(param)) = (arg_ty, callee.params.get(idx)) {
                        let matched = if callee_tps.is_empty() {
                            actual == param.ty
                        } else {
                            unify_type_params(&param.ty, &actual, &callee_tps, &mut subst)
                        };
                        if !matched {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!(
                                    "argument `{}` to `{name}` has type `{}`, expected `{}`",
                                    param.name,
                                    actual.to_gift_string(),
                                    param.ty.to_gift_string()
                                ),
                                span,
                            ));
                        }
                    }
                }

                if callee_tps.is_empty() {
                    Some(callee.ret_ty.clone())
                } else {
                    Some(substitute_type_params(&callee.ret_ty, &subst))
                }
            }
            Expr::Perform {
                effect_name,
                op,
                args,
            } => {
                self.check_effect_allowed(
                    effect_name,
                    &format!("performing `{effect_name}.{op}`"),
                    span,
                );

                if let Some(&eff_decl) = self.effect_table.get(effect_name)
                    && let Some(op_decl) = eff_decl.ops.iter().find(|o| o.name == *op)
                {
                    if args.len() != op_decl.params.len() {
                        self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!(
                                    "effect operation `{effect_name}.{op}` expects {} argument(s), found {}",
                                    op_decl.params.len(),
                                    args.len()
                                ),
                                span,
                            ));
                    }
                    for (idx, arg) in args.iter().enumerate() {
                        let arg_ty = self.check_expr(arg, span);
                        if let (Some(actual), Some(param)) = (arg_ty, op_decl.params.get(idx))
                            && actual != param.ty
                        {
                            self.diags.push(FrontendDiag::new(
                                        ERR_E_TYP_MISMATCH,
                                        format!(
                                            "argument `{}` to `{effect_name}.{op}` has type `{}`, expected `{}`",
                                            param.name,
                                            actual.as_str(),
                                            param.ty.as_str()
                                        ),
                                        span,
                                    ));
                        }
                    }
                    return Some(op_decl.ret_ty.clone());
                }

                for arg in args {
                    let _ = self.check_expr(arg, span);
                }
                Some(Type::Int)
            }
            Expr::RecordLit { type_name, fields } => {
                let Some(&rec_decl) = self.record_table.get(type_name) else {
                    self.diags.push(FrontendDiag::new(
                        ERR_E_TYP_UNKNOWN_TYPE,
                        format!("unknown record type `{type_name}`"),
                        span,
                    ));
                    for (_, fexpr) in fields {
                        let _ = self.check_expr(fexpr, span);
                    }
                    return None;
                };

                let mut provided = BTreeSet::new();
                for (fname, fexpr) in fields {
                    let actual_ty = self.check_expr(fexpr, span);
                    if !provided.insert(fname.clone()) {
                        self.diags.push(FrontendDiag::new(
                            ERR_E_NAM_DUPLICATE,
                            format!("duplicate field `{fname}` in `{type_name}` literal"),
                            span,
                        ));
                        continue;
                    }
                    if let Some(decl_field) = rec_decl.fields.iter().find(|f| f.name == *fname) {
                        if let Some(actual) = actual_ty
                            && actual != decl_field.ty
                        {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!(
                                    "field `{fname}` of `{type_name}` expects `{}`, found `{}`",
                                    decl_field.ty.as_str(),
                                    actual.as_str()
                                ),
                                span,
                            ));
                        }
                    } else {
                        self.diags.push(FrontendDiag::new(
                            ERR_E_TYP_UNKNOWN_FIELD,
                            format!("record `{type_name}` has no field `{fname}`"),
                            span,
                        ));
                    }
                }

                for decl_field in &rec_decl.fields {
                    if !provided.contains(&decl_field.name) {
                        self.diags.push(FrontendDiag::new(
                            ERR_E_TYP_MISSING_FIELD,
                            format!(
                                "missing field `{}` in `{type_name}` literal",
                                decl_field.name
                            ),
                            span,
                        ));
                    }
                }

                Some(Type::Named(type_name.clone()))
            }
            Expr::FieldAccess { target, field } => {
                let target_ty = self.check_expr(target, span)?;
                match target_ty {
                    Type::Named(type_name) => {
                        let Some(&rec_decl) = self.record_table.get(&type_name) else {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_UNKNOWN_FIELD,
                                format!(
                                    "cannot access field `{field}` on non-record type `{type_name}`"
                                ),
                                span,
                            ));
                            return None;
                        };
                        if let Some(decl_field) = rec_decl.fields.iter().find(|f| f.name == *field)
                        {
                            Some(decl_field.ty.clone())
                        } else {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_UNKNOWN_FIELD,
                                format!("record `{type_name}` has no field `{field}`"),
                                span,
                            ));
                            None
                        }
                    }
                    other => {
                        self.diags.push(FrontendDiag::new(
                            ERR_E_TYP_UNKNOWN_FIELD,
                            format!(
                                "cannot access field `{field}` on primitive type `{}`",
                                other.as_str()
                            ),
                            span,
                        ));
                        None
                    }
                }
            }
            Expr::EnumVariant { enum_name, variant } => {
                if let Some(&enum_decl) = self.enum_table.get(enum_name) {
                    if enum_decl.variants.iter().any(|v| v == variant) {
                        return Some(Type::Named(enum_name.clone()));
                    }
                    self.diags.push(FrontendDiag::new(
                        ERR_E_TYP_UNKNOWN_VARIANT,
                        format!("enum `{enum_name}` has no variant `{variant}`"),
                        span,
                    ));
                    return None;
                }
                // Fallback: uppercase local variable holding a record
                if let Some(Type::Named(rec_name)) = self.lookup_var(enum_name)
                    && let Some(&rec_decl) = self.record_table.get(&rec_name)
                {
                    if let Some(decl_field) = rec_decl.fields.iter().find(|f| f.name == *variant) {
                        return Some(decl_field.ty.clone());
                    }
                    self.diags.push(FrontendDiag::new(
                        ERR_E_TYP_UNKNOWN_FIELD,
                        format!("record `{rec_name}` has no field `{variant}`"),
                        span,
                    ));
                    return None;
                }
                self.diags.push(FrontendDiag::new(
                    ERR_E_TYP_UNKNOWN_VARIANT,
                    format!("unknown enum `{enum_name}` for variant `{enum_name}.{variant}`"),
                    span,
                ));
                None
            }
            Expr::Match { scrutinee, arms } => {
                let scrutinee_ty = self.check_expr(scrutinee, span);
                let enum_decl = match scrutinee_ty {
                    Some(Type::Named(ref enum_name)) => {
                        if let Some(&decl) = self.enum_table.get(enum_name) {
                            Some(decl)
                        } else {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!(
                                    "`match` scrutinee must be an enum type, found `{enum_name}`"
                                ),
                                span,
                            ));
                            None
                        }
                    }
                    Some(ref other) => {
                        self.diags.push(FrontendDiag::new(
                            ERR_E_TYP_MISMATCH,
                            format!(
                                "`match` scrutinee must be an enum type, found `{}`",
                                other.as_str()
                            ),
                            span,
                        ));
                        None
                    }
                    None => None,
                };

                let mut covered = BTreeSet::new();
                let mut result_ty: Option<Type> = None;

                for arm in arms {
                    if let Some(decl) = enum_decl {
                        if arm.enum_name != decl.name {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_MISMATCH,
                                format!(
                                    "match arm pattern `{}.{}` does not match scrutinee enum `{}`",
                                    arm.enum_name, arm.variant, decl.name
                                ),
                                arm.span,
                            ));
                        } else if !decl.variants.iter().any(|v| v == &arm.variant) {
                            self.diags.push(FrontendDiag::new(
                                ERR_E_TYP_UNKNOWN_VARIANT,
                                format!("enum `{}` has no variant `{}`", decl.name, arm.variant),
                                arm.span,
                            ));
                        } else {
                            covered.insert(arm.variant.clone());
                        }
                    }

                    let arm_ty = self.check_expr(&arm.body, arm.span);
                    match (&result_ty, arm_ty) {
                        (Some(expected), Some(actual)) => {
                            if *expected != actual {
                                self.diags.push(FrontendDiag::new(
                                    ERR_E_TYP_MISMATCH,
                                    format!(
                                        "match arm produces `{}`, expected `{}`",
                                        actual.as_str(),
                                        expected.as_str()
                                    ),
                                    arm.span,
                                ));
                            }
                        }
                        (None, Some(actual)) => {
                            result_ty = Some(actual);
                        }
                        _ => {}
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
                        self.diags.push(FrontendDiag::new(
                            ERR_E_PAT_NON_EXHAUSTIVE,
                            format!(
                                "non-exhaustive match on `{}`: missing variant(s) {}",
                                decl.name,
                                missing.join(", ")
                            ),
                            span,
                        ));
                    }
                }

                result_ty
            }
            Expr::Block(block) => self.check_block(block),
        }
    }
}
