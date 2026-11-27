// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)
// Unified integration test binary organized by domain.

mod cli_toolchain_e2e;
mod atlas_perf_e2e;
mod inrepo_docs_e2e;
mod compiler_root_fixes_e2e;
mod single_spine_oracle_e2e;
mod fuzz_rustc_diag_e2e;
mod workspace_quality_e2e;
mod nostd_workspace_cli_e2e;
mod generics_diamond_perf_e2e;
mod nested_generics_effects_e2e;
mod cross_mod_fmt_lsp_repro_e2e;
mod monorepo_complete_e2e;
mod conformance_v28_e2e;
mod native_surface_conformance_e2e;
mod differential_e2e;
mod closed_loop_e2e;
