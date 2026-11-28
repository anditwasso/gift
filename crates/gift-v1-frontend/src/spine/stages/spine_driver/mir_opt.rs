// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Shared Stage 4-5 post-MIR optimization, stack-budget enforcement, recursive ADT boxing,
//! and Wall 2 proof-erasure helpers shared by `pipeline.rs` and `core_pipeline.rs`.

use super::SpinePipelineConfig;
use crate::spine_stage4_mir::{MirProgram, lower_p1_program_to_mir};
use crate::spine_stage5_verify::{
    DesignProofErasureMetadata, VerifiedProgram, derive_proof_erasure_metadata,
};
use crate::{BinOp, Block, Expr, Program, Stmt};
use std::collections::BTreeSet;

const ERR_E_MEM_STACK_EXCEEDED: &str = "E-MEM-STACK-EXCEEDED";
const ERR_E_MEM_STACK_OVERFLOW: &str = "E-MEM-STACK-OVERFLOW";

/// Aggregated Wall 2 verification and proof-erasure counts for a compiled module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ProofErasureSummary {
    pub wall2_verified_designs: usize,
    pub checks_eliminated: usize,
    pub checks_retained: usize,
}

/// Derives Wall 2 proof-erasure metadata when `config.enable_proof_erasure` is enabled.
pub(super) fn derive_proof_erasure_if_enabled(
    program: &Program,
    verified: &VerifiedProgram,
    config: &SpinePipelineConfig,
) -> Vec<DesignProofErasureMetadata> {
    if !config.enable_proof_erasure {
        return Vec::new();
    }
    derive_proof_erasure_metadata(program, verified)
}

/// Summarizes Wall 2 verified design counts and proof-erased/retained check totals.
pub(super) fn summarize_proof_erasure(
    verified: &VerifiedProgram,
    metadata: &[DesignProofErasureMetadata],
) -> ProofErasureSummary {
    let wall2_verified_designs = verified
        .design_certs
        .iter()
        .filter(|c| c.wall2_verified)
        .count();
    let checks_eliminated: usize = metadata.iter().map(|m| m.checks_eliminated).sum();
    let checks_retained: usize = metadata.iter().map(|m| m.checks_retained).sum();
    ProofErasureSummary {
        wall2_verified_designs,
        checks_eliminated,
        checks_retained,
    }
}

/// Enforces `SpinePipelineConfig` Class 1 stack laws and verifies that `estimated_stack_bytes`
/// stays within the configured effective `max_step_stack_bytes` ceiling.
pub(super) fn check_target_stack_budget(
    estimated_stack_bytes: usize,
    config: &SpinePipelineConfig,
) -> Result<(), String> {
    config.validate()?;
    let limit = config.effective_max_step_stack_bytes();
    if estimated_stack_bytes > limit {
        return Err(format!(
            "{}: estimated M0-ANF static stack frame {estimated_stack_bytes} bytes exceeds configured {limit}-byte target stack budget (profile `{}`)",
            ERR_E_MEM_STACK_EXCEEDED,
            config.target_stack_policy.target_profile
        ));
    }
    Ok(())
}

/// Estimates static M0-ANF call-graph stack usage for `program` and enforces
/// `config.effective_max_step_stack_bytes()` without re-rejecting Zone B collections.
pub(super) fn verify_program_stack_budget(
    program: &Program,
    config: &SpinePipelineConfig,
) -> Result<(), String> {
    config.validate()?;
    if program.functions.is_empty()
        && program.designs.is_empty()
        && program.records.is_empty()
        && program.enums.is_empty()
    {
        return Ok(());
    }
    match lower_p1_program_to_mir(program, "") {
        Ok(p1_mir) => check_target_stack_budget(p1_mir.estimated_stack_bytes, config),
        Err(errs) => {
            for err in errs {
                if err.starts_with(ERR_E_MEM_STACK_EXCEEDED)
                    || err.starts_with(ERR_E_MEM_STACK_OVERFLOW)
                {
                    return Err(err);
                }
            }
            Ok(())
        }
    }
}

/// Computes the deterministic recursive ADT boxing plan for `program.records` in its inferred zone.
pub(super) fn plan_program_recursive_adt_boxing(
    program: &Program,
) -> crate::deep_type_system::AdtBoxingPlan {
    let mut adt_graph = crate::deep_type_system::AdtTypeGraph::new();
    for rec in &program.records {
        adt_graph.add_adt(rec.name.clone());
        for field in &rec.fields {
            let target_name = field.ty.as_str();
            let already_indirected = matches!(
                target_name,
                "Box" | "Vec" | "ArenaIdx" | "BTreeMap" | "BTreeSet"
            );
            adt_graph.add_field_edge(crate::deep_type_system::AdtFieldEdge {
                from_adt: rec.name.clone(),
                field_name: field.name.clone(),
                to_adt: target_name.to_string(),
                already_indirected,
            });
        }
    }
    let zone = if !program.designs.is_empty() && program.effects.is_empty() {
        crate::deep_type_system::ZoneKind::ZoneA
    } else {
        crate::deep_type_system::ZoneKind::ZoneB
    };
    crate::deep_type_system::plan_recursive_adt_boxing(&adt_graph, zone)
}

fn expr_is_pure(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => true,
        Expr::UnaryNot(inner) => expr_is_pure(inner),
        Expr::FieldAccess { target, .. } => expr_is_pure(target),
        Expr::RecordLit { fields, .. } => fields.iter().all(|(_, e)| expr_is_pure(e)),
        Expr::UnaryNeg(_)
        | Expr::BinOp { .. }
        | Expr::If { .. }
        | Expr::Call { .. }
        | Expr::Perform { .. }
        | Expr::Match { .. }
        | Expr::Block(_) => false,
    }
}

fn collect_expr_vars(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Var(name) => {
            out.insert(name.clone());
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_expr_vars(inner, out),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_vars(lhs, out);
            collect_expr_vars(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr_vars(cond, out);
            collect_expr_vars(then_expr, out);
            collect_expr_vars(else_expr, out);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                collect_expr_vars(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                collect_expr_vars(val, out);
            }
        }
        Expr::FieldAccess { target, .. } => collect_expr_vars(target, out),
        Expr::Match { scrutinee, arms } => {
            collect_expr_vars(scrutinee, out);
            for arm in arms {
                collect_expr_vars(&arm.body, out);
            }
        }
        Expr::Block(block) => collect_block_vars(block, out),
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}
    }
}

fn collect_block_vars(block: &Block, out: &mut BTreeSet<String>) {
    let mut local_live = BTreeSet::new();
    if let Some(tail) = &block.tail {
        collect_expr_vars(tail, &mut local_live);
    }
    for stmt in block.stmts.iter().rev() {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                local_live.remove(name.as_str());
                collect_expr_vars(value, &mut local_live);
            }
            Stmt::Assign { name, value, .. } => {
                local_live.insert(name.clone());
                collect_expr_vars(value, &mut local_live);
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let mut body_vars = BTreeSet::new();
                collect_block_vars(body, &mut body_vars);
                body_vars.remove(var.as_str());
                local_live.extend(body_vars);
                collect_expr_vars(start, &mut local_live);
                collect_expr_vars(end, &mut local_live);
            }
            Stmt::Return { value, .. } => collect_expr_vars(value, &mut local_live),
            Stmt::Expr { expr, .. } => collect_expr_vars(expr, &mut local_live),
        }
    }
    out.extend(local_live);
}

fn fold_expr(expr: &Expr) -> Expr {
    match expr {
        Expr::UnaryNeg(inner) => {
            let folded = fold_expr(inner);
            if let Expr::IntLit(v) = folded
                && let Some(neg) = v.checked_neg()
            {
                return Expr::IntLit(neg);
            }
            Expr::UnaryNeg(Box::new(folded))
        }
        Expr::UnaryNot(inner) => {
            let folded = fold_expr(inner);
            if let Expr::BoolLit(b) = folded {
                return Expr::BoolLit(!b);
            }
            Expr::UnaryNot(Box::new(folded))
        }
        Expr::BinOp { op, lhs, rhs } => {
            let l = fold_expr(lhs);
            let r = fold_expr(rhs);
            match (&l, &r, *op) {
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::CheckedAdd | BinOp::Add) => {
                    if let Some(v) = a.checked_add(*b) {
                        return Expr::IntLit(v);
                    }
                }
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::CheckedSub | BinOp::Sub) => {
                    if let Some(v) = a.checked_sub(*b) {
                        return Expr::IntLit(v);
                    }
                }
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::CheckedMul | BinOp::Mul) => {
                    if let Some(v) = a.checked_mul(*b) {
                        return Expr::IntLit(v);
                    }
                }
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::CheckedDiv) if *b != 0 => {
                    if let Some(v) = a.checked_div(*b) {
                        return Expr::IntLit(v);
                    }
                }
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::CheckedMod) if *b != 0 => {
                    if let Some(v) = a.checked_rem(*b) {
                        return Expr::IntLit(v);
                    }
                }
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::Eq) => return Expr::BoolLit(a == b),
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::Ne) => return Expr::BoolLit(a != b),
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::Lt) => return Expr::BoolLit(a < b),
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::Le) => return Expr::BoolLit(a <= b),
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::Gt) => return Expr::BoolLit(a > b),
                (Expr::IntLit(a), Expr::IntLit(b), BinOp::Ge) => return Expr::BoolLit(a >= b),
                (Expr::BoolLit(a), Expr::BoolLit(b), BinOp::Eq) => return Expr::BoolLit(a == b),
                (Expr::BoolLit(a), Expr::BoolLit(b), BinOp::Ne) => return Expr::BoolLit(a != b),
                (Expr::BoolLit(a), Expr::BoolLit(b), BinOp::And) => return Expr::BoolLit(*a && *b),
                (Expr::BoolLit(a), Expr::BoolLit(b), BinOp::Or) => return Expr::BoolLit(*a || *b),
                _ => {}
            }
            Expr::BinOp {
                op: *op,
                lhs: Box::new(l),
                rhs: Box::new(r),
            }
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let c = fold_expr(cond);
            match c {
                Expr::BoolLit(true) => fold_expr(then_expr),
                Expr::BoolLit(false) => fold_expr(else_expr),
                other => Expr::If {
                    cond: Box::new(other),
                    then_expr: Box::new(fold_expr(then_expr)),
                    else_expr: Box::new(fold_expr(else_expr)),
                },
            }
        }
        Expr::Call { name, args } => Expr::Call {
            name: name.clone(),
            args: args.iter().map(fold_expr).collect(),
        },
        Expr::Perform {
            effect_name,
            op,
            args,
        } => Expr::Perform {
            effect_name: effect_name.clone(),
            op: op.clone(),
            args: args.iter().map(fold_expr).collect(),
        },
        Expr::RecordLit { type_name, fields } => Expr::RecordLit {
            type_name: type_name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), fold_expr(v)))
                .collect(),
        },
        Expr::FieldAccess { target, field } => Expr::FieldAccess {
            target: Box::new(fold_expr(target)),
            field: field.clone(),
        },
        Expr::Match { scrutinee, arms } => Expr::Match {
            scrutinee: Box::new(fold_expr(scrutinee)),
            arms: arms
                .iter()
                .map(|arm| crate::MatchArm {
                    enum_name: arm.enum_name.clone(),
                    variant: arm.variant.clone(),
                    body: fold_expr(&arm.body),
                    span: arm.span,
                })
                .collect(),
        },
        Expr::Block(block) => Expr::Block(optimize_block_const_and_dce(block, true, true)),
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => expr.clone(),
    }
}

fn optimize_block_const_and_dce(block: &Block, do_fold: bool, do_dce: bool) -> Block {
    let folded_tail = block.tail.as_ref().map(|t| {
        if do_fold {
            Box::new(fold_expr(t))
        } else {
            t.clone()
        }
    });

    let folded_stmts: Vec<Stmt> = block
        .stmts
        .iter()
        .map(|stmt| match stmt {
            Stmt::Let {
                name,
                ty,
                value,
                span,
            } => Stmt::Let {
                name: name.clone(),
                ty: ty.clone(),
                value: if do_fold {
                    fold_expr(value)
                } else {
                    value.clone()
                },
                span: *span,
            },
            Stmt::Var {
                name,
                ty,
                value,
                span,
            } => Stmt::Var {
                name: name.clone(),
                ty: ty.clone(),
                value: if do_fold {
                    fold_expr(value)
                } else {
                    value.clone()
                },
                span: *span,
            },
            Stmt::Assign { name, value, span } => Stmt::Assign {
                name: name.clone(),
                value: if do_fold {
                    fold_expr(value)
                } else {
                    value.clone()
                },
                span: *span,
            },
            Stmt::For {
                var,
                start,
                end,
                body,
                span,
            } => Stmt::For {
                var: var.clone(),
                start: if do_fold {
                    fold_expr(start)
                } else {
                    start.clone()
                },
                end: if do_fold { fold_expr(end) } else { end.clone() },
                body: optimize_block_const_and_dce(body, do_fold, do_dce),
                span: *span,
            },
            Stmt::Return { value, span } => Stmt::Return {
                value: if do_fold {
                    fold_expr(value)
                } else {
                    value.clone()
                },
                span: *span,
            },
            Stmt::Expr { expr, span } => Stmt::Expr {
                expr: if do_fold {
                    fold_expr(expr)
                } else {
                    expr.clone()
                },
                span: *span,
            },
        })
        .collect();

    if !do_dce {
        return Block {
            stmts: folded_stmts,
            tail: folded_tail,
            span: block.span,
        };
    }

    let mut live: BTreeSet<String> = BTreeSet::new();
    if let Some(tail) = &folded_tail {
        collect_expr_vars(tail, &mut live);
    }
    let mut kept_rev: Vec<Stmt> = Vec::with_capacity(folded_stmts.len());
    for stmt in folded_stmts.into_iter().rev() {
        match &stmt {
            Stmt::Let { name, value, .. } => {
                if !live.contains(name.as_str()) && expr_is_pure(value) {
                    continue;
                }
                live.remove(name.as_str());
                collect_expr_vars(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Var { name, value, .. } => {
                live.remove(name.as_str());
                collect_expr_vars(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Assign { name, value, .. } => {
                live.insert(name.clone());
                collect_expr_vars(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let mut body_vars = BTreeSet::new();
                collect_block_vars(body, &mut body_vars);
                body_vars.remove(var.as_str());
                live.extend(body_vars);
                collect_expr_vars(start, &mut live);
                collect_expr_vars(end, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Return { value, .. } => {
                collect_expr_vars(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Expr { expr, .. } => {
                collect_expr_vars(expr, &mut live);
                kept_rev.push(stmt);
            }
        }
    }
    kept_rev.reverse();

    Block {
        stmts: kept_rev,
        tail: folded_tail,
        span: block.span,
    }
}

/// Applies Stage 4 MIR-verified constant folding and dead-binding DCE transformations
/// onto a cloned [`Program`] so Stage 6A Rust-0 codegen and Stage 6B VM execution
/// consume the optimized IR rather than the raw unoptimized AST.
pub(super) fn apply_mir_optimizations_to_program(program: &Program, mir: &MirProgram) -> Program {
    let mut optimized = program.clone();
    if mir.total_constants_folded == 0 && mir.total_dead_stmts_removed == 0 {
        return optimized;
    }
    for func in &mut optimized.functions {
        if let Some(mir_fn) = mir.functions.get(&func.name) {
            let do_fold = mir_fn.opt_stats.constants_folded > 0;
            let do_dce = mir_fn.opt_stats.dead_stmts_removed > 0;
            if do_fold || do_dce {
                func.body = optimize_block_const_and_dce(&func.body, do_fold, do_dce);
            }
        }
    }
    optimized
}

/// Config-aware wrapper around [`apply_mir_optimizations_to_program`].
pub(super) fn apply_mir_optimizations_with_config(
    program: &Program,
    mir: &MirProgram,
    config: &SpinePipelineConfig,
) -> Program {
    if !config.enable_mir_opt {
        return program.clone();
    }
    apply_mir_optimizations_to_program(program, mir)
}
