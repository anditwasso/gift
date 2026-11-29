// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]
// @spec(SPEC-M4)

//! `gift-v1-frontend`: Lexer, Pratt parser, static type/effect checker,
//! `gift-vm` bytecode lowerer, and Rust-0 code generator for Gift v1.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Zero floating-point types or operations
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Hard rejection of `@` attributes (`E-SYN-NO-AT-ATTR`)
//!
//!   Strict effect containment (`E-EFF-PURE-VIOLATION` / `E-EFF-CONTAINMENT`)

// ============================================================================
// Frontend (Lexing, Parsing, CST, Desugaring, Formatting & Diagnostics)
// ============================================================================

#[path = "frontend/canonical_formatter.rs"]
pub mod canonical_formatter;
#[path = "frontend/canonical_ir.rs"]
pub mod canonical_ir;
#[path = "frontend/core_lexer.rs"]
pub mod core_lexer;
#[path = "util/det_prng.rs"]
pub mod det_prng;
#[path = "frontend/diagnostic_repair_engine.rs"]
pub mod diagnostic_repair_engine;
#[path = "frontend/error_recovering_cst.rs"]
pub mod error_recovering_cst;
#[path = "frontend/evolution_doctest_unicode.rs"]
pub mod evolution_doctest_unicode;
#[path = "frontend/formatter.rs"]
pub mod formatter;
#[path = "frontend/ir_core.rs"]
pub mod ir_core;
pub mod ir_view;
#[path = "frontend/module_resolver.rs"]
pub mod module_resolver;
#[path = "frontend/pratt_parser.rs"]
pub mod pratt_parser;
#[path = "util/rust_lex.rs"]
pub mod rust_lex;
#[path = "frontend/surface_desugarer/mod.rs"]
pub mod surface_desugarer;
#[path = "frontend/unified_check_pipeline/mod.rs"]
pub mod unified_check_pipeline;
#[path = "frontend/unified_cst/mod.rs"]
pub mod unified_cst;
#[path = "frontend/unified_direct_lower/mod.rs"]
pub mod unified_direct_lower;
#[path = "frontend/unified_lexer.rs"]
pub mod unified_lexer;

// ============================================================================
// Static Analysis & Semantic Lowering
// ============================================================================

#[path = "analysis/security/auto_perf_bug_detector.rs"]
pub mod auto_perf_bug_detector;
#[path = "analysis/lowering/borrow_nll.rs"]
pub mod borrow_nll;
#[path = "analysis/lowering/cfg_dataflow_ownership.rs"]
pub mod cfg_dataflow_ownership;
#[path = "analysis/security/closed_loop_feedback.rs"]
pub mod closed_loop_feedback;
#[path = "analysis/lowering/closures_hof_lowering.rs"]
pub mod closures_hof_lowering;
#[path = "analysis/typeck/coherence_orphan.rs"]
pub mod coherence_orphan;
#[path = "analysis/lowering/collections_lowering.rs"]
pub mod collections_lowering;
#[path = "analysis/effects/cps_schema_migration.rs"]
pub mod cps_schema_migration;
#[path = "analysis/security/debug_pgo_observability.rs"]
pub mod debug_pgo_observability;
#[path = "analysis/lowering/decimal_units_lowering.rs"]
pub mod decimal_units_lowering;
#[path = "analysis/lowering/design_sm_lowering.rs"]
pub mod design_sm_lowering;
#[path = "analysis/effects/effect_handler_lowering.rs"]
pub mod effect_handler_lowering;
#[path = "analysis/effects/effect_row_solver.rs"]
pub mod effect_row_solver;
#[path = "analysis/typeck/generics_mono.rs"]
pub mod generics_mono;
#[path = "analysis/security/ifc_checker.rs"]
pub mod ifc_checker;
#[path = "analysis/lowering/loops_and_pipelines.rs"]
pub mod loops_and_pipelines;
#[path = "analysis/typeck/maranget_matrix.rs"]
pub mod maranget_matrix;
#[path = "analysis/lowering/pass5_causal_ui.rs"]
pub mod pass5_causal_ui;
#[path = "analysis/typeck/pattern_decision_tree.rs"]
pub mod pattern_decision_tree;
#[path = "analysis/effects/protocol_monomorphizer.rs"]
pub mod protocol_monomorphizer;
#[path = "analysis/effects/recovery_algebra.rs"]
pub mod recovery_algebra;
#[path = "analysis/security/resilience_runtime.rs"]
pub mod resilience_runtime;
#[path = "analysis/security/stack_bound.rs"]
pub mod stack_bound;
#[path = "analysis/effects/structured_concurrency_lowering.rs"]
pub mod structured_concurrency_lowering;
#[path = "analysis/security/supply_chain_pqc.rs"]
pub mod supply_chain_pqc;
#[path = "analysis/typeck/type_inference_engine.rs"]
pub mod type_inference_engine;
#[path = "analysis/typeck/unifier_mgu.rs"]
pub mod unifier_mgu;
#[path = "analysis/security/vcgen_wall2_certifier.rs"]
pub mod vcgen_wall2_certifier;
#[path = "analysis/security/world_betterment_audit.rs"]
pub mod world_betterment_audit;
#[path = "analysis/security/zone_c_ffi_gate.rs"]
pub mod zone_c_ffi_gate;

// ============================================================================
// Compiler Spine, MIR, Optimization & Verification
// ============================================================================

#[path = "spine/opt/cache_soa_dma_layout.rs"]
pub mod cache_soa_dma_layout;
#[path = "spine/passes/closure_and_iter_fusion/mod.rs"]
pub mod closure_and_iter_fusion;
#[path = "spine/passes/deep_type_system.rs"]
pub mod deep_type_system;
#[path = "spine/passes/maranget_nll/mod.rs"]
pub mod maranget_nll;
#[path = "spine/passes/mir_optimizer/mod.rs"]
pub mod mir_optimizer;
#[path = "spine/passes/multitarget_codegen/mod.rs"]
pub mod multitarget_codegen;
#[path = "spine/passes/proof_erasure_layout.rs"]
pub mod proof_erasure_layout;
#[path = "spine/opt/runtime_speed_model.rs"]
pub mod runtime_speed_model;
#[path = "spine/ir/salsa_incremental_engine.rs"]
pub mod salsa_incremental_engine;
#[path = "spine/ir/single_spine_hir.rs"]
pub mod single_spine_hir;
#[path = "spine/passes/smtlib2_solver_bridge.rs"]
pub mod smtlib2_solver_bridge;
#[path = "spine/ir/source_map_traceability.rs"]
pub mod source_map_traceability;
#[path = "spine/stages/spine_cross_crate_kernel_bridge.rs"]
pub mod spine_cross_crate_kernel_bridge;
#[path = "spine/stages/spine_deadcode_hygiene_pass.rs"]
pub mod spine_deadcode_hygiene_pass;
#[path = "spine/stages/spine_driver/mod.rs"]
pub mod spine_driver;
#[path = "spine/stages/spine_incremental_salsa_bridge.rs"]
pub mod spine_incremental_salsa_bridge;
#[path = "spine/stages/spine_multitarget_emitter.rs"]
pub mod spine_multitarget_emitter;
#[path = "spine/stages/spine_proof_erasure_bridge.rs"]
pub mod spine_proof_erasure_bridge;
#[path = "spine/stages/spine_stage1_cst_hir/mod.rs"]
pub mod spine_stage1_cst_hir;
#[path = "spine/stages/spine_stage3_thir/mod.rs"]
pub mod spine_stage3_thir;
#[path = "spine/stages/spine_stage4_mir/mod.rs"]
pub mod spine_stage4_mir;
#[path = "spine/stages/spine_stage5_verify/mod.rs"]
pub mod spine_stage5_verify;
#[path = "spine/stages/spine_stage6_rust0/mod.rs"]
pub mod spine_stage6_rust0;
#[path = "spine/stages/spine_stage6_vm/mod.rs"]
pub mod spine_stage6_vm;
#[path = "spine/stages/spine_wire_bundle_emitter.rs"]
pub mod spine_wire_bundle_emitter;
#[path = "spine/stages/spine_workspace_compiler/mod.rs"]
pub mod spine_workspace_compiler;
#[path = "spine/ir/system_spec_ir.rs"]
pub mod system_spec_ir;
#[path = "spine/passes/type_representation_synth/mod.rs"]
pub mod type_representation_synth;

// ============================================================================
// Code Generation, Multi-Target Emission & Lifter
// ============================================================================

#[path = "codegen/lifter/ast_semantic_lifter/mod.rs"]
pub mod ast_semantic_lifter;
#[path = "codegen/opt/bidirectional_sourcemap.rs"]
pub mod bidirectional_sourcemap;
#[path = "codegen/opt/bitwidth_synth.rs"]
pub mod bitwidth_synth;
#[path = "codegen/opt/differential_shadow_oracle.rs"]
pub mod differential_shadow_oracle;
#[path = "codegen/lifter/interop_lifter_shadow.rs"]
pub mod interop_lifter_shadow;
#[path = "codegen/targets/interp.rs"]
pub mod interp;
#[path = "codegen/targets/lean_exporter.rs"]
pub mod lean_exporter;
#[path = "codegen/lifter/lift_sync_triage.rs"]
pub mod lift_sync_triage;
#[path = "codegen/opt/middleware_trait_codegen.rs"]
pub mod middleware_trait_codegen;
#[path = "codegen/opt/mir_ssa_optimizer.rs"]
pub mod mir_ssa_optimizer;
#[path = "codegen/opt/perf_zero_alloc_codegen.rs"]
pub mod perf_zero_alloc_codegen;
#[path = "codegen/targets/polyglot_sdk_bindgen/mod.rs"]
pub mod polyglot_sdk_bindgen;
#[path = "codegen/opt/proof_erased_codegen.rs"]
pub mod proof_erased_codegen;
#[path = "codegen/lifter/repo_lifter_scanner.rs"]
pub mod repo_lifter_scanner;
#[path = "codegen/arch/mod.rs"]
pub mod rust0_arch_synth;
#[path = "codegen/rust0/rust0_borrow_elision.rs"]
pub mod rust0_borrow_elision;
#[path = "codegen/rust0/rust0_branchless_arith.rs"]
pub mod rust0_branchless_arith;
#[path = "codegen/rust0/rust0_clippy_pedantic_gate.rs"]
pub mod rust0_clippy_pedantic_gate;
#[path = "codegen/rust0/rust0_const_eval_emit.rs"]
pub mod rust0_const_eval_emit;
#[path = "codegen/rust0/rust0_iter_fusion_emit.rs"]
pub mod rust0_iter_fusion_emit;
#[path = "codegen/rust0/rust0_lifetime_elision.rs"]
pub mod rust0_lifetime_elision;
#[path = "codegen/rust0/rust0_master_backend.rs"]
pub mod rust0_master_backend;
#[path = "codegen/rust0/rust0_match_niche_emit.rs"]
pub mod rust0_match_niche_emit;
#[path = "codegen/rust0/rust0_semantic_outliner.rs"]
pub mod rust0_semantic_outliner;
#[path = "codegen/rust0/rust0_workspace_emitter.rs"]
pub mod rust0_workspace_emitter;
#[path = "codegen/opt/rust_codegen_quality_auditor.rs"]
pub mod rust_codegen_quality_auditor;
#[path = "codegen/opt/stage6_bitwidth_bridge.rs"]
pub mod stage6_bitwidth_bridge;
#[path = "codegen/rust0/three_zone/mod.rs"]
pub mod three_zone_rust0;
#[path = "codegen/targets/vm_full_compiler.rs"]
pub mod vm_full_compiler;
#[path = "codegen/targets/wasm_no_std_targets/mod.rs"]
pub mod wasm_no_std_targets;

// ============================================================================
// Workspace, Packaging & Wire Contracts
// ============================================================================

#[path = "workspace/cross_module_linker.rs"]
pub mod cross_module_linker;
#[path = "workspace/diagnostic_catalog_ssot.rs"]
pub mod diagnostic_catalog_ssot;
#[path = "workspace/diagnostics_constitution.rs"]
pub mod diagnostics_constitution;
#[path = "workspace/fast_build_monorepo.rs"]
pub mod fast_build_monorepo;
#[path = "workspace/llm_compact_diag.rs"]
pub mod llm_compact_diag;
#[path = "workspace/std_prelude_registry/mod.rs"]
pub mod std_prelude_registry;
#[path = "workspace/wire_contracts.rs"]
pub mod wire_contracts;
#[path = "workspace/workspace_builder/mod.rs"]
pub mod workspace_builder;
#[path = "workspace/workspace_manifest/mod.rs"]
pub mod workspace_manifest;
#[path = "workspace/zero_ops_deploy_gen.rs"]
pub mod zero_ops_deploy_gen;

// ============================================================================
// ============================================================================
// Engineering Diagrams & Documentation Projection
// ============================================================================

#[cfg(feature = "diagrams")]
#[path = "diagrams/ast_graph_extract.rs"]
pub mod ast_graph_extract;
#[cfg(feature = "diagrams")]
#[path = "diagrams/atlas_composer.rs"]
pub mod atlas_composer;
#[cfg(feature = "diagrams")]
#[path = "diagrams/diagram_bridge.rs"]
pub mod diagram_bridge;
#[cfg(feature = "diagrams")]
#[path = "diagrams/arch_c4.rs"]
pub mod diagrams_arch_c4;
#[cfg(feature = "diagrams")]
#[path = "diagrams/behavior_flow/mod.rs"]
pub mod diagrams_behavior_flow;
#[cfg(feature = "diagrams")]
#[path = "diagrams/data_security/mod.rs"]
pub mod diagrams_data_security;
#[cfg(feature = "diagrams")]
#[path = "diagrams/enterprise_extra.rs"]
pub mod diagrams_enterprise_extra;
#[cfg(feature = "diagrams")]
#[path = "diagrams/industrial_ops/mod.rs"]
pub mod diagrams_industrial_ops;
#[cfg(feature = "diagrams")]
#[path = "diagrams/doc_generator.rs"]
pub mod doc_generator;
#[cfg(feature = "diagrams")]
#[path = "diagrams/graph_projector.rs"]
pub mod graph_projector;
#[cfg(feature = "diagrams")]
#[path = "diagrams/svg_layout_engine.rs"]
pub mod svg_layout_engine;

// ============================================================================
// Conformance Fuzzers & Verification Harnesses
// ============================================================================
// Core spine modules (`spine_driver`, `spine_workspace_compiler`) consume
// `final_paradigm_checker`, `real_design_dst`, `spine_design_dst_verifier`,
// and `test_dst_runner` unconditionally; those four stay un-gated so
// `--no-default-features` compiles cleanly. All remaining 21 conformance
// fuzzer & verification harnesses are gated behind `conformance-fuzzers`.

#[path = "analysis/dst/final_paradigm_checker.rs"]
pub mod final_paradigm_checker;
#[path = "analysis/dst/real_design_dst.rs"]
pub mod real_design_dst;
#[path = "analysis/dst/spine_design_dst_verifier.rs"]
pub mod spine_design_dst_verifier;
#[path = "analysis/dst/test_dst_runner.rs"]
pub mod test_dst_runner;

#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/harness/adversarial_lexer_parser_fuzzer.rs"]
pub mod adversarial_lexer_parser_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/harness/combinatorial_fuzzer/mod.rs"]
pub mod combinatorial_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/harness/diagnostic_mutation_suite.rs"]
pub mod diagnostic_mutation_suite;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/harness/mutation_diff_jepsen.rs"]
pub mod mutation_diff_jepsen;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/harness/perf_benchmark_suite.rs"]
pub mod perf_benchmark_suite;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_collection_std_fuzzer.rs"]
pub mod spine_collection_std_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_decimal_duration_fuzzer.rs"]
pub mod spine_decimal_duration_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_diagnostic_mus_minimizer_verifier.rs"]
pub mod spine_diagnostic_mus_minimizer_verifier;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_effect_evidence_verifier.rs"]
pub mod spine_effect_evidence_verifier;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_everything_master_fuzzer.rs"]
pub mod spine_everything_master_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_fmt_idempotence_fuzzer.rs"]
pub mod spine_fmt_idempotence_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_generics_fuzzer.rs"]
pub mod spine_generics_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_live_perf_verifier.rs"]
pub mod spine_live_perf_verifier;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_lsp_trace_fuzzer.rs"]
pub mod spine_lsp_trace_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_nostd_live_verifier.rs"]
pub mod spine_nostd_live_verifier;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_ownership_pattern_fuzzer.rs"]
pub mod spine_ownership_pattern_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_repro_determinism_verifier.rs"]
pub mod spine_repro_determinism_verifier;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_security_ifc_fuzzer.rs"]
pub mod spine_security_ifc_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_self_host_suite.rs"]
pub mod spine_self_host_suite;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_totality_loop_fuzzer.rs"]
pub mod spine_totality_loop_fuzzer;
#[cfg(feature = "conformance-fuzzers")]
#[path = "fuzzers/spine/spine_workspace_fuzzer.rs"]
pub mod spine_workspace_fuzzer;
#[path = "analysis/dst/unified_paradigm_checker/mod.rs"]
pub mod unified_paradigm_checker;

// Standalone optimization, analysis & exporter engines (gated under `experimental-passes`)
#[cfg(feature = "experimental-passes")]
#[path = "spine/opt/abi_register_opt.rs"]
pub mod abi_register_opt;
#[cfg(feature = "experimental-passes")]
#[path = "spine/opt/auto_parallel_planner.rs"]
pub mod auto_parallel_planner;
#[cfg(feature = "experimental-passes")]
#[path = "frontend/auto_refactor_engine.rs"]
pub mod auto_refactor_engine;
#[cfg(feature = "experimental-passes")]
#[path = "spine/opt/branch_layout_opt.rs"]
pub mod branch_layout_opt;
#[cfg(feature = "experimental-passes")]
#[path = "spine/opt/cache_affinity_pack.rs"]
pub mod cache_affinity_pack;
#[cfg(feature = "experimental-passes")]
#[path = "codegen/opt/compiler_auto_synthesis.rs"]
pub mod compiler_auto_synthesis;
#[cfg(feature = "experimental-passes")]
#[path = "workspace/cross_crate_lto_plan.rs"]
pub mod cross_crate_lto_plan;
#[cfg(feature = "experimental-passes")]
#[path = "spine/opt/egraph_optimizer.rs"]
pub mod egraph_optimizer;
#[cfg(feature = "experimental-passes")]
#[path = "spine/opt/inline_l1i_budget.rs"]
pub mod inline_l1i_budget;
#[cfg(feature = "experimental-passes")]
#[path = "frontend/interner_arena.rs"]
pub mod interner_arena;
#[cfg(feature = "experimental-passes")]
#[path = "spine/opt/loop_bounds_hoist.rs"]
pub mod loop_bounds_hoist;
#[cfg(feature = "experimental-passes")]
#[path = "workspace/monorepo_governance_graph.rs"]
pub mod monorepo_governance_graph;
#[cfg(feature = "experimental-passes")]
#[path = "analysis/lowering/perceus_reuse_lower.rs"]
pub mod perceus_reuse_lower;
#[cfg(feature = "experimental-passes")]
#[path = "workspace/planetary_scale_index.rs"]
pub mod planetary_scale_index;
#[cfg(feature = "experimental-passes")]
#[path = "codegen/targets/quint_exporter.rs"]
pub mod quint_exporter;
#[cfg(feature = "experimental-passes")]
#[path = "codegen/rust0/rust0_arena_lowering.rs"]
pub mod rust0_arena_lowering;
#[path = "codegen/rust0/rust0_crate_emitter.rs"]
pub mod rust0_crate_emitter;
#[path = "codegen/rust0/rust0_error_ergonomics.rs"]
pub mod rust0_error_ergonomics;
#[cfg(feature = "experimental-passes")]
#[path = "codegen/rust0/rust0_simd_autovec.rs"]
pub mod rust0_simd_autovec;
#[path = "codegen/rust0/rust0_zero_heap_types.rs"]
pub mod rust0_zero_heap_types;
#[cfg(feature = "experimental-passes")]
#[path = "spine/passes/scalable_ag_verifier.rs"]
pub mod scalable_ag_verifier;
#[cfg(any(feature = "experimental-passes", feature = "sota-wheels"))]
#[path = "frontend/sota_wheel_bridges.rs"]
pub mod sota_wheel_bridges;
#[cfg(feature = "experimental-passes")]
#[path = "spine/opt/ssa_liveness_moves.rs"]
pub mod ssa_liveness_moves;
#[cfg(feature = "experimental-passes")]
#[path = "spine/passes/structured_concurrency.rs"]
pub mod structured_concurrency;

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
            if let Ok(desugared) = surface_desugarer::desugar_surface_gift(src)
                && desugared.canonical_source != src
                && let Ok(program) = pratt_parser::parse(&desugared.canonical_source)
            {
                return Ok(program);
            }
            Err(orig_err)
        }
    }
}
pub use core_lexer::*;

// ============================================================================
// V1 Type/Effect Checker, VM Lowerer & Rust-0 Emitter Facade
// ============================================================================

#[path = "codegen/rust0/rust0_emitter.rs"]
mod v1_rust0_emitter;
#[path = "analysis/typeck/type_effect_checker.rs"]
mod v1_type_effect_checker;
#[path = "codegen/targets/vm_lowerer.rs"]
mod v1_vm_lowerer;

pub use v1_rust0_emitter::lower_to_rust0;
pub use v1_type_effect_checker::{CheckSummary, check_program, synthesize_conservation_proof};
pub use v1_vm_lowerer::{
    VmDebugInfo, VmInlineFrame, VmLocalVarRange, VmPcSpan, lower_main_to_vm,
    lower_main_to_vm_with_debug,
};

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
#[path = "tests_internal/lib_unit_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests_internal/self_host_crucible_tests.rs"]
mod self_host_crucible_tests;

#[cfg(test)]
#[path = "tests_internal/backend_compiles_tests.rs"]
mod v27_backend_compiles_tests;
