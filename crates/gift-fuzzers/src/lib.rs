// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

//! `gift-fuzzers`: Standalone internal conformance fuzzers, differential
//! oracles, and spine verification harnesses split out of `gift-v1-frontend`.

// ============================================================================
// Core Conformance & Mutation Harnesses
// ============================================================================

#[path = "harness/adversarial_lexer_parser_fuzzer.rs"]
pub mod adversarial_lexer_parser_fuzzer;
#[path = "harness/combinatorial_fuzzer/mod.rs"]
pub mod combinatorial_fuzzer;
#[path = "harness/diagnostic_mutation_suite.rs"]
pub mod diagnostic_mutation_suite;
#[path = "harness/mutation_diff_jepsen.rs"]
pub mod mutation_diff_jepsen;
#[path = "harness/perf_benchmark_suite.rs"]
pub mod perf_benchmark_suite;

// ============================================================================
// Single-Spine Fuzzers & End-to-End Verifiers
// ============================================================================

#[path = "spine/spine_collection_std_fuzzer.rs"]
pub mod spine_collection_std_fuzzer;
#[path = "spine/spine_decimal_duration_fuzzer.rs"]
pub mod spine_decimal_duration_fuzzer;
#[path = "spine/spine_diagnostic_mus_minimizer_verifier.rs"]
pub mod spine_diagnostic_mus_minimizer_verifier;
#[path = "spine/spine_effect_evidence_verifier.rs"]
pub mod spine_effect_evidence_verifier;
#[path = "spine/spine_everything_master_fuzzer.rs"]
pub mod spine_everything_master_fuzzer;
#[path = "spine/spine_fmt_idempotence_fuzzer.rs"]
pub mod spine_fmt_idempotence_fuzzer;
#[path = "spine/spine_generics_fuzzer.rs"]
pub mod spine_generics_fuzzer;
#[path = "spine/spine_live_perf_verifier.rs"]
pub mod spine_live_perf_verifier;
#[path = "spine/spine_lsp_trace_fuzzer.rs"]
pub mod spine_lsp_trace_fuzzer;
#[path = "spine/spine_nostd_live_verifier.rs"]
pub mod spine_nostd_live_verifier;
#[path = "spine/spine_ownership_pattern_fuzzer.rs"]
pub mod spine_ownership_pattern_fuzzer;
#[path = "spine/spine_repro_determinism_verifier.rs"]
pub mod spine_repro_determinism_verifier;
#[path = "spine/spine_security_ifc_fuzzer.rs"]
pub mod spine_security_ifc_fuzzer;
#[path = "spine/spine_self_host_suite.rs"]
pub mod spine_self_host_suite;
#[path = "spine/spine_totality_loop_fuzzer.rs"]
pub mod spine_totality_loop_fuzzer;
#[path = "spine/spine_workspace_fuzzer.rs"]
pub mod spine_workspace_fuzzer;
