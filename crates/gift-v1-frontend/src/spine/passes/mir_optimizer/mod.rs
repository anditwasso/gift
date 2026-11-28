//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Industrial-grade P-1 MIR/M0-ANF Middle-End Optimizer (`p1_mir_optimizer`).
//!
//! Operates deterministically over [`crate::Program`] and
//! [`crate::spine_stage4_mir::P1MirLoweringArtifact`] using exclusively ordered
//! collections (`BTreeMap`, `BTreeSet`, `Vec`) with zero `unsafe` code.
//!
//! Five executable optimization and analysis passes:
//!
//!   **SCCP** — Sparse Conditional Constant Propagation, checked constant
//!    folding, algebraic simplification, dead-branch & zero-trip loop pruning.
//!
//!   **GVN** — Global Value Numbering via canonicalized `BTreeMap` expression
//!    keys ($O(N \log N)$) with commutative normalization and scoped dominator
//!    tables to eliminate redundant subexpressions.
//!
//!   **LICM** — Loop-Invariant Code Motion hoisting pure, trap-free invariant
//!    bindings and maximal invariant subexpressions out of bounded `for` loops.
//!
//!   **DCE** — Fixed-point backward liveness analysis eliminating dead stores,
//!    dead assignments, pure discarded expressions, empty pure loops, and
//!    unreachable post-return statements.
//!
//!   **Escape Analysis & Stack Promotion** — Classifies every local into
//!    [`EscapeClass`] (`StackScalar`, `CopyValue`, `BorrowedRef`,
//!    `HeapEscaping`), enforces 100% stack allocation for Zone A locals, and
//!    tracks stack promotion and copy/NRVO elision counts.

mod analysis;
mod dce;
mod escape;
mod gvn;
mod licm;
mod sccp;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use self::analysis::ProgramContext;
use self::dce::run_dce_fn;
use self::escape::{classify_local, run_escape_analysis_fn, LocalUseSummary};
use self::gvn::run_gvn_fn;
use self::licm::run_licm_fn;
use self::sccp::{run_sccp_fn, sccp_expr, LatticeVal, SccpEnv};

// ============================================================================
// Public Report & Escape Analysis Types
// ============================================================================

/// Escape and allocation classification for a P-1 local variable or parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EscapeClass {
    /// Primitive scalar value kept in registers or fixed stack slot.
    StackScalar,
    /// Aggregate or enum value passed/returned by value on the stack.
    CopyValue,
    /// Non-escaping local aggregate accessed via read-only borrow (zero copy).
    BorrowedRef,
    /// Dynamic heap-allocated or heap-escaping value (forbidden in Zone A).
    HeapEscaping,
}

/// Deterministic summary report emitted by [`optimize_p1_program_mir`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1MirOptimizationReport {
    pub folded_constants: usize,
    pub gvn_eliminated: usize,
    pub hoisted_invariants: usize,
    pub dce_removed_stmts: usize,
    pub stack_promoted_locals: usize,
    pub copy_elided_locals: usize,
    pub escape_classes: BTreeMap<String, EscapeClass>,
}

impl P1MirOptimizationReport {
    /// Returns `true` when every classified local is stack-allocated (no
    /// `EscapeClass::HeapEscaping` entries).
    pub fn all_locals_stack_allocated(&self) -> bool {
        self.escape_classes
            .values()
            .all(|cls| *cls != EscapeClass::HeapEscaping)
    }

    /// Total count of middle-end transformations applied across all passes.
    pub fn total_transformations(&self) -> usize {
        self.folded_constants
            .saturating_add(self.gvn_eliminated)
            .saturating_add(self.hoisted_invariants)
            .saturating_add(self.dce_removed_stmts)
    }
}

// ============================================================================
// Public Entry Point
// ============================================================================

/// Executes the 5-pass deterministic P-1 MIR middle-end optimization pipeline
/// (SCCP, GVN, LICM, DCE, and Escape Analysis & Stack Promotion) over `program`
/// using the Stage 4 lowering context in `mir`.
pub fn optimize_p1_program_mir(
    program: &crate::Program,
    mir: &crate::spine_stage4_mir::P1MirLoweringArtifact,
) -> P1MirOptimizationReport {
    let ctx = ProgramContext::from_program(program);
    let mut report = P1MirOptimizationReport::default();

    for func in &program.functions {
        let mut optimized_body = func.body.clone();

        // Pass 1: Sparse Conditional Constant Propagation & dead-branch pruning.
        run_sccp_fn(func, &mut optimized_body, &ctx.pure_fns, &mut report);

        // Pass 2: Global Value Numbering (canonical BTreeMap keys, O(N log N)).
        run_gvn_fn(func, &mut optimized_body, &ctx.pure_fns, &mut report);

        // Pass 3: Loop-Invariant Code Motion out of bounded `for` loops.
        run_licm_fn(&mut optimized_body, &ctx.pure_fns, &mut report);

        // Pass 4: Backward liveness analysis & dead-code elimination.
        run_dce_fn(&mut optimized_body, &ctx.pure_fns, &mut report);

        // Pass 5: Escape analysis & Zone A stack promotion.
        run_escape_analysis_fn(func, &optimized_body, mir, &ctx, &mut report);
    }

    // Fold constant expressions in `design` transitions and classify design state fields.
    for design in &program.designs {
        for trans in &design.transitions {
            let mut env = SccpEnv::new();
            env.insert(trans.param_name.clone(), LatticeVal::Bottom);
            for st in &design.states {
                env.insert(st.name.clone(), LatticeVal::Bottom);
            }
            if let Some(guard) = &trans.guard {
                let mut g = guard.clone();
                sccp_expr(
                    &mut g,
                    &mut env,
                    &ctx.pure_fns,
                    &mut report.folded_constants,
                );
            }
            for (_, upd) in &trans.updates {
                let mut u = upd.clone();
                sccp_expr(
                    &mut u,
                    &mut env,
                    &ctx.pure_fns,
                    &mut report.folded_constants,
                );
            }
        }
        for st in &design.states {
            let summary = LocalUseSummary {
                ty: Some(st.ty.clone()),
                ..LocalUseSummary::default()
            };
            let (cls, stack_promoted, copy_elided) = classify_local(&summary, mir, &ctx.enum_names);
            let mut key = String::with_capacity(8 + design.name.len() + 2 + st.name.len());
            key.push_str("design::");
            key.push_str(&design.name);
            key.push_str("::");
            key.push_str(&st.name);
            report.escape_classes.insert(key, cls);
            if stack_promoted {
                report.stack_promoted_locals += 1;
            }
            if copy_elided {
                report.copy_elided_locals += 1;
            }
        }
    }

    report
}
