//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Proof-erasure `VerifiedRange` metadata synthesis for Wall 2 certified designs.

use super::linear_eval::unwrap_block;
use super::transition_lowering::initial_state_map;
use super::{DesignProofErasureMetadata, DesignVerificationCert, VerifiedProgram};
use crate::proof_erased_codegen::{ArithOp, ExprIr, VerifiedRange, lower_with_proof_erasure};
use crate::{BinOp, DesignSpecItem, Expr, Program};
use std::collections::{BTreeMap, BTreeSet};

/// Extracts an operand variable name for proof-erased lowering, registering
/// constant integer literals in `local_env` (exhaustive `Expr` match).
fn extract_erasure_operand(
    expr: &Expr,
    side_tag: &str,
    receipt_digest: &str,
    local_env: &mut BTreeMap<String, VerifiedRange>,
) -> Option<String> {
    match unwrap_block(expr) {
        Expr::Var(v) => Some(v.clone()),
        Expr::IntLit(c) => {
            let lit_key = format!("__lit_{side_tag}_{c}");
            local_env.insert(
                lit_key.clone(),
                VerifiedRange {
                    var: lit_key.clone(),
                    min: *c,
                    max: *c,
                    proof_cert_id: receipt_digest.to_string(),
                },
            );
            Some(lit_key)
        }
        Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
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
        | Expr::Block(_) => None,
    }
}

/// Synthesizes Wall 2 proof-erasure metadata (`proof_erased_codegen::VerifiedRange`
/// intervals and overflow-check elimination counts) for every certified `design`
/// in a `VerifiedProgram`.
pub fn derive_proof_erasure_metadata(
    program: &Program,
    verified: &VerifiedProgram,
) -> Vec<DesignProofErasureMetadata> {
    let cert_by_design: BTreeMap<&str, &DesignVerificationCert> = verified
        .design_certs
        .iter()
        .map(|c| (c.design_name.as_str(), c))
        .collect();

    let mut out = Vec::new();

    for design in &program.designs {
        let Some(cert) = cert_by_design.get(design.name.as_str()) else {
            continue;
        };
        if !cert.wall2_verified {
            continue;
        }

        let init_state = initial_state_map(design);
        let mut conserved_vars: BTreeSet<String> = BTreeSet::new();
        for item in &design.specs {
            match item {
                DesignSpecItem::ConservesSingle(v) => {
                    conserved_vars.insert(v.clone());
                }
                DesignSpecItem::ConservesPair(a, b) => {
                    conserved_vars.insert(a.clone());
                    conserved_vars.insert(b.clone());
                }
                DesignSpecItem::Must(_) => {}
            }
        }

        // Total conserved capacity across conserved non-negative state variables.
        let total_cap: Option<i128> = if conserved_vars.is_empty() {
            None
        } else {
            conserved_vars.iter().try_fold(0i128, |acc, var| {
                let val = init_state.get(var).copied().unwrap_or(0);
                if val < 0 { None } else { acc.checked_add(val) }
            })
        };

        let mut verified_ranges: BTreeMap<String, VerifiedRange> = BTreeMap::new();
        if let Some(cap) = total_cap {
            for var in &conserved_vars {
                verified_ranges.insert(
                    var.clone(),
                    VerifiedRange {
                        var: var.clone(),
                        min: 0,
                        max: cap,
                        proof_cert_id: cert.receipt_digest.clone(),
                    },
                );
            }
        }

        // Evaluate proof-erased lowering across binary arithmetic expressions in transitions.
        let mut checks_eliminated: usize = 0;
        let mut checks_retained: usize = 0;

        for tr in &design.transitions {
            for (_, rhs_expr) in &tr.updates {
                if let Expr::BinOp { op, lhs, rhs } = unwrap_block(rhs_expr) {
                    let arith_op = match op {
                        BinOp::Add | BinOp::CheckedAdd => Some(ArithOp::Add),
                        BinOp::Sub | BinOp::CheckedSub => Some(ArithOp::Sub),
                        BinOp::Mul | BinOp::CheckedMul => Some(ArithOp::Mul),
                        BinOp::CheckedDiv | BinOp::CheckedMod => {
                            checks_retained += 1;
                            None
                        }
                        BinOp::Eq
                        | BinOp::Ne
                        | BinOp::Lt
                        | BinOp::Le
                        | BinOp::Gt
                        | BinOp::Ge
                        | BinOp::And
                        | BinOp::Or => None,
                    };
                    let Some(arith_op) = arith_op else {
                        continue;
                    };

                    let mut local_env = verified_ranges.clone();
                    let Some(lhs_name) =
                        extract_erasure_operand(lhs, "lhs", &cert.receipt_digest, &mut local_env)
                    else {
                        continue;
                    };
                    let Some(rhs_name) =
                        extract_erasure_operand(rhs, "rhs", &cert.receipt_digest, &mut local_env)
                    else {
                        continue;
                    };

                    let ir = ExprIr {
                        lhs: lhs_name,
                        op: arith_op,
                        rhs: rhs_name,
                    };
                    let res = lower_with_proof_erasure(&ir, &local_env);
                    checks_eliminated += res.checks_eliminated;
                    checks_retained += res.checks_retained;
                }
            }
        }

        out.push(DesignProofErasureMetadata {
            design_name: design.name.clone(),
            receipt_digest: cert.receipt_digest.clone(),
            verified_ranges,
            checks_eliminated,
            checks_retained,
        });
    }

    out
}
