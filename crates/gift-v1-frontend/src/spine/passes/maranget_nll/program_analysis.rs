//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::{Block, Expr, Stmt};

use super::ast_nll_lower::{CopyTypeOracle, lower_fn_to_nll_cfg};
use super::{
    ERR_PAT_NON_EXHAUSTIVE, NllAnalyzer, Pattern, PatternMatrix, PatternRow, TypeRegistry,
    WARN_PAT_REDUNDANT,
};

// ============================================================================
// Part 3: Program-Level P-1 Analysis Entry Point
// ============================================================================

/// Combined summary report for P-1 Maranget pattern-match compilation and
/// MVS-2A Non-Lexical Lifetimes (NLL) borrow/move analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1MarangetNllReport {
    pub maranget_exhaustive: bool,
    pub max_decision_depth: usize,
    pub unreachable_arms: usize,
    pub nll_borrow_clean: bool,
    pub diagnostics: Vec<String>,
}

/// Main P-1 analysis entry point: runs Maranget (2008) optimal decision-tree
/// compilation across all `match` expressions and MVS-2A NLL borrow/move
/// analysis across all functions in `program`.
pub fn analyze_p1_maranget_and_nll(program: &crate::Program) -> P1MarangetNllReport {
    let registry = TypeRegistry::from_program(program);
    let mut maranget_exhaustive = true;
    let mut max_decision_depth = 0usize;
    let mut unreachable_arms = 0usize;
    let mut diagnostics = Vec::new();

    // 1. Maranget (2008) decision-tree analysis across all functions and designs.
    for func in &program.functions {
        analyze_block_matches(
            &func.name,
            &func.body,
            &registry,
            &mut maranget_exhaustive,
            &mut max_decision_depth,
            &mut unreachable_arms,
            &mut diagnostics,
        );
    }
    for design in &program.designs {
        for tr in &design.transitions {
            let scope = format!("{}.{}", design.name, tr.cmd_name);
            if let Some(guard) = &tr.guard {
                analyze_expr_matches(
                    &scope,
                    guard,
                    &registry,
                    &mut maranget_exhaustive,
                    &mut max_decision_depth,
                    &mut unreachable_arms,
                    &mut diagnostics,
                );
            }
            for (_, upd) in &tr.updates {
                analyze_expr_matches(
                    &scope,
                    upd,
                    &registry,
                    &mut maranget_exhaustive,
                    &mut max_decision_depth,
                    &mut unreachable_arms,
                    &mut diagnostics,
                );
            }
        }
    }

    // 2. MVS-2A NLL borrow & move analysis across all functions.
    let copy_oracle = CopyTypeOracle::from_program(program);
    let mut nll_borrow_clean = true;
    for func in &program.functions {
        let cfg = lower_fn_to_nll_cfg(func, &copy_oracle);
        let report = NllAnalyzer::analyze(&cfg);
        if !report.clean {
            nll_borrow_clean = false;
            for diag in report.diagnostics {
                diagnostics.push(diag.to_string());
            }
        }
    }

    P1MarangetNllReport {
        maranget_exhaustive,
        max_decision_depth,
        unreachable_arms,
        nll_borrow_clean,
        diagnostics,
    }
}

fn analyze_block_matches(
    scope: &str,
    block: &Block,
    registry: &TypeRegistry,
    exhaustive: &mut bool,
    max_depth: &mut usize,
    unreachable_total: &mut usize,
    diagnostics: &mut Vec<String>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                analyze_expr_matches(
                    scope,
                    value,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
            Stmt::For {
                start, end, body, ..
            } => {
                analyze_expr_matches(
                    scope,
                    start,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
                analyze_expr_matches(
                    scope,
                    end,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
                analyze_block_matches(
                    scope,
                    body,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
            Stmt::Expr { expr, .. } => {
                analyze_expr_matches(
                    scope,
                    expr,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
        }
    }
    if let Some(tail) = &block.tail {
        analyze_expr_matches(
            scope,
            tail,
            registry,
            exhaustive,
            max_depth,
            unreachable_total,
            diagnostics,
        );
    }
}

fn analyze_expr_matches(
    scope: &str,
    expr: &Expr,
    registry: &TypeRegistry,
    exhaustive: &mut bool,
    max_depth: &mut usize,
    unreachable_total: &mut usize,
    diagnostics: &mut Vec<String>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            analyze_expr_matches(
                scope,
                inner,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
        }
        Expr::BinOp { lhs, rhs, .. } => {
            analyze_expr_matches(
                scope,
                lhs,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
            analyze_expr_matches(
                scope,
                rhs,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            analyze_expr_matches(
                scope,
                cond,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
            analyze_expr_matches(
                scope,
                then_expr,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
            analyze_expr_matches(
                scope,
                else_expr,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                analyze_expr_matches(
                    scope,
                    arg,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                analyze_expr_matches(
                    scope,
                    val,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
        }
        Expr::Match { scrutinee, arms } => {
            analyze_expr_matches(
                scope,
                scrutinee,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );

            let mut named_arms: BTreeMap<usize, &str> = BTreeMap::new();
            for (idx, arm) in arms.iter().enumerate() {
                if arm.enum_name != "_" && !arm.enum_name.is_empty() {
                    named_arms.insert(idx, arm.enum_name.as_str());
                }
            }
            let inferred_ty = named_arms
                .values()
                .next()
                .map(|ty| (*ty).to_owned())
                .or_else(|| {
                    let first_ctor = arms.iter().find_map(|a| a.variant.strip_prefix('.'))?;
                    registry.types.iter().find_map(|(ty_name, ctors)| {
                        if ctors.iter().any(|c| c.name == first_ctor) {
                            Some(ty_name.clone())
                        } else {
                            None
                        }
                    })
                });

            let rows: Vec<PatternRow> = arms
                .iter()
                .enumerate()
                .map(|(idx, arm)| {
                    let pat = if (arm.enum_name == "_" && !arm.variant.starts_with('.'))
                        || arm.variant == "_"
                    {
                        Pattern::Wildcard
                    } else {
                        Pattern::unit(arm.variant.trim_start_matches('.').to_string())
                    };
                    PatternRow::new(vec![pat], idx)
                })
                .collect();

            let matrix = PatternMatrix::new(rows, vec![inferred_ty.clone()]);
            let tree = matrix.compile(registry);

            *max_depth = (*max_depth).max(tree.max_depth());

            if !tree.is_exhaustive() {
                *exhaustive = false;
                let ty_label = inferred_ty.as_deref().unwrap_or("<unknown>");
                diagnostics.push(format!(
                    "[{ERR_PAT_NON_EXHAUSTIVE}] fn `{scope}`: non-exhaustive match on `{ty_label}`"
                ));
            }

            let dead_arms = tree.unreachable_arms(arms.len());
            *unreachable_total += dead_arms.len();
            for arm_idx in dead_arms {
                let arm_label = arms
                    .get(arm_idx)
                    .map(|a| format!("{}.{}", a.enum_name, a.variant))
                    .unwrap_or_else(|| format!("arm#{arm_idx}"));
                diagnostics.push(format!(
                    "[{WARN_PAT_REDUNDANT}] fn `{scope}`: unreachable match arm #{arm_idx} (`{arm_label}`)"
                ));
            }

            for arm in arms {
                analyze_expr_matches(
                    scope,
                    &arm.body,
                    registry,
                    exhaustive,
                    max_depth,
                    unreachable_total,
                    diagnostics,
                );
            }
        }
        Expr::Block(b) => {
            analyze_block_matches(
                scope,
                b,
                registry,
                exhaustive,
                max_depth,
                unreachable_total,
                diagnostics,
            );
        }
    }
}

