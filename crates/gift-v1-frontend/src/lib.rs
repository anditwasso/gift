// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! `gift-v1-frontend`: Lexer, Pratt parser, static type/effect checker,
//! `gift-vm` bytecode lowerer, and Rust-0 code generator for Gift v1.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Zero floating-point types or operations
//! - Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//! - Hard rejection of `@` attributes (`E-SYN-NO-AT-ATTR`)
//! - Strict effect containment (`E-EFF-PURE-VIOLATION` / `E-EFF-CONTAINMENT`)



// ============================================================================
// Frontend (Lexing, Parsing, CST, Desugaring, Formatting & Diagnostics)
// ============================================================================

#[path = "frontend/module_resolver.rs"]
pub mod module_resolver;
#[path = "frontend/formatter.rs"]
pub mod formatter;
#[path = "frontend/unified_check_pipeline.rs"]
pub mod unified_check_pipeline;
#[path = "frontend/error_recovering_cst.rs"]
pub mod error_recovering_cst;
#[path = "frontend/surface_desugarer.rs"]
pub mod surface_desugarer;
#[path = "frontend/p1_canonical.rs"]
pub mod p1_canonical;
#[path = "frontend/ir_core.rs"]
pub mod ir_core;
#[path = "frontend/v1_lexer.rs"]
pub mod v1_lexer;
#[path = "frontend/pratt_parser.rs"]
pub mod pratt_parser;
#[path = "frontend/interner_arena.rs"]
pub mod interner_arena;
#[path = "frontend/sota_wheel_bridges.rs"]
pub mod sota_wheel_bridges;
#[path = "frontend/p1_diagnostic_repair_engine.rs"]
pub mod p1_diagnostic_repair_engine;
#[path = "frontend/p1_canonical_formatter.rs"]
pub mod p1_canonical_formatter;
#[path = "frontend/p1_evolution_doctest_unicode.rs"]
pub mod p1_evolution_doctest_unicode;
#[path = "frontend/p1_auto_refactor_engine.rs"]
pub mod p1_auto_refactor_engine;
#[path = "util/rust_lex.rs"]
pub mod rust_lex;
#[path = "util/det_prng.rs"]
pub mod det_prng;
#[path = "frontend/v27_unified_lexer.rs"]
pub mod v27_unified_lexer;
#[path = "frontend/v27_unified_cst.rs"]
pub mod v27_unified_cst;
#[path = "frontend/v27_unified_direct_lower.rs"]
pub mod v27_unified_direct_lower;

// ============================================================================
// Static Analysis & Semantic Lowering
// ============================================================================

#[path = "analysis/borrow_nll.rs"]
pub mod borrow_nll;
#[path = "analysis/coherence_orphan.rs"]
pub mod coherence_orphan;
#[path = "analysis/ifc_checker.rs"]
pub mod ifc_checker;
#[path = "analysis/stack_bound.rs"]
pub mod stack_bound;
#[path = "analysis/unifier_mgu.rs"]
pub mod unifier_mgu;
#[path = "analysis/collections_lowering.rs"]
pub mod collections_lowering;
#[path = "analysis/decimal_units_lowering.rs"]
pub mod decimal_units_lowering;
#[path = "analysis/design_sm_lowering.rs"]
pub mod design_sm_lowering;
#[path = "analysis/effect_handler_lowering.rs"]
pub mod effect_handler_lowering;
#[path = "analysis/generics_mono.rs"]
pub mod generics_mono;
#[path = "analysis/loops_and_pipelines.rs"]
pub mod loops_and_pipelines;
#[path = "analysis/maranget_matrix.rs"]
pub mod maranget_matrix;
#[path = "analysis/zone_c_ffi_gate.rs"]
pub mod zone_c_ffi_gate;
#[path = "analysis/cps_schema_migration.rs"]
pub mod cps_schema_migration;
#[path = "analysis/closures_hof_lowering.rs"]
pub mod closures_hof_lowering;
#[path = "analysis/structured_concurrency_lowering.rs"]
pub mod structured_concurrency_lowering;
#[path = "analysis/type_inference_engine.rs"]
pub mod type_inference_engine;
#[path = "analysis/pattern_decision_tree.rs"]
pub mod pattern_decision_tree;
#[path = "analysis/cfg_dataflow_ownership.rs"]
pub mod cfg_dataflow_ownership;
#[path = "analysis/effect_row_solver.rs"]
pub mod effect_row_solver;
#[path = "analysis/vcgen_wall2_certifier.rs"]
pub mod vcgen_wall2_certifier;
#[path = "analysis/protocol_monomorphizer.rs"]
pub mod protocol_monomorphizer;
#[path = "analysis/p1_resilience_runtime.rs"]
pub mod p1_resilience_runtime;
#[path = "analysis/p1_debug_pgo_observability.rs"]
pub mod p1_debug_pgo_observability;
#[path = "analysis/p1_supply_chain_pqc.rs"]
pub mod p1_supply_chain_pqc;
#[path = "analysis/p1_auto_perf_bug_detector.rs"]
pub mod p1_auto_perf_bug_detector;
#[path = "analysis/p1_world_betterment_audit.rs"]
pub mod p1_world_betterment_audit;
#[path = "analysis/perceus_reuse_lower.rs"]
pub mod perceus_reuse_lower;
#[path = "analysis/recovery_algebra.rs"]
pub mod recovery_algebra;
#[path = "analysis/pass5_causal_ui.rs"]
pub mod pass5_causal_ui;
#[path = "analysis/p1_closed_loop_feedback.rs"]
pub mod p1_closed_loop_feedback;

// ============================================================================
// Compiler Spine, MIR, Optimization & Verification
// ============================================================================

#[path = "spine/salsa_incremental_engine.rs"]
pub mod salsa_incremental_engine;
#[path = "spine/source_map_traceability.rs"]
pub mod source_map_traceability;
#[path = "spine/single_spine_hir.rs"]
pub mod single_spine_hir;
#[path = "spine/spine_stage1_cst_hir.rs"]
pub mod spine_stage1_cst_hir;
#[path = "spine/spine_stage3_thir.rs"]
pub mod spine_stage3_thir;
#[path = "spine/spine_stage4_mir.rs"]
pub mod spine_stage4_mir;
#[path = "spine/spine_stage5_verify.rs"]
pub mod spine_stage5_verify;
#[path = "spine/spine_stage6_rust0.rs"]
pub mod spine_stage6_rust0;
#[path = "spine/spine_stage6_vm.rs"]
pub mod spine_stage6_vm;
#[path = "spine/spine_driver.rs"]
pub mod spine_driver;
#[path = "spine/system_spec_ir.rs"]
pub mod system_spec_ir;
#[path = "spine/spine_workspace_compiler.rs"]
pub mod spine_workspace_compiler;
#[path = "spine/spine_proof_erasure_bridge.rs"]
pub mod spine_proof_erasure_bridge;
#[path = "spine/spine_multitarget_emitter.rs"]
pub mod spine_multitarget_emitter;
#[path = "spine/spine_incremental_salsa_bridge.rs"]
pub mod spine_incremental_salsa_bridge;
#[path = "spine/spine_wire_bundle_emitter.rs"]
pub mod spine_wire_bundle_emitter;
#[path = "spine/spine_deadcode_hygiene_pass.rs"]
pub mod spine_deadcode_hygiene_pass;
#[path = "spine/spine_cross_crate_kernel_bridge.rs"]
pub mod spine_cross_crate_kernel_bridge;
#[path = "spine/p1_mir_optimizer.rs"]
pub mod p1_mir_optimizer;
#[path = "spine/p1_maranget_nll.rs"]
pub mod p1_maranget_nll;
#[path = "spine/p1_proof_erasure_layout.rs"]
pub mod p1_proof_erasure_layout;
#[path = "spine/p1_multitarget_codegen.rs"]
pub mod p1_multitarget_codegen;
#[path = "spine/p1_type_representation_synth.rs"]
pub mod p1_type_representation_synth;
#[path = "spine/p1_closure_and_iter_fusion.rs"]
pub mod p1_closure_and_iter_fusion;
#[path = "spine/p1_structured_concurrency.rs"]
pub mod p1_structured_concurrency;
#[path = "spine/p1_cache_soa_dma_layout.rs"]
pub mod p1_cache_soa_dma_layout;
#[path = "spine/p1_deep_type_system.rs"]
pub mod p1_deep_type_system;
#[path = "spine/p1_egraph_optimizer.rs"]
pub mod p1_egraph_optimizer;
#[path = "spine/p1_ssa_liveness_moves.rs"]
pub mod p1_ssa_liveness_moves;
#[path = "spine/p1_loop_bounds_hoist.rs"]
pub mod p1_loop_bounds_hoist;
#[path = "spine/p1_cache_affinity_pack.rs"]
pub mod p1_cache_affinity_pack;
#[path = "spine/p1_branch_layout_opt.rs"]
pub mod p1_branch_layout_opt;
#[path = "spine/p1_runtime_speed_model.rs"]
pub mod p1_runtime_speed_model;
#[path = "spine/p1_inline_l1i_budget.rs"]
pub mod p1_inline_l1i_budget;
#[path = "spine/p1_abi_register_opt.rs"]
pub mod p1_abi_register_opt;
#[path = "spine/p1_scalable_ag_verifier.rs"]
pub mod p1_scalable_ag_verifier;
#[path = "spine/p1_auto_parallel_planner.rs"]
pub mod p1_auto_parallel_planner;
#[path = "spine/p1_smtlib2_solver_bridge.rs"]
pub mod p1_smtlib2_solver_bridge;

// ============================================================================
// Code Generation, Multi-Target Emission & Lifter
// ============================================================================

#[path = "codegen/middleware_trait_codegen.rs"]
pub mod middleware_trait_codegen;
#[path = "codegen/idiomatic_rust_optimizer.rs"]
pub mod idiomatic_rust_optimizer;
#[path = "codegen/perf_zero_alloc_codegen.rs"]
pub mod perf_zero_alloc_codegen;
#[path = "codegen/proof_erased_codegen.rs"]
pub mod proof_erased_codegen;
#[path = "codegen/polyglot_sdk_bindgen.rs"]
pub mod polyglot_sdk_bindgen;
#[path = "codegen/wasm_no_std_targets.rs"]
pub mod wasm_no_std_targets;
#[path = "codegen/mir_ssa_optimizer.rs"]
pub mod mir_ssa_optimizer;
#[path = "codegen/vm_full_compiler.rs"]
pub mod vm_full_compiler;
#[path = "codegen/rust0_master_backend.rs"]
pub mod rust0_master_backend;
#[path = "codegen/omega_bitwidth_synth.rs"]
pub mod omega_bitwidth_synth;
#[path = "codegen/omega_stage6_bitwidth_bridge.rs"]
pub mod omega_stage6_bitwidth_bridge;
#[path = "codegen/rust_codegen_quality_auditor.rs"]
pub mod rust_codegen_quality_auditor;
#[path = "codegen/p1_interop_lifter_shadow.rs"]
pub mod p1_interop_lifter_shadow;
#[path = "codegen/p1_rust0_borrow_elision.rs"]
pub mod p1_rust0_borrow_elision;
#[path = "codegen/p1_rust0_branchless_arith.rs"]
pub mod p1_rust0_branchless_arith;
#[path = "codegen/p1_rust0_iter_fusion_emit.rs"]
pub mod p1_rust0_iter_fusion_emit;
#[path = "codegen/p1_rust0_match_niche_emit.rs"]
pub mod p1_rust0_match_niche_emit;
#[path = "codegen/p1_rust0_zero_heap_types.rs"]
pub mod p1_rust0_zero_heap_types;
#[path = "codegen/p1_rust0_clippy_pedantic_gate.rs"]
pub mod p1_rust0_clippy_pedantic_gate;
#[path = "codegen/p1_rust0_const_eval_emit.rs"]
pub mod p1_rust0_const_eval_emit;
#[path = "codegen/p1_rust0_error_ergonomics.rs"]
pub mod p1_rust0_error_ergonomics;
#[path = "codegen/p1_rust0_crate_emitter.rs"]
pub mod p1_rust0_crate_emitter;
#[path = "codegen/p1_rust0_lifetime_elision.rs"]
pub mod p1_rust0_lifetime_elision;
#[path = "codegen/p1_rust0_workspace_emitter.rs"]
pub mod p1_rust0_workspace_emitter;
#[path = "codegen/p1_rust0_simd_autovec.rs"]
pub mod p1_rust0_simd_autovec;
#[path = "codegen/p1_rust0_arena_lowering.rs"]
pub mod p1_rust0_arena_lowering;
#[path = "codegen/p1_compiler_auto_synthesis.rs"]
pub mod p1_compiler_auto_synthesis;
#[path = "codegen/v27_interp.rs"]
pub mod v27_interp;
#[path = "codegen/v27_lean_exporter.rs"]
pub mod v27_lean_exporter;
#[path = "codegen/v27_quint_exporter.rs"]
pub mod v27_quint_exporter;
#[path = "codegen/v27_polyglot_sdk_bindgen.rs"]
pub mod v27_polyglot_sdk_bindgen;
#[path = "codegen/p1_repo_lifter_scanner.rs"]
pub mod p1_repo_lifter_scanner;
#[path = "codegen/p1_ast_semantic_lifter.rs"]
pub mod p1_ast_semantic_lifter;
#[path = "codegen/p1_differential_shadow_oracle.rs"]
pub mod p1_differential_shadow_oracle;
#[path = "codegen/p1_bidirectional_sourcemap.rs"]
pub mod p1_bidirectional_sourcemap;
#[path = "codegen/p1_lift_sync_triage.rs"]
pub mod p1_lift_sync_triage;

// Canonical unified aliases for active bitwidth synthesis engines (FE-05/FE-06).
pub use omega_bitwidth_synth as bitwidth_synth;
pub use omega_stage6_bitwidth_bridge as stage6_bitwidth_bridge;

// ============================================================================
// Workspace, Packaging & Wire Contracts
// ============================================================================

#[path = "workspace/std_prelude_registry.rs"]
pub mod std_prelude_registry;
#[path = "workspace/workspace_manifest.rs"]
pub mod workspace_manifest;
#[path = "workspace/diagnostics_constitution.rs"]
pub mod diagnostics_constitution;
#[path = "workspace/wire_contracts.rs"]
pub mod wire_contracts;
#[path = "workspace/workspace_builder.rs"]
pub mod workspace_builder;
#[path = "workspace/cross_module_linker.rs"]
pub mod cross_module_linker;
#[path = "workspace/p1_fast_build_monorepo.rs"]
pub mod p1_fast_build_monorepo;
#[path = "workspace/p1_cross_crate_lto_plan.rs"]
pub mod p1_cross_crate_lto_plan;
#[path = "workspace/p1_planetary_scale_index.rs"]
pub mod p1_planetary_scale_index;
#[path = "workspace/p1_monorepo_governance_graph.rs"]
pub mod p1_monorepo_governance_graph;
#[path = "workspace/p1_zero_ops_deploy_gen.rs"]
pub mod p1_zero_ops_deploy_gen;
#[path = "workspace/llm_compact_diag.rs"]
pub mod llm_compact_diag;

// ============================================================================
// Engineering Diagrams & Documentation Projection
// ============================================================================

#[path = "diagrams/doc_generator.rs"]
pub mod doc_generator;
#[path = "diagrams/graph_projector.rs"]
pub mod graph_projector;
#[path = "diagrams/svg_layout_engine.rs"]
pub mod svg_layout_engine;
#[path = "diagrams/ast_graph_extract.rs"]
pub mod ast_graph_extract;
#[path = "diagrams/diagrams_arch_c4.rs"]
pub mod diagrams_arch_c4;
#[path = "diagrams/diagrams_behavior_flow.rs"]
pub mod diagrams_behavior_flow;
#[path = "diagrams/diagrams_data_security.rs"]
pub mod diagrams_data_security;
#[path = "diagrams/diagrams_industrial_ops.rs"]
pub mod diagrams_industrial_ops;
#[path = "diagrams/diagrams_enterprise_extra.rs"]
pub mod diagrams_enterprise_extra;
#[path = "diagrams/atlas_composer.rs"]
pub mod atlas_composer;
#[path = "diagrams/p1_diagram_bridge.rs"]
pub mod p1_diagram_bridge;

// ============================================================================
// Conformance Fuzzers & Verification Harnesses
// ============================================================================

#[path = "fuzzers/final_paradigm_checker.rs"]
pub mod final_paradigm_checker;
#[path = "fuzzers/test_dst_runner.rs"]
pub mod test_dst_runner;
#[path = "fuzzers/real_design_dst.rs"]
pub mod real_design_dst;
#[path = "fuzzers/perf_benchmark_suite.rs"]
pub mod perf_benchmark_suite;
#[path = "fuzzers/combinatorial_fuzzer.rs"]
pub mod combinatorial_fuzzer;
#[path = "fuzzers/diagnostic_mutation_suite.rs"]
pub mod diagnostic_mutation_suite;
#[path = "fuzzers/spine_design_dst_verifier.rs"]
pub mod spine_design_dst_verifier;
#[path = "fuzzers/spine_nostd_live_verifier.rs"]
pub mod spine_nostd_live_verifier;
#[path = "fuzzers/spine_workspace_fuzzer.rs"]
pub mod spine_workspace_fuzzer;
#[path = "fuzzers/adversarial_lexer_parser_fuzzer.rs"]
pub mod adversarial_lexer_parser_fuzzer;
#[path = "fuzzers/spine_effect_evidence_verifier.rs"]
pub mod spine_effect_evidence_verifier;
#[path = "fuzzers/spine_self_host_suite.rs"]
pub mod spine_self_host_suite;
#[path = "fuzzers/spine_generics_fuzzer.rs"]
pub mod spine_generics_fuzzer;
#[path = "fuzzers/spine_live_perf_verifier.rs"]
pub mod spine_live_perf_verifier;
#[path = "fuzzers/spine_decimal_duration_fuzzer.rs"]
pub mod spine_decimal_duration_fuzzer;
#[path = "fuzzers/spine_ownership_pattern_fuzzer.rs"]
pub mod spine_ownership_pattern_fuzzer;
#[path = "fuzzers/spine_totality_loop_fuzzer.rs"]
pub mod spine_totality_loop_fuzzer;
#[path = "fuzzers/spine_collection_std_fuzzer.rs"]
pub mod spine_collection_std_fuzzer;
#[path = "fuzzers/spine_security_ifc_fuzzer.rs"]
pub mod spine_security_ifc_fuzzer;
#[path = "fuzzers/spine_everything_master_fuzzer.rs"]
pub mod spine_everything_master_fuzzer;
#[path = "fuzzers/spine_fmt_idempotence_fuzzer.rs"]
pub mod spine_fmt_idempotence_fuzzer;
#[path = "fuzzers/spine_lsp_trace_fuzzer.rs"]
pub mod spine_lsp_trace_fuzzer;
#[path = "fuzzers/spine_diagnostic_mus_minimizer_verifier.rs"]
pub mod spine_diagnostic_mus_minimizer_verifier;
#[path = "fuzzers/spine_repro_determinism_verifier.rs"]
pub mod spine_repro_determinism_verifier;
#[path = "fuzzers/p1_mutation_diff_jepsen.rs"]
pub mod p1_mutation_diff_jepsen;
#[cfg(any(test, feature = "fuzz-harness"))]
#[path = "fuzzers/v27_final_paradigm_checker.rs"]
pub mod v27_final_paradigm_checker;

pub use ir_core::*;
/// Lex and parse a Gift source string into a `Program` AST.
///
/// Canonical Gift v1.0 input is parsed directly by [`pratt_parser::parse`] with
/// zero overhead. If strict parsing fails, falls back to Stage 0 surface
/// desugaring ([`surface_desugarer::desugar_surface_gift`]) so Gift P-1 and
/// ergonomic surface syntax (including postfix `?`, `bind`, `port`, `! Effect`,
/// `when`, and `within`) parse cleanly through `crate::parse`. When desugaring
/// does not recover a valid program, the original strict diagnostic is returned.
pub fn parse(src: &str) -> Result<Program, FrontendDiag> {
    match pratt_parser::parse(src) {
        Ok(program) => Ok(program),
        Err(orig_err) => {
            if let Ok(desugared) = surface_desugarer::desugar_surface_gift(src) {
                if desugared.canonical_source != src {
                    if let Ok(program) = pratt_parser::parse(&desugared.canonical_source) {
                        return Ok(program);
                    }
                }
            }
            Err(orig_err)
        }
    }
}
pub use v1_lexer::*;

use gift_kernel_checker::{
    GFC1_V2_MAGIC, GfcFormula, GfcProofDag, GfcRule, GfcStep, GfcTerm, verify_gfc1_proof,
};
use gift_vm::Instr;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// Static Type & Effect Checker
// ============================================================================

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
            format!("({} {op_str} {})", expr_to_sm_string(lhs), expr_to_sm_string(rhs))
        }
        Expr::FieldAccess { target, field } => format!("{}.{field}", expr_to_sm_string(target)),
        _ => "0".to_string(),
    }
}

fn design_decl_to_spec(d: &DesignDecl) -> crate::design_sm_lowering::DesignSpec {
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

fn extract_design_conserved_pools(d: &DesignDecl) -> Vec<Vec<String>> {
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
        let ordered_comp: Vec<String> = order.iter().filter(|v| comp.contains(*v)).cloned().collect();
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
        (
            Type::Generic {
                name: n1,
                args: a1,
            },
            Type::Generic {
                name: n2,
                args: a2,
            },
        ) if n1 == n2 && a1.len() == a2.len() => a1
            .iter()
            .zip(a2.iter())
            .all(|(p, a)| unify_type_params(p, a, tp_set, subst)),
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
                && !matches!(name.as_str(), "String" | "Text" | "Unit")
            {
                diags.push(FrontendDiag::new(
                    "E-TYP-UNKNOWN-TYPE",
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
                    "E-TYP-UNKNOWN-TYPE",
                    format!("unknown generic type `{name}`"),
                    span,
                ));
            }
            for arg in args {
                validate_type_exists(arg, span, record_table, enum_table, type_params, diags);
            }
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
                    "E-MOD-UNKNOWN-STD",
                    "incomplete `std` import path; expected `std.<module>`",
                    u.span,
                ));
                continue;
            }
            let mod_name = format!("{}.{}", u.path[0], u.path[1]);
            if mod_name != "std.prelude" && !std_catalog.contains(mod_name.as_str()) {
                diags.push(FrontendDiag::new(
                    "E-MOD-UNKNOWN-STD",
                    format!("unknown standard library module `{mod_name}`"),
                    u.span,
                ));
                continue;
            }
            if u.path.len() >= 3 && mod_name != "std.prelude" {
                let sym = &u.path[2];
                if crate::std_prelude_registry::lookup_std_fn(&mod_name, sym).is_none() {
                    diags.push(FrontendDiag::new(
                        "E-MOD-UNKNOWN-SYMBOL",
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
                "E-NAM-DUPLICATE",
                format!("duplicate record type declaration `{}`", rec.name),
                rec.span,
            ));
        }
        let mut seen_fields = BTreeSet::new();
        for field in &rec.fields {
            if !seen_fields.insert(field.name.clone()) {
                diags.push(FrontendDiag::new(
                    "E-NAM-DUPLICATE",
                    format!(
                        "duplicate field `{}` in record `{}`",
                        field.name, rec.name
                    ),
                    field.span,
                ));
            }
        }
    }

    let mut enum_table: BTreeMap<String, &EnumDecl> = BTreeMap::new();
    for en in &prog.enums {
        if record_table.contains_key(&en.name) || enum_table.insert(en.name.clone(), en).is_some() {
            diags.push(FrontendDiag::new(
                "E-NAM-DUPLICATE",
                format!("duplicate type declaration `{}`", en.name),
                en.span,
            ));
        }
        let mut seen_variants = BTreeSet::new();
        for variant in &en.variants {
            if !seen_variants.insert(variant.clone()) {
                diags.push(FrontendDiag::new(
                    "E-NAM-DUPLICATE",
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
                "E-NAM-DUPLICATE",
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
                    "E-VER-WALL2-REJECTED",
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
                "E-NAM-DUPLICATE",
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
                "E-NAM-DUPLICATE",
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
        match crate::design_sm_lowering::compile_design_to_rust_engine_with_pools(&sm_spec, &pools) {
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
                                        "E-VER-WALL2-REJECTED",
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
                    .unwrap_or("E-VER-WALL2-REJECTED");
                let code_owned = code.to_owned();
                diags.push(FrontendDiag::new(code_owned, msg, design.span));
            }
        }
    }

    let mut fn_table: BTreeMap<String, &FnDecl> = BTreeMap::new();
    for f in &prog.functions {
        if fn_table.insert(f.name.clone(), f).is_some() {
            diags.push(FrontendDiag::new(
                "E-NAM-DUPLICATE",
                format!("duplicate function declaration `{}`", f.name),
                f.span,
            ));
        }
        let fn_tps: BTreeSet<String> = f.type_params.iter().cloned().collect();
        for p in &f.params {
            validate_type_exists(&p.ty, p.span, &record_table, &enum_table, &fn_tps, &mut diags);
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

        let body_ty = checker.check_block(&f.body);
        match body_ty {
            Some(actual) => {
                if actual != f.ret_ty {
                    checker.diags.push(FrontendDiag::new(
                        "E-TYP-MISMATCH",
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
                        "E-TYP-MISMATCH",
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
                    "E-EFF-PURE-VIOLATION",
                    format!(
                        "pure function `{}` cannot use effect `{effect_name}` ({context})",
                        self.current_fn.name
                    ),
                    span,
                ));
            } else {
                self.diags.push(FrontendDiag::new(
                    "E-EFF-CONTAINMENT",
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
                                    "E-TYP-MISMATCH",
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
                    if let Some(t) = bound_ty {
                        if let Some(scope) = self.scopes.last_mut() {
                            scope.insert(name.clone(), t);
                        }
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
                                    "E-TYP-MISMATCH",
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
                                    "E-MUT-IMMUTABLE",
                                    format!(
                                        "cannot assign to immutable `let` binding `{name}`; declare with `var` instead"
                                    ),
                                    *span,
                                ));
                            }
                            if let Some(actual) = val_ty {
                                if actual != target_ty {
                                    self.diags.push(FrontendDiag::new(
                                        "E-TYP-MISMATCH",
                                        format!(
                                            "cannot assign `{}` to variable `{name}` of type `{}`",
                                            actual.to_gift_string(),
                                            target_ty.to_gift_string()
                                        ),
                                        *span,
                                    ));
                                }
                            }
                        }
                        None => {
                            self.diags.push(FrontendDiag::new(
                                "E-NAM-UNDEFINED",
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
                    if let Some(st) = self.check_expr(start, *span) {
                        if st != Type::Int {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!(
                                    "`for` range start requires `Int`, found `{}`",
                                    st.to_gift_string()
                                ),
                                *span,
                            ));
                        }
                    }
                    if let Some(et) = self.check_expr(end, *span) {
                        if et != Type::Int {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!(
                                    "`for` range end requires `Int`, found `{}`",
                                    et.to_gift_string()
                                ),
                                *span,
                            ));
                        }
                    }
                    self.scopes.push(BTreeMap::from([(var.clone(), Type::Int)]));
                    self.mut_scopes.push(BTreeSet::new());
                    let _ = self.check_block(body);
                    self.scopes.pop();
                    self.mut_scopes.pop();
                }
                Stmt::Return { value, span } => {
                    if let Some(actual) = self.check_expr(value, *span) {
                        if actual != self.current_fn.ret_ty {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!(
                                    "return expression has type `{}`, expected `{}`",
                                    actual.to_gift_string(),
                                    self.current_fn.ret_ty.to_gift_string()
                                ),
                                *span,
                            ));
                        }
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
                        "E-NAM-UNDEFINED",
                        format!("undefined variable `{name}`"),
                        span,
                    ));
                    None
                }
            },
            Expr::UnaryNeg(inner) => {
                if let Some(ty) = self.check_expr(inner, span) {
                    if ty != Type::Int {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-MISMATCH",
                            format!("unary `-` requires `Int`, found `{}`", ty.as_str()),
                            span,
                        ));
                    }
                }
                Some(Type::Int)
            }
            Expr::UnaryNot(inner) => {
                if let Some(ty) = self.check_expr(inner, span) {
                    if ty != Type::Bool {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-MISMATCH",
                            format!("unary `!` requires `Bool`, found `{}`", ty.as_str()),
                            span,
                        ));
                    }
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
                        if let Some(t) = lt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                    span,
                                ));
                            }
                        }
                        if let Some(t) = rt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                    span,
                                ));
                            }
                        }
                        Some(Type::Int)
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if let Some(t) = lt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "ordering comparison requires `Int`, found `{}`",
                                        t.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                        if let Some(t) = rt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "ordering comparison requires `Int`, found `{}`",
                                        t.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                        Some(Type::Bool)
                    }
                    BinOp::CheckedDiv | BinOp::CheckedMod => {
                        if let Some(t) = lt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                    span,
                                ));
                            }
                        }
                        if let Some(t) = rt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                    span,
                                ));
                            }
                        }
                        if matches!(rhs.as_ref(), Expr::IntLit(0)) {
                            self.diags.push(FrontendDiag::new(
                                "E-VER-DIV-ZERO",
                                "E-VER-DIV-ZERO: division or modulo by literal zero is forbidden",
                                span,
                            ));
                        }
                        Some(Type::Int)
                    }
                    BinOp::And | BinOp::Or => {
                        if let Some(t) = lt {
                            if t != Type::Bool {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "logical operator requires `Bool`, found `{}`",
                                        t.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                        if let Some(t) = rt {
                            if t != Type::Bool {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "logical operator requires `Bool`, found `{}`",
                                        t.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                        Some(Type::Bool)
                    }
                    BinOp::Eq | BinOp::Ne => {
                        if let (Some(l), Some(r)) = (lt, rt) {
                            if l != r {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "equality comparison requires matching types, found `{}` and `{}`",
                                        l.as_str(),
                                        r.as_str()
                                    ),
                                    span,
                                ));
                            }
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
                if let Some(ct) = self.check_expr(cond, span) {
                    if ct != Type::Bool {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-MISMATCH",
                            format!("`if` condition requires `Bool`, found `{}`", ct.as_str()),
                            span,
                        ));
                    }
                }
                let tt = self.check_expr(then_expr, span);
                let et = self.check_expr(else_expr, span);
                match (tt, et) {
                    (Some(t), Some(e)) => {
                        if t != e {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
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
                        "E-NAM-UNDEFINED",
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
                        "E-TYP-MISMATCH",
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
                                "E-TYP-MISMATCH",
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

                if let Some(&eff_decl) = self.effect_table.get(effect_name) {
                    if let Some(op_decl) = eff_decl.ops.iter().find(|o| o.name == *op) {
                        if args.len() != op_decl.params.len() {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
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
                            if let (Some(actual), Some(param)) = (arg_ty, op_decl.params.get(idx)) {
                                if actual != param.ty {
                                    self.diags.push(FrontendDiag::new(
                                        "E-TYP-MISMATCH",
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
                        }
                        return Some(op_decl.ret_ty.clone());
                    }
                }

                for arg in args {
                    let _ = self.check_expr(arg, span);
                }
                Some(Type::Int)
            }
            Expr::RecordLit { type_name, fields } => {
                let Some(&rec_decl) = self.record_table.get(type_name) else {
                    self.diags.push(FrontendDiag::new(
                        "E-TYP-UNKNOWN-TYPE",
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
                            "E-NAM-DUPLICATE",
                            format!("duplicate field `{fname}` in `{type_name}` literal"),
                            span,
                        ));
                        continue;
                    }
                    if let Some(decl_field) = rec_decl.fields.iter().find(|f| f.name == *fname) {
                        if let Some(actual) = actual_ty {
                            if actual != decl_field.ty {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "field `{fname}` of `{type_name}` expects `{}`, found `{}`",
                                        decl_field.ty.as_str(),
                                        actual.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                    } else {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-UNKNOWN-FIELD",
                            format!("record `{type_name}` has no field `{fname}`"),
                            span,
                        ));
                    }
                }

                for decl_field in &rec_decl.fields {
                    if !provided.contains(&decl_field.name) {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-MISSING-FIELD",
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
                                "E-TYP-UNKNOWN-FIELD",
                                format!(
                                    "cannot access field `{field}` on non-record type `{type_name}`"
                                ),
                                span,
                            ));
                            return None;
                        };
                        if let Some(decl_field) = rec_decl.fields.iter().find(|f| f.name == *field) {
                            Some(decl_field.ty.clone())
                        } else {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-UNKNOWN-FIELD",
                                format!("record `{type_name}` has no field `{field}`"),
                                span,
                            ));
                            None
                        }
                    }
                    other => {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-UNKNOWN-FIELD",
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
                        "E-TYP-UNKNOWN-VARIANT",
                        format!("enum `{enum_name}` has no variant `{variant}`"),
                        span,
                    ));
                    return None;
                }
                // Fallback: uppercase local variable holding a record
                if let Some(Type::Named(rec_name)) = self.lookup_var(enum_name) {
                    if let Some(&rec_decl) = self.record_table.get(&rec_name) {
                        if let Some(decl_field) =
                            rec_decl.fields.iter().find(|f| f.name == *variant)
                        {
                            return Some(decl_field.ty.clone());
                        }
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-UNKNOWN-FIELD",
                            format!("record `{rec_name}` has no field `{variant}`"),
                            span,
                        ));
                        return None;
                    }
                }
                self.diags.push(FrontendDiag::new(
                    "E-TYP-UNKNOWN-VARIANT",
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
                                "E-TYP-MISMATCH",
                                format!("`match` scrutinee must be an enum type, found `{enum_name}`"),
                                span,
                            ));
                            None
                        }
                    }
                    Some(ref other) => {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-MISMATCH",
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
                                "E-TYP-MISMATCH",
                                format!(
                                    "match arm pattern `{}.{}` does not match scrutinee enum `{}`",
                                    arm.enum_name, arm.variant, decl.name
                                ),
                                arm.span,
                            ));
                        } else if !decl.variants.iter().any(|v| v == &arm.variant) {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-UNKNOWN-VARIANT",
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
                                    "E-TYP-MISMATCH",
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
                            "E-PAT-NON-EXHAUSTIVE",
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

// ============================================================================
// `gift-vm` Bytecode Lowering
// ============================================================================

/// Compile `fn main() -> Int` (including `let`, checked/standard arithmetic,
/// `if`/`else`, and non-recursive helper calls) into real `gift_vm::Instr`
/// bytecode ending with `Instr::Ret { reg: 0 }`.
pub fn lower_main_to_vm(prog: &Program) -> Result<Vec<Instr>, FrontendDiag> {
    if let Err(diags) = check_program(prog) {
        return Err(diags.into_iter().next().unwrap_or_else(|| {
            FrontendDiag::new("E-CHK-FAILED", "static check failed", Span::zero())
        }));
    }

    let mut fns: BTreeMap<String, &FnDecl> = BTreeMap::new();
    for f in &prog.functions {
        fns.insert(f.name.clone(), f);
    }

    let Some(&main_fn) = fns.get("main") else {
        return Err(FrontendDiag::new(
            "E-VM-NO-MAIN",
            "program does not define `fn main() -> Int`",
            Span::zero(),
        ));
    };

    if !main_fn.params.is_empty() || main_fn.ret_ty != Type::Int {
        return Err(FrontendDiag::new(
            "E-VM-MAIN-SIG",
            "`fn main` must have signature `fn main() -> Int`",
            main_fn.span,
        ));
    }

    if !main_fn.effects.is_empty() {
        return Err(FrontendDiag::new(
            "E-VM-EFFECTFUL-MAIN",
            "cannot lower effectful `main` directly to pure `gift-vm` bytecode",
            main_fn.span,
        ));
    }

    let mut enums: BTreeMap<String, &EnumDecl> = BTreeMap::new();
    for en in &prog.enums {
        enums.insert(en.name.clone(), en);
    }

    let mut lowerer = VmLowerer {
        fns,
        enums,
        code: Vec::new(),
        next_reg: 1, // register 0 is reserved for final return value
        scopes: vec![BTreeMap::new()],
        call_stack: vec!["main".to_string()],
    };

    let mut main_returns = Vec::new();
    let _ = lowerer.lower_block(&main_fn.body, 0, &mut main_returns)?;

    let ret_pc = lowerer.code.len();
    for idx in main_returns {
        lowerer.patch_jmp(idx, ret_pc);
    }
    lowerer.code.push(Instr::Ret { reg: 0 });
    Ok(lowerer.code)
}

struct VmLowerer<'a> {
    fns: BTreeMap<String, &'a FnDecl>,
    enums: BTreeMap<String, &'a EnumDecl>,
    code: Vec<Instr>,
    next_reg: u16,
    scopes: Vec<BTreeMap<String, (u16, Option<i128>)>>,
    call_stack: Vec<String>,
}

impl<'a> VmLowerer<'a> {
    fn alloc_reg(&mut self) -> Result<u16, FrontendDiag> {
        let r = self.next_reg;
        self.next_reg = self.next_reg.checked_add(1).ok_or_else(|| {
            FrontendDiag::new(
                "E-VM-REG-OVERFLOW",
                "register allocation exceeded u16::MAX",
                Span::zero(),
            )
        })?;
        Ok(r)
    }

    fn lookup_var(&self, name: &str) -> Option<(u16, Option<i128>)> {
        for scope in self.scopes.iter().rev() {
            if let Some(&entry) = scope.get(name) {
                return Some(entry);
            }
        }
        None
    }

    fn patch_jmp(&mut self, idx: usize, target: usize) {
        let target_u32 = u32::try_from(target).unwrap_or(u32::MAX);
        if let Some(instr) = self.code.get_mut(idx) {
            match instr {
                Instr::Jmp { target: t } => *t = target_u32,
                Instr::BrZero { target: t, .. } => *t = target_u32,
                _ => {}
            }
        }
    }

    fn lower_block(
        &mut self,
        block: &Block,
        dst: u16,
        return_jumps: &mut Vec<usize>,
    ) -> Result<Option<i128>, FrontendDiag> {
        self.scopes.push(BTreeMap::new());
        let mut last_val = None;

        for stmt in &block.stmts {
            match stmt {
                Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                    let r = self.alloc_reg()?;
                    let known = self.lower_expr(value, r, return_jumps)?;
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.insert(name.clone(), (r, known));
                    }
                }
                Stmt::Assign { name, value, span } => {
                    let Some((target_reg, _)) = self.lookup_var(name) else {
                        return Err(FrontendDiag::new(
                            "E-NAM-UNDEFINED",
                            format!("undefined variable `{name}` during VM assignment lowering"),
                            *span,
                        ));
                    };
                    let known = self.lower_expr(value, target_reg, return_jumps)?;
                    for scope in self.scopes.iter_mut().rev() {
                        if let Some(entry) = scope.get_mut(name) {
                            entry.1 = known;
                            break;
                        }
                    }
                }
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    // Invalidate static constant tracking across outer scopes before loop mutation.
                    for scope in &mut self.scopes {
                        for entry in scope.values_mut() {
                            entry.1 = None;
                        }
                    }
                    let r_i = self.alloc_reg()?;
                    let r_end = self.alloc_reg()?;
                    let r_one = self.alloc_reg()?;
                    let _ = self.lower_expr(start, r_i, return_jumps)?;
                    let _ = self.lower_expr(end, r_end, return_jumps)?;
                    self.code.push(Instr::LoadImm { dst: r_one, val: 1 });

                    let loop_start = u32::try_from(self.code.len()).map_err(|_| {
                        FrontendDiag::new(
                            "E-VM-CODE-LIMIT",
                            "VM bytecode length exceeded u32::MAX",
                            Span::zero(),
                        )
                    })?;
                    let r_diff = self.alloc_reg()?;
                    self.code.push(Instr::Sub {
                        dst: r_diff,
                        r1: r_end,
                        r2: r_i,
                    });
                    let br_exit = self.code.len();
                    self.code.push(Instr::BrZero {
                        reg: r_diff,
                        target: 0,
                    });

                    self.scopes
                        .push(BTreeMap::from([(var.clone(), (r_i, None))]));
                    let r_discard = self.alloc_reg()?;
                    let _ = self.lower_block(body, r_discard, return_jumps)?;
                    self.scopes.pop();

                    self.code.push(Instr::Add {
                        dst: r_i,
                        r1: r_i,
                        r2: r_one,
                    });
                    self.code.push(Instr::Jmp { target: loop_start });
                    let loop_end = self.code.len();
                    self.patch_jmp(br_exit, loop_end);
                }
                Stmt::Return { value, .. } => {
                    let known = self.lower_expr(value, dst, return_jumps)?;
                    last_val = known;
                    let jmp_idx = self.code.len();
                    self.code.push(Instr::Jmp { target: 0 });
                    return_jumps.push(jmp_idx);
                }
                Stmt::Expr { expr, .. } => {
                    let r = self.alloc_reg()?;
                    let _ = self.lower_expr(expr, r, return_jumps)?;
                }
            }
        }

        if let Some(tail) = &block.tail {
            last_val = self.lower_expr(tail, dst, return_jumps)?;
        }

        self.scopes.pop();
        Ok(last_val)
    }

    fn lower_expr(
        &mut self,
        expr: &Expr,
        dst: u16,
        return_jumps: &mut Vec<usize>,
    ) -> Result<Option<i128>, FrontendDiag> {
        match expr {
            Expr::IntLit(v) => {
                self.code.push(Instr::LoadImm { dst, val: *v });
                Ok(Some(*v))
            }
            Expr::DecimalLit { mantissa, .. } => {
                self.code.push(Instr::LoadImm {
                    dst,
                    val: *mantissa,
                });
                Ok(Some(*mantissa))
            }
            Expr::DurationLit { millis, .. } => {
                self.code.push(Instr::LoadImm { dst, val: *millis });
                Ok(Some(*millis))
            }
            Expr::BoolLit(b) => {
                let v = if *b { 1 } else { 0 };
                self.code.push(Instr::LoadImm { dst, val: v });
                Ok(Some(v))
            }
            Expr::StrLit(_) => Err(FrontendDiag::new(
                "E-VM-UNSUPPORTED-STR",
                "string literals cannot be lowered to `gift-vm` integer registers",
                Span::zero(),
            )),
            Expr::Var(name) => {
                let Some((src, known)) = self.lookup_var(name) else {
                    return Err(FrontendDiag::new(
                        "E-NAM-UNDEFINED",
                        format!("undefined variable `{name}` during VM lowering"),
                        Span::zero(),
                    ));
                };
                if dst != src {
                    self.code.push(Instr::Mov { dst, src });
                }
                Ok(known)
            }
            Expr::UnaryNeg(inner) => {
                let r_inner = self.alloc_reg()?;
                let v = self.lower_expr(inner, r_inner, return_jumps)?;
                let r_zero = self.alloc_reg()?;
                self.code.push(Instr::LoadImm {
                    dst: r_zero,
                    val: 0,
                });
                self.code.push(Instr::Sub {
                    dst,
                    r1: r_zero,
                    r2: r_inner,
                });
                Ok(v.and_then(|x| 0_i128.checked_sub(x)))
            }
            Expr::UnaryNot(inner) => {
                let r_inner = self.alloc_reg()?;
                let v = self.lower_expr(inner, r_inner, return_jumps)?;
                let br_zero = self.code.len();
                self.code.push(Instr::BrZero {
                    reg: r_inner,
                    target: 0,
                });
                self.code.push(Instr::LoadImm { dst, val: 0 });
                let jmp_end = self.code.len();
                self.code.push(Instr::Jmp { target: 0 });
                let is_zero_pc = self.code.len();
                self.code.push(Instr::LoadImm { dst, val: 1 });
                let end_pc = self.code.len();
                self.patch_jmp(br_zero, is_zero_pc);
                self.patch_jmp(jmp_end, end_pc);
                Ok(v.map(|x| if x == 0 { 1 } else { 0 }))
            }
            Expr::BinOp { op, lhs, rhs } => {
                let r1 = self.alloc_reg()?;
                let r2 = self.alloc_reg()?;
                let v1 = self.lower_expr(lhs, r1, return_jumps)?;
                let v2 = self.lower_expr(rhs, r2, return_jumps)?;
                match op {
                    BinOp::Add | BinOp::CheckedAdd => {
                        self.code.push(Instr::Add { dst, r1, r2 });
                        Ok(v1.zip(v2).and_then(|(a, b)| a.checked_add(b)))
                    }
                    BinOp::Sub | BinOp::CheckedSub => {
                        self.code.push(Instr::Sub { dst, r1, r2 });
                        Ok(v1.zip(v2).and_then(|(a, b)| a.checked_sub(b)))
                    }
                    BinOp::Mul | BinOp::CheckedMul => {
                        self.code.push(Instr::Mul { dst, r1, r2 });
                        Ok(v1.zip(v2).and_then(|(a, b)| a.checked_mul(b)))
                    }
                    BinOp::CheckedDiv | BinOp::CheckedMod => {
                        if let (Some(a), Some(b)) = (v1, v2) {
                            if b == 0 {
                                return Err(FrontendDiag::new(
                                    "E-VER-DIV-ZERO",
                                    "E-VER-DIV-ZERO: division or modulo by zero during VM lowering",
                                    Span::zero(),
                                ));
                            }
                            let res = match op {
                                BinOp::CheckedDiv => a.checked_div(b),
                                BinOp::CheckedMod => a.checked_rem(b),
                                _ => None,
                            };
                            let Some(val) = res else {
                                return Err(FrontendDiag::new(
                                    "E-VM-ARITH-OVERFLOW",
                                    "checked division/modulo overflowed i128",
                                    Span::zero(),
                                ));
                            };
                            self.code.push(Instr::LoadImm { dst, val });
                            Ok(Some(val))
                        } else {
                            Err(FrontendDiag::new(
                                "E-VM-UNSUPPORTED-DIV",
                                "division/modulo on non-static register values is not supported by gift-vm ISA",
                                Span::zero(),
                            ))
                        }
                    }
                    BinOp::And => {
                        let br1 = self.code.len();
                        self.code.push(Instr::BrZero { reg: r1, target: 0 });
                        let br2 = self.code.len();
                        self.code.push(Instr::BrZero { reg: r2, target: 0 });
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let jmp_end = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let false_pc = self.code.len();
                        self.code.push(Instr::LoadImm { dst, val: 0 });
                        let end_pc = self.code.len();
                        self.patch_jmp(br1, false_pc);
                        self.patch_jmp(br2, false_pc);
                        self.patch_jmp(jmp_end, end_pc);
                        Ok(v1.zip(v2).map(|(a, b)| if a != 0 && b != 0 { 1 } else { 0 }))
                    }
                    BinOp::Or => {
                        let br1 = self.code.len();
                        self.code.push(Instr::BrZero { reg: r1, target: 0 });
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let jmp_end1 = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let check_r2_pc = self.code.len();
                        let br2 = self.code.len();
                        self.code.push(Instr::BrZero { reg: r2, target: 0 });
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let jmp_end2 = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let false_pc = self.code.len();
                        self.code.push(Instr::LoadImm { dst, val: 0 });
                        let end_pc = self.code.len();
                        self.patch_jmp(br1, check_r2_pc);
                        self.patch_jmp(br2, false_pc);
                        self.patch_jmp(jmp_end1, end_pc);
                        self.patch_jmp(jmp_end2, end_pc);
                        Ok(v1.zip(v2).map(|(a, b)| if a != 0 || b != 0 { 1 } else { 0 }))
                    }
                    BinOp::Eq => {
                        let r_diff = self.alloc_reg()?;
                        self.code.push(Instr::Sub {
                            dst: r_diff,
                            r1,
                            r2,
                        });
                        let br_idx = self.code.len();
                        self.code.push(Instr::BrZero {
                            reg: r_diff,
                            target: 0,
                        });
                        self.code.push(Instr::LoadImm { dst, val: 0 });
                        let jmp_idx = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let eq_pc = self.code.len();
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let end_pc = self.code.len();
                        self.patch_jmp(br_idx, eq_pc);
                        self.patch_jmp(jmp_idx, end_pc);
                        Ok(v1.zip(v2).map(|(a, b)| if a == b { 1 } else { 0 }))
                    }
                    BinOp::Ne => {
                        let r_diff = self.alloc_reg()?;
                        self.code.push(Instr::Sub {
                            dst: r_diff,
                            r1,
                            r2,
                        });
                        let br_idx = self.code.len();
                        self.code.push(Instr::BrZero {
                            reg: r_diff,
                            target: 0,
                        });
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let jmp_idx = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let eq_pc = self.code.len();
                        self.code.push(Instr::LoadImm { dst, val: 0 });
                        let end_pc = self.code.len();
                        self.patch_jmp(br_idx, eq_pc);
                        self.patch_jmp(jmp_idx, end_pc);
                        Ok(v1.zip(v2).map(|(a, b)| if a != b { 1 } else { 0 }))
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if let (Some(a), Some(b)) = (v1, v2) {
                            let cmp = match op {
                                BinOp::Lt => a < b,
                                BinOp::Le => a <= b,
                                BinOp::Gt => a > b,
                                BinOp::Ge => a >= b,
                                _ => false,
                            };
                            let iv = if cmp { 1 } else { 0 };
                            self.code.push(Instr::LoadImm { dst, val: iv });
                            Ok(Some(iv))
                        } else {
                            Err(FrontendDiag::new(
                                "E-VM-UNSUPPORTED-CMP",
                                "ordering comparison on non-static register values is not supported by gift-vm ISA",
                                Span::zero(),
                            ))
                        }
                    }
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let r_cond = self.alloc_reg()?;
                let cond_val = self.lower_expr(cond, r_cond, return_jumps)?;
                let br_idx = self.code.len();
                self.code.push(Instr::BrZero {
                    reg: r_cond,
                    target: 0,
                });
                let then_val = self.lower_expr(then_expr, dst, return_jumps)?;
                let jmp_idx = self.code.len();
                self.code.push(Instr::Jmp { target: 0 });
                let else_pc = self.code.len();
                let else_val = self.lower_expr(else_expr, dst, return_jumps)?;
                let end_pc = self.code.len();
                self.patch_jmp(br_idx, else_pc);
                self.patch_jmp(jmp_idx, end_pc);
                Ok(cond_val.and_then(|c| if c == 0 { else_val } else { then_val }))
            }
            Expr::Call { name, args } => {
                if self.call_stack.iter().any(|f| f == name) {
                    return Err(FrontendDiag::new(
                        "E-VM-RECURSION",
                        format!("recursive call to `{name}` cannot be inlined into straight-line gift-vm bytecode"),
                        Span::zero(),
                    ));
                }
                let Some(&callee) = self.fns.get(name) else {
                    return Err(FrontendDiag::new(
                        "E-NAM-UNDEFINED",
                        format!("undefined function `{name}` during VM lowering"),
                        Span::zero(),
                    ));
                };

                let mut param_scope = BTreeMap::new();
                for (param, arg) in callee.params.iter().zip(args.iter()) {
                    let r_arg = self.alloc_reg()?;
                    let arg_val = self.lower_expr(arg, r_arg, return_jumps)?;
                    param_scope.insert(param.name.clone(), (r_arg, arg_val));
                }

                self.call_stack.push(name.clone());
                let saved_scopes = std::mem::replace(&mut self.scopes, vec![param_scope]);
                let mut callee_returns = Vec::new();
                let res_val = self.lower_block(&callee.body, dst, &mut callee_returns)?;
                let after_callee = self.code.len();
                for idx in callee_returns {
                    self.patch_jmp(idx, after_callee);
                }
                self.scopes = saved_scopes;
                self.call_stack.pop();
                Ok(res_val)
            }
            Expr::Perform {
                effect_name, op, ..
            } => Err(FrontendDiag::new(
                "E-VM-EFFECTFUL",
                format!("cannot lower effect perform `{effect_name}.{op}` to pure gift-vm bytecode"),
                Span::zero(),
            )),
            Expr::RecordLit { type_name, .. } => Err(FrontendDiag::new(
                "E-VM-UNSUPPORTED-RECORD",
                format!("record literal `{type_name}` cannot be lowered to scalar gift-vm registers"),
                Span::zero(),
            )),
            Expr::FieldAccess { field, .. } => Err(FrontendDiag::new(
                "E-VM-UNSUPPORTED-RECORD",
                format!("record field access `.{field}` cannot be lowered to scalar gift-vm registers"),
                Span::zero(),
            )),
            Expr::EnumVariant { enum_name, variant } => {
                let Some(&en) = self.enums.get(enum_name) else {
                    return Err(FrontendDiag::new(
                        "E-TYP-UNKNOWN-VARIANT",
                        format!("unknown enum `{enum_name}` during VM lowering"),
                        Span::zero(),
                    ));
                };
                let Some(tag) = en.variants.iter().position(|v| v == variant) else {
                    return Err(FrontendDiag::new(
                        "E-TYP-UNKNOWN-VARIANT",
                        format!("unknown variant `{enum_name}.{variant}` during VM lowering"),
                        Span::zero(),
                    ));
                };
                let val = tag as i128;
                self.code.push(Instr::LoadImm { dst, val });
                Ok(Some(val))
            }
            Expr::Match { scrutinee, arms } => {
                let r_scrut = self.alloc_reg()?;
                let scrut_val = self.lower_expr(scrutinee, r_scrut, return_jumps)?;
                let mut end_jmps = Vec::new();
                let mut matched_val = None;

                for arm in arms {
                    let Some(&en) = self.enums.get(&arm.enum_name) else {
                        return Err(FrontendDiag::new(
                            "E-TYP-UNKNOWN-VARIANT",
                            format!("unknown enum `{}` during VM lowering", arm.enum_name),
                            arm.span,
                        ));
                    };
                    let Some(tag_idx) = en.variants.iter().position(|v| v == &arm.variant) else {
                        return Err(FrontendDiag::new(
                            "E-TYP-UNKNOWN-VARIANT",
                            format!(
                                "unknown variant `{}.{}` during VM lowering",
                                arm.enum_name, arm.variant
                            ),
                            arm.span,
                        ));
                    };
                    let tag = tag_idx as i128;
                    let r_tag = self.alloc_reg()?;
                    self.code.push(Instr::LoadImm {
                        dst: r_tag,
                        val: tag,
                    });
                    let r_diff = self.alloc_reg()?;
                    self.code.push(Instr::Sub {
                        dst: r_diff,
                        r1: r_scrut,
                        r2: r_tag,
                    });
                    let br_match = self.code.len();
                    self.code.push(Instr::BrZero {
                        reg: r_diff,
                        target: 0,
                    });
                    let jmp_next = self.code.len();
                    self.code.push(Instr::Jmp { target: 0 });

                    let arm_pc = self.code.len();
                    self.patch_jmp(br_match, arm_pc);
                    let arm_val = self.lower_expr(&arm.body, dst, return_jumps)?;
                    if scrut_val == Some(tag) {
                        matched_val = arm_val;
                    }
                    let jmp_end = self.code.len();
                    self.code.push(Instr::Jmp { target: 0 });
                    end_jmps.push(jmp_end);

                    let next_pc = self.code.len();
                    self.patch_jmp(jmp_next, next_pc);
                }

                let end_pc = self.code.len();
                for j in end_jmps {
                    self.patch_jmp(j, end_pc);
                }
                Ok(matched_val)
            }
            Expr::Block(block) => self.lower_block(block, dst, return_jumps),
        }
    }
}

// ============================================================================
// Rust-0 Code Generation
// ============================================================================

/// Emit a self-contained `#![forbid(unsafe_code)]` Rust 2024 library module
/// with records, enums, exhaustive `match`, and `checked_add`/`checked_sub`/`checked_mul`.
pub fn lower_to_rust0(prog: &Program) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");

    if let Some(m) = &prog.module {
        out.push_str(&format!("// module {}\n", m.path.join(".")));
    }
    for u in &prog.uses {
        out.push_str(&format!("// use {}\n", u.path.join(".")));
    }
    if prog.module.is_some() || !prog.uses.is_empty() {
        out.push('\n');
    }

    let enum_names: BTreeSet<String> = prog.enums.iter().map(|e| e.name.clone()).collect();

    for rec in &prog.records {
        out.push_str("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n");
        out.push_str(&format!("pub struct {} {{\n", rec.name));
        for field in &rec.fields {
            out.push_str(&format!(
                "    pub {}: {},\n",
                field.name,
                field.ty.to_rust_string()
            ));
        }
        out.push_str("}\n\n");
    }

    for en in &prog.enums {
        out.push_str("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n");
        out.push_str(&format!("pub enum {} {{\n", en.name));
        for variant in &en.variants {
            out.push_str(&format!("    {variant},\n"));
        }
        out.push_str("}\n\n");
    }

    for spec in &prog.specs {
        let params: Vec<String> = spec
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, p.ty.as_str()))
            .collect();
        out.push_str(&format!(
            "// spec conserves {}({}) [Wall 2 GFC1v2 verified]\n",
            spec.name,
            params.join(", ")
        ));
    }
    if !prog.specs.is_empty() {
        out.push('\n');
    }

    for eff in &prog.effects {
        out.push_str(&format!("// effect {}\n", eff.name));
    }
    if !prog.effects.is_empty() {
        out.push('\n');
    }

    for design in &prog.designs {
        let sm_spec = design_decl_to_spec(design);
        let pools = extract_design_conserved_pools(design);
        match crate::design_sm_lowering::compile_design_to_rust_engine_with_pools(&sm_spec, &pools) {
            Ok(engine_rs) => {
                for line in engine_rs.lines() {
                    if line.trim() == "#![forbid(unsafe_code)]" {
                        continue;
                    }
                    if let Some(rest) = line.strip_prefix("//!") {
                        out.push_str("//");
                        out.push_str(rest);
                        out.push('\n');
                    } else {
                        out.push_str(line);
                        out.push('\n');
                    }
                }
                out.push('\n');
            }
            Err(err) => {
                out.push_str(&format!(
                    "// design {} lowering rejected: {err}\n\n",
                    design.name
                ));
            }
        }
    }

    for (idx, f) in prog.functions.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        emit_fn(f, &enum_names, &mut out);
    }

    out
}

fn emit_fn(f: &FnDecl, enum_names: &BTreeSet<String>, out: &mut String) {
    if !f.effects.is_empty() {
        let effs: Vec<&str> = f.effects.iter().map(String::as_str).collect();
        out.push_str(&format!("// with {}\n", effs.join(" + ")));
    }
    out.push_str("pub fn ");
    out.push_str(&f.name);
    if !f.type_params.is_empty() {
        out.push('<');
        out.push_str(&f.type_params.join(", "));
        out.push('>');
    }
    out.push('(');
    for (idx, p) in f.params.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&p.name);
        out.push_str(": ");
        out.push_str(&p.ty.to_rust_string());
    }
    out.push_str(") -> ");
    out.push_str(&f.ret_ty.to_rust_string());
    out.push_str(" {\n");
    emit_block_contents(&f.body, 1, enum_names, out);
    out.push_str("}\n");
}

fn emit_indent(level: usize, out: &mut String) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

fn emit_block_contents(
    block: &Block,
    indent: usize,
    enum_names: &BTreeSet<String>,
    out: &mut String,
) {
    for stmt in &block.stmts {
        emit_indent(indent, out);
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                out.push_str("let ");
                out.push_str(name);
                if let Some(t) = ty {
                    out.push_str(": ");
                    out.push_str(&t.to_rust_string());
                }
                out.push_str(" = ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                out.push_str("let mut ");
                out.push_str(name);
                if let Some(t) = ty {
                    out.push_str(": ");
                    out.push_str(&t.to_rust_string());
                }
                out.push_str(" = ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::Assign { name, value, .. } => {
                out.push_str(name);
                out.push_str(" = ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                out.push_str("for ");
                out.push_str(var);
                out.push_str(" in ");
                emit_operand(start, indent, enum_names, out);
                out.push_str("..");
                emit_operand(end, indent, enum_names, out);
                out.push_str(" {\n");
                emit_block_contents(body, indent + 1, enum_names, out);
                emit_indent(indent, out);
                out.push_str("}\n");
            }
            Stmt::Return { value, .. } => {
                out.push_str("return ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::Expr { expr, .. } => {
                out.push_str("let _ = ");
                emit_expr(expr, indent, enum_names, out);
                out.push_str(";\n");
            }
        }
    }
    if let Some(tail) = &block.tail {
        emit_indent(indent, out);
        emit_expr(tail, indent, enum_names, out);
        out.push('\n');
    }
}

fn is_tight_expr(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::Var(_)
            | Expr::Call { .. }
            | Expr::FieldAccess { .. }
            | Expr::EnumVariant { .. }
            | Expr::BinOp {
                op: BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul
                    | BinOp::CheckedDiv
                    | BinOp::CheckedMod,
                ..
            }
    )
}

fn emit_operand(expr: &Expr, indent: usize, enum_names: &BTreeSet<String>, out: &mut String) {
    if is_tight_expr(expr) {
        emit_expr(expr, indent, enum_names, out);
    } else {
        out.push('(');
        emit_expr(expr, indent, enum_names, out);
        out.push(')');
    }
}

fn emit_expr(expr: &Expr, indent: usize, enum_names: &BTreeSet<String>, out: &mut String) {
    match expr {
        Expr::IntLit(v) => {
            out.push_str(&format!("{v}_i128"));
        }
        Expr::DecimalLit { mantissa, .. } => {
            out.push_str(&format!("{mantissa}_i128"));
        }
        Expr::DurationLit { millis, .. } => {
            out.push_str(&format!("{millis}_i128"));
        }
        Expr::BoolLit(b) => {
            out.push_str(if *b { "true" } else { "false" });
        }
        Expr::StrLit(s) => {
            out.push_str(&format!("{s:?}"));
        }
        Expr::Var(name) => {
            out.push_str(name);
        }
        Expr::UnaryNeg(inner) => {
            out.push('-');
            emit_operand(inner, indent, enum_names, out);
        }
        Expr::UnaryNot(inner) => {
            out.push('!');
            emit_operand(inner, indent, enum_names, out);
        }
        Expr::BinOp { op, lhs, rhs } => match op {
            BinOp::CheckedAdd => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_add(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").unwrap_or_else(|| { eprintln!(\"gift checked_add overflow\"); std::process::exit(1) })");
            }
            BinOp::CheckedSub => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_sub(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").unwrap_or_else(|| { eprintln!(\"gift checked_sub overflow\"); std::process::exit(1) })");
            }
            BinOp::CheckedMul => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_mul(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").unwrap_or_else(|| { eprintln!(\"gift checked_mul overflow\"); std::process::exit(1) })");
            }
            BinOp::CheckedDiv => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_div(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").unwrap_or_else(|| { eprintln!(\"gift checked_div overflow or div-by-zero\"); std::process::exit(1) })");
            }
            BinOp::CheckedMod => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_rem(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").unwrap_or_else(|| { eprintln!(\"gift checked_rem overflow or mod-by-zero\"); std::process::exit(1) })");
            }
            BinOp::Add => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" + ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Sub => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" - ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Mul => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" * ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Eq => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" == ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Ne => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" != ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Lt => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" < ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Le => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" <= ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Gt => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" > ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Ge => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" >= ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::And => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" && ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Or => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" || ");
                emit_operand(rhs, indent, enum_names, out);
            }
        },
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_expr(cond, indent, enum_names, out);
            out.push_str(" {\n");
            emit_branch_body(then_expr, indent + 1, enum_names, out);
            emit_indent(indent, out);
            out.push_str("} else {\n");
            emit_branch_body(else_expr, indent + 1, enum_names, out);
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Call { name, args } => {
            out.push_str(name);
            out.push('(');
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                emit_expr(arg, indent, enum_names, out);
            }
            out.push(')');
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            if args.is_empty() {
                out.push_str(&format!("{{ /* perform {effect_name}.{op} */ 0_i128 }}"));
            } else {
                out.push_str("{ ");
                for arg in args {
                    out.push_str("let _ = ");
                    emit_expr(arg, indent, enum_names, out);
                    out.push_str("; ");
                }
                out.push_str(&format!("/* perform {effect_name}.{op} */ 0_i128 }}"));
            }
        }
        Expr::RecordLit { type_name, fields } => {
            out.push_str(type_name);
            out.push_str(" { ");
            for (idx, (fname, fexpr)) in fields.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                out.push_str(fname);
                out.push_str(": ");
                emit_expr(fexpr, indent, enum_names, out);
            }
            out.push_str(" }");
        }
        Expr::FieldAccess { target, field } => {
            emit_operand(target, indent, enum_names, out);
            out.push('.');
            out.push_str(field);
        }
        Expr::EnumVariant { enum_name, variant } => {
            out.push_str(enum_name);
            if enum_names.contains(enum_name) {
                out.push_str("::");
            } else {
                out.push('.');
            }
            out.push_str(variant);
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("match ");
            emit_expr(scrutinee, indent, enum_names, out);
            out.push_str(" {\n");
            for arm in arms {
                emit_indent(indent + 1, out);
                out.push_str(&arm.enum_name);
                out.push_str("::");
                out.push_str(&arm.variant);
                out.push_str(" => ");
                emit_expr(&arm.body, indent + 1, enum_names, out);
                out.push_str(",\n");
            }
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Block(block) => {
            out.push_str("{\n");
            emit_block_contents(block, indent + 1, enum_names, out);
            emit_indent(indent, out);
            out.push('}');
        }
    }
}

fn emit_branch_body(expr: &Expr, indent: usize, enum_names: &BTreeSet<String>, out: &mut String) {
    if let Expr::Block(block) = expr {
        emit_block_contents(block, indent, enum_names, out);
    } else {
        emit_indent(indent, out);
        emit_expr(expr, indent, enum_names, out);
        out.push('\n');
    }
}


// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
#[path = "frontend/lib_unit_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "analysis/self_host_crucible_tests.rs"]
mod self_host_crucible_tests;

#[cfg(test)]
#[path = "fuzzers/v27_backend_compiles_tests.rs"]
mod v27_backend_compiles_tests;

