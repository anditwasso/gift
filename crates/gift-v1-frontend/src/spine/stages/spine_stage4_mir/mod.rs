//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Stage 3->4 of the Gift v1.0 6-Stage Single-Spine Compiler:
//! AST -> Typed MIR / SSA + CFG Ownership Dataflow + Maranget Decision Trees.
//!
//! Lowers every function in a parsed [`crate::Program`] into:
//!
//!   [`crate::mir_ssa_optimizer::MirFunction`] and runs fixed-point optimization
//!   (constant folding, copy propagation, reachability pruning, backward liveness DCE,
//!   and compile-time `i64`/`i128` overflow / division-by-zero rejection across nested
//!   control flow with exact operand witnesses).
//!
//!   [`crate::cfg_dataflow_ownership::CfgNode`] graph and runs forward definite-init /
//!   move-in-loop / partial-move analysis plus backward last-use move-eligibility analysis.
//!
//!   [`crate::pattern_decision_tree::MatchArm`] matrices for every `Expr::Match`
//!   expression (including matches nested inside `for`, `if/else`, `let`, `var`,
//!   `assign`, `return`, and other `match` arms), compiling them via Maranget's
//!   decision-tree algorithm, rejecting non-exhaustive matches with
//!   `E-PAT-NON-EXHAUSTIVE` and exact missing witnesses, and flagging redundant arms
//!   with `W-PAT-REDUNDANT`.


use std::collections::{BTreeMap, BTreeSet};

use crate::cfg_dataflow_ownership::{
    DataflowResult, ERR_OWN_MOVE_IN_LOOP, ERR_OWN_PARTIAL_MOVE, ERR_OWN_UNINIT,
    ERR_OWN_USE_AFTER_MOVE, analyze_cfg_ownership,
};
use crate::mir_ssa_optimizer::{MirFunction, OptStats, optimize_mir};
use crate::pattern_decision_tree::{CtorSig, PatternCompileReport, TypeConstructors};
use crate::{FnDecl, Program, Type};

mod cfg_lowering;
mod const_fold;
mod match_compile;
mod mir_lowering;

use self::cfg_lowering::{build_record_field_types, lower_fn_to_cfg};
use self::const_fold::check_nested_const_folding_fn;
use self::match_compile::collect_and_compile_matches_block;
use self::mir_lowering::lower_fn_to_mir;

/// Diagnostic code emitted when a `match` expression is non-exhaustive.
pub const ERR_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";

/// Warning code recorded when a `match` expression contains redundant/unreachable arms.
pub const WARN_PAT_REDUNDANT: &str = "W-PAT-REDUNDANT";

/// Diagnostic code emitted when nested constant folding detects division by zero.
pub const ERR_MIR_CONST_DIV_ZERO: &str = "E-MIR-CONST-DIV-ZERO";

/// Diagnostic code emitted when nested constant folding detects signed arithmetic overflow.
pub const ERR_MIR_CONST_OVERFLOW: &str = "E-MIR-CONST-OVERFLOW";

/// Stage 4 compiled representation of a single Gift function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirCompiledFn {
    pub name: String,
    pub mir: MirFunction,
    pub opt_stats: OptStats,
    pub ownership: DataflowResult,
    pub pattern_reports: Vec<PatternCompileReport>,
}

/// Stage 4 compiled representation of an entire Gift program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirProgram {
    pub functions: BTreeMap<String, MirCompiledFn>,
    pub total_constants_folded: usize,
    pub total_dead_stmts_removed: usize,
}

/// Structured Stage 4 diagnostic covering MIR optimization, CFG ownership,
/// and pattern-match exhaustiveness errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirDiagnostic {
    pub code: String,
    pub function: String,
    pub message: String,
    pub witness: Option<String>,
    pub fix_hint: String,
}

/// Lowers every function in `program` into MIR, CFG ownership graphs, and
/// Maranget pattern matrices, then executes live optimization, ownership
/// analysis, nested constant-folding verification, and exhaustiveness checking.
pub fn lower_and_optimize_mir(program: &Program) -> Result<MirProgram, Vec<MirDiagnostic>> {
    let ctors = build_type_constructors(program);
    let enum_discriminants = build_enum_discriminants(program);
    let record_fields = build_record_field_types(program);
    let enum_names: BTreeSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();

    let mut functions: BTreeMap<String, MirCompiledFn> = BTreeMap::new();
    let mut diagnostics: Vec<MirDiagnostic> = Vec::new();
    let mut total_constants_folded: usize = 0;
    let mut total_dead_stmts_removed: usize = 0;

    for func in &program.functions {
        // 1. Lower AST -> Typed MIR and run fixed-point optimizer.
        let mut mir = lower_fn_to_mir(func, &enum_discriminants);
        let mut opt_stats = match optimize_mir(&mut mir) {
            Ok(stats) => stats,
            Err(err_msg) => {
                diagnostics.push(mir_error_to_diagnostic(&func.name, err_msg));
                OptStats::default()
            }
        };

        // 1b. Run nested constant-folding audit across all blocks, branches, loops,
        // and match arms to catch compile-time division-by-zero and i128/i64 overflow
        // even inside pruned or nested control-flow paths, with exact operand witnesses.
        check_nested_const_folding_fn(func, &mut diagnostics);

        // 2. Lower AST -> CFG ownership graph and run fixed-point dataflow analysis.
        let cfg_nodes = lower_fn_to_cfg(func, &record_fields, &enum_names);
        let ownership = analyze_cfg_ownership(&cfg_nodes, 0);
        if !ownership.passed {
            for own_diag in &ownership.diagnostics {
                diagnostics.push(MirDiagnostic {
                    code: own_diag.code.clone(),
                    function: func.name.clone(),
                    message: own_diag.message.clone(),
                    witness: Some(format!(
                        "node {} variable `{}`",
                        own_diag.node_id, own_diag.var
                    )),
                    fix_hint: ownership_fix_hint(&own_diag.code, &own_diag.var),
                });
            }
        }

        // 3. Compile every `Expr::Match` in the function (including nested matches)
        // via Maranget decision trees, verifying exhaustiveness and redundant arms.
        let mut pattern_reports = Vec::new();
        let mut var_types = initial_var_types(func);
        collect_and_compile_matches_block(
            &func.body,
            &func.name,
            &ctors,
            &mut var_types,
            &mut pattern_reports,
            &mut opt_stats.warnings,
            &mut diagnostics,
        );

        total_constants_folded += opt_stats.constants_folded;
        total_dead_stmts_removed += opt_stats.dead_stmts_removed;

        functions.insert(
            func.name.clone(),
            MirCompiledFn {
                name: func.name.clone(),
                mir,
                opt_stats,
                ownership,
                pattern_reports,
            },
        );
    }

    // 4. Execute live Zone A (M0-ANF) zero-heap-allocation & static stack-bound verification.
    if (!program.functions.is_empty()
        || !program.designs.is_empty()
        || !program.records.is_empty()
        || !program.enums.is_empty())
        && let Err(zone_a_errs) = lower_p1_program_to_mir(program, "")
    {
        let design_has_heap_collection = design_uses_dynamic_collection(program);
        for err_msg in zone_a_errs {
            if err_msg.starts_with("E-MIR-ZONE-A-HEAP-ALLOC") {
                let is_zone_b_collection = !design_has_heap_collection
                    && (err_msg.contains("`Vec<...>`")
                        || err_msg.contains("`BTreeMap<...>`")
                        || err_msg.contains("`BTreeSet<...>`"));
                if !is_zone_b_collection {
                    diagnostics.push(MirDiagnostic {
                            code: "E-MIR-ZONE-A-HEAP-ALLOC".to_string(),
                            function: "<zone_a>".to_string(),
                            message: err_msg,
                            witness: Some("Zone A M0-ANF zero-allocation check".to_string()),
                            fix_hint: "Replace dynamic heap allocation with fixed-capacity core_m0 `Bounded*` types or move out of Zone A.".to_string(),
                        });
                }
            } else if err_msg.starts_with("E-MEM-STACK-OVERFLOW") {
                diagnostics.push(MirDiagnostic {
                        code: "E-MEM-STACK-OVERFLOW".to_string(),
                        function: "<zone_a>".to_string(),
                        message: err_msg,
                        witness: Some(format!(
                            "max stack budget = {P1_MIR_MAX_STACK_BYTES} bytes"
                        )),
                        fix_hint: "Reduce local stack frame sizes to stay within the 16 KiB Zone A stack budget.".to_string(),
                    });
            }
        }
    }

    if diagnostics.is_empty() {
        Ok(MirProgram {
            functions,
            total_constants_folded,
            total_dead_stmts_removed,
        })
    } else {
        Err(diagnostics)
    }
}

// ============================================================================
// Enum & Diagnostic Helpers
// ============================================================================

fn type_uses_dynamic_collection(ty: &Type) -> bool {
    match ty {
        Type::Int | Type::Bool | Type::Named(_) => false,
        Type::Generic { name, args } => {
            matches!(name.as_str(), "Vec" | "BTreeMap" | "BTreeSet")
                || args.iter().any(type_uses_dynamic_collection)
        }
    }
}

fn design_uses_dynamic_collection(program: &Program) -> bool {
    program.designs.iter().any(|design| {
        design
            .states
            .iter()
            .any(|st| type_uses_dynamic_collection(&st.ty))
            || design
                .transitions
                .iter()
                .any(|tr| type_uses_dynamic_collection(&tr.param_ty))
    })
}

fn build_type_constructors(program: &Program) -> TypeConstructors {
    let mut ctors = TypeConstructors::new();
    for enum_decl in &program.enums {
        let sigs = enum_decl
            .variants
            .iter()
            .map(|variant| CtorSig {
                name: variant.clone(),
                arity: 0,
            })
            .collect();
        ctors.insert(enum_decl.name.clone(), sigs);
    }
    ctors
}

fn build_enum_discriminants(program: &Program) -> BTreeMap<(String, String), i128> {
    let mut map = BTreeMap::new();
    for enum_decl in &program.enums {
        for (idx, variant) in enum_decl.variants.iter().enumerate() {
            map.insert((enum_decl.name.clone(), variant.clone()), idx as i128);
        }
    }
    map
}

fn initial_var_types(func: &FnDecl) -> BTreeMap<String, Type> {
    let mut env = BTreeMap::new();
    for param in &func.params {
        env.insert(param.name.clone(), param.ty.clone());
    }
    env
}

fn extract_mir_error_witness(err_msg: &str) -> Option<String> {
    for marker in ["overflow (", "division by zero ("] {
        if let Some(pos) = err_msg.find(marker) {
            let start = pos + marker.len();
            if let Some(end_rel) = err_msg[start..].find(')') {
                let inner = err_msg[start..start + end_rel].trim();
                if !inner.is_empty() {
                    return Some(inner.to_string());
                }
            }
        }
    }

    if let Some(pos) = err_msg.find("for operand ") {
        let rest = &err_msg[pos + "for operand ".len()..];
        let operand = rest.split_whitespace().next().unwrap_or_default();
        if !operand.is_empty() {
            if let Some(op_pos) = rest.find("in `") {
                let op_rest = &rest[op_pos + "in `".len()..];
                if let Some(op_end) = op_rest.find('`') {
                    let op_sym = &op_rest[..op_end];
                    return Some(format!("operand {operand} in `{op_sym}`"));
                }
            }
            return Some(format!("operand {operand}"));
        }
    }

    if err_msg.starts_with("E-MIR-DIV-ZERO") {
        return Some("divisor = 0".to_string());
    }

    None
}

fn mir_error_to_diagnostic(func_name: &str, err_msg: String) -> MirDiagnostic {
    let code = err_msg
        .split(':')
        .next()
        .filter(|prefix| prefix.starts_with("E-"))
        .unwrap_or("E-MIR-OPT")
        .to_string();

    let witness = extract_mir_error_witness(&err_msg);

    let fix_hint = match code.as_str() {
        "E-MIR-DIV-ZERO" | ERR_MIR_CONST_DIV_ZERO => {
            "Ensure the divisor is proven non-zero before dividing.".to_string()
        }
        "E-MIR-OVERFLOW" | ERR_MIR_CONST_OVERFLOW => {
            "Keep compile-time arithmetic operands and results within signed bounds.".to_string()
        }
        "E-MIR-TYPE" => {
            "Ensure branch conditions evaluate to Bool and binary operands have matching types."
                .to_string()
        }
        _ => "Inspect the MIR expression and operands in this function.".to_string(),
    };

    MirDiagnostic {
        code,
        function: func_name.to_string(),
        message: err_msg,
        witness,
        fix_hint,
    }
}

fn ownership_fix_hint(code: &str, var: &str) -> String {
    match code {
        ERR_OWN_UNINIT => {
            format!("Initialize `{var}` on all control-flow paths before reading or moving it.")
        }
        ERR_OWN_USE_AFTER_MOVE => {
            format!("Avoid using `{var}` after it has been moved, or borrow it instead.")
        }
        ERR_OWN_MOVE_IN_LOOP => format!(
            "Re-initialize `{var}` before the next loop iteration or borrow it inside the loop."
        ),
        ERR_OWN_PARTIAL_MOVE => {
            format!("Do not use `{var}` as a whole after moving one or more of its fields.")
        }
        _ => format!("Review ownership and initialization of `{var}`."),
    }
}

/// Deterministic 32-bit FNV-1a hash of a string literal, guaranteed to fit
/// safely inside `i64` for MIR constant operands.
fn deterministic_str_tag(s: &str) -> i128 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in s.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    i128::from(hash)
}


// ============================================================================
// Part 4: P-1 Stage 4 MIR/M0-ANF Lowering (Submodule)
// ============================================================================

#[path = "../../passes/mir_pass.rs"]
mod p1_mir_pass;
pub use p1_mir_pass::*;

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests;
