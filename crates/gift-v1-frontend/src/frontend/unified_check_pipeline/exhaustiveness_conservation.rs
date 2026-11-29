//! @spec(SPEC-M4) @adr(ADR-072, ADR-073)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::{BinOp, Block, DesignDecl, DesignSpecItem, Expr, FnDecl, Program, Stmt};

use super::collector::FindingCollector;

use crate::diagnostic_catalog_ssot::{
    ERR_E_CHK_NON_EXHAUSTIVE_MATCH, ERR_E_TYP_NON_EXHAUSTIVE_MATCH,
};
const ERR_TYP_UNREACHABLE_ARM: &str = "E-TYP-UNREACHABLE-ARM";
const ERR_VER_CONSERVATION_FAIL: &str = "E-VER-CONSERVATION-FAIL";

// ============================================================================
// Pass 6: Exhaustiveness & Conservation Spec Check
// ============================================================================

pub(super) fn check_exhaustiveness_and_conservation(
    prog: &Program,
    collector: &mut FindingCollector,
) {
    let mut enum_variants: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for en in &prog.enums {
        let variants: BTreeSet<String> = en.variants.iter().cloned().collect();
        enum_variants.insert(en.name.clone(), variants);
    }

    for func in &prog.functions {
        check_fn_match_exhaustiveness(func, &enum_variants, collector);
    }

    for spec in &prog.specs {
        if spec.params.len() < 3 {
            collector.push(
                ERR_VER_CONSERVATION_FAIL,
                spec.span.line.max(1),
                spec.span.col.max(1),
                format!(
                    "conservation spec `{}` requires at least 3 parameters (source, target, amount)",
                    spec.name
                ),
            );
        }
    }

    for design in &prog.designs {
        check_design_conservation(design, collector);
    }
}

fn check_fn_match_exhaustiveness(
    func: &FnDecl,
    enum_variants: &BTreeMap<String, BTreeSet<String>>,
    collector: &mut FindingCollector,
) {
    check_block_matches(&func.body, enum_variants, collector);
}

fn check_block_matches(
    block: &Block,
    enum_variants: &BTreeMap<String, BTreeSet<String>>,
    collector: &mut FindingCollector,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                check_expr_matches(value, enum_variants, collector);
            }
            Stmt::Expr { expr, .. } => check_expr_matches(expr, enum_variants, collector),
            Stmt::For {
                start, end, body, ..
            } => {
                check_expr_matches(start, enum_variants, collector);
                check_expr_matches(end, enum_variants, collector);
                check_block_matches(body, enum_variants, collector);
            }
        }
    }
    if let Some(ref tail) = block.tail {
        check_expr_matches(tail, enum_variants, collector);
    }
}

fn check_expr_matches(
    expr: &Expr,
    enum_variants: &BTreeMap<String, BTreeSet<String>>,
    collector: &mut FindingCollector,
) {
    match expr {
        Expr::Match { scrutinee, arms } => {
            check_expr_matches(scrutinee, enum_variants, collector);
            let mut seen_variants = BTreeSet::new();
            let mut matched_enum: Option<&str> = None;

            for arm in arms {
                if matched_enum.is_none() {
                    matched_enum = Some(arm.enum_name.as_str());
                }
                if !seen_variants.insert(arm.variant.clone()) {
                    collector.push(
                        ERR_TYP_UNREACHABLE_ARM,
                        arm.span.line.max(1),
                        arm.span.col.max(1),
                        format!(
                            "duplicate match arm `{}.{}` is unreachable",
                            arm.enum_name, arm.variant
                        ),
                    );
                }
                check_expr_matches(&arm.body, enum_variants, collector);
            }

            if let Some(enum_name) = matched_enum
                && let Some(expected_variants) = enum_variants.get(enum_name)
            {
                let missing: Vec<&str> = expected_variants
                    .difference(&seen_variants)
                    .map(String::as_str)
                    .collect();
                if !missing.is_empty() {
                    let (line, col) = arms
                        .first()
                        .map(|a| (a.span.line.max(1), a.span.col.max(1)))
                        .unwrap_or((1, 1));
                    let msg = format!(
                        "non-exhaustive match on `{enum_name}`: missing variant(s) {}",
                        missing.join(", ")
                    );
                    collector.push(ERR_E_TYP_NON_EXHAUSTIVE_MATCH, line, col, msg.clone());
                    collector.push(ERR_E_CHK_NON_EXHAUSTIVE_MATCH, line, col, msg);
                }
            }
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            check_expr_matches(inner, enum_variants, collector)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            check_expr_matches(lhs, enum_variants, collector);
            check_expr_matches(rhs, enum_variants, collector);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            check_expr_matches(cond, enum_variants, collector);
            check_expr_matches(then_expr, enum_variants, collector);
            check_expr_matches(else_expr, enum_variants, collector);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                check_expr_matches(arg, enum_variants, collector);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                check_expr_matches(val, enum_variants, collector);
            }
        }
        Expr::FieldAccess { target, .. } => check_expr_matches(target, enum_variants, collector),
        Expr::Block(block) => check_block_matches(block, enum_variants, collector),
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeltaDirection {
    Increase,
    Decrease,
    Identity,
    Unknown,
}

fn classify_state_update_direction(state_name: &str, expr: &Expr) -> DeltaDirection {
    match expr {
        Expr::Var(v) if v == state_name => DeltaDirection::Identity,
        Expr::BinOp { op, lhs, .. } => {
            let lhs_is_self = matches!(lhs.as_ref(), Expr::Var(v) if v == state_name);
            if !lhs_is_self {
                return DeltaDirection::Unknown;
            }
            match op {
                BinOp::Add | BinOp::CheckedAdd => DeltaDirection::Increase,
                BinOp::Sub | BinOp::CheckedSub => DeltaDirection::Decrease,
                _ => DeltaDirection::Unknown,
            }
        }
        _ => DeltaDirection::Unknown,
    }
}

fn check_design_conservation(design: &DesignDecl, collector: &mut FindingCollector) {
    let state_names: BTreeSet<&str> = design.states.iter().map(|s| s.name.as_str()).collect();

    for spec in &design.specs {
        match spec {
            DesignSpecItem::ConservesSingle(field) => {
                if !state_names.contains(field.as_str()) {
                    collector.push(
                        ERR_VER_CONSERVATION_FAIL,
                        design.span.line.max(1),
                        design.span.col.max(1),
                        format!(
                            "design `{}` declares `conserves {field}` but `{field}` is not a state field",
                            design.name
                        ),
                    );
                    continue;
                }
                for tr in &design.transitions {
                    for (target, rhs) in &tr.updates {
                        if target == field
                            && classify_state_update_direction(field, rhs)
                                != DeltaDirection::Identity
                        {
                            collector.push(
                                ERR_VER_CONSERVATION_FAIL,
                                tr.span.line.max(1),
                                tr.span.col.max(1),
                                format!(
                                    "transition `{}` in design `{}` mutates single-conserved field `{field}`",
                                    tr.cmd_name, design.name
                                ),
                            );
                        }
                    }
                }
            }
            DesignSpecItem::ConservesPair(a, b) => {
                if !state_names.contains(a.as_str()) || !state_names.contains(b.as_str()) {
                    collector.push(
                        ERR_VER_CONSERVATION_FAIL,
                        design.span.line.max(1),
                        design.span.col.max(1),
                        format!(
                            "design `{}` declares `conserves {a} + {b}` referencing an undeclared state field",
                            design.name
                        ),
                    );
                    continue;
                }
                for tr in &design.transitions {
                    let update_a = tr.updates.iter().find(|(k, _)| k == a);
                    let update_b = tr.updates.iter().find(|(k, _)| k == b);
                    match (update_a, update_b) {
                        (Some((_, rhs_a)), None) => {
                            if classify_state_update_direction(a, rhs_a) != DeltaDirection::Identity
                            {
                                collector.push(
                                    ERR_VER_CONSERVATION_FAIL,
                                    tr.span.line.max(1),
                                    tr.span.col.max(1),
                                    format!(
                                        "transition `{}` in design `{}` updates `{a}` without balancing `{b}`",
                                        tr.cmd_name, design.name
                                    ),
                                );
                            }
                        }
                        (None, Some((_, rhs_b))) => {
                            if classify_state_update_direction(b, rhs_b) != DeltaDirection::Identity
                            {
                                collector.push(
                                    ERR_VER_CONSERVATION_FAIL,
                                    tr.span.line.max(1),
                                    tr.span.col.max(1),
                                    format!(
                                        "transition `{}` in design `{}` updates `{b}` without balancing `{a}`",
                                        tr.cmd_name, design.name
                                    ),
                                );
                            }
                        }
                        (Some((_, rhs_a)), Some((_, rhs_b))) => {
                            let dir_a = classify_state_update_direction(a, rhs_a);
                            let dir_b = classify_state_update_direction(b, rhs_b);
                            if (dir_a == DeltaDirection::Increase
                                && dir_b == DeltaDirection::Increase)
                                || (dir_a == DeltaDirection::Decrease
                                    && dir_b == DeltaDirection::Decrease)
                            {
                                collector.push(
                                    ERR_VER_CONSERVATION_FAIL,
                                    tr.span.line.max(1),
                                    tr.span.col.max(1),
                                    format!(
                                        "transition `{}` in design `{}` moves `{a}` and `{b}` in the same direction, violating `{a} + {b}` conservation",
                                        tr.cmd_name, design.name
                                    ),
                                );
                            }
                        }
                        (None, None) => {}
                    }
                }
            }
            DesignSpecItem::Must(_) => {}
        }
    }
}
