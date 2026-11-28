// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Unified 6-Stage Single-Spine Compiler Driver for Gift v1.0.
//!
//! Orchestrates all six mandatory, non-bypassable compilation stages:
//!
//!   Stage 1-2: `spine_stage1_cst_hir::lower_sources_to_resolved`
//!
//!   Stage 3:   `spine_stage3_thir::check_program_to_thir`
//!
//!   Stage 4:   `spine_stage4_mir::lower_and_optimize_mir`
//!
//!   Stage 5:   `spine_stage5_verify::verify_program_spine`
//!
//!   Stage 6A:  `spine_stage6_rust0::emit_program_rust0`
//!
//!   Stage 6B:  `spine_stage6_vm::run_program_on_vm`

mod diagnostics;
mod mir_opt;
#[path = "core_pipeline.rs"]
mod p1_pipeline;
#[path = "surface_checks.rs"]
mod p1_surface_checks;
mod pipeline;
mod rust0_quality;

#[cfg(test)]
mod tests;

use crate::Program;
use crate::spine_stage3_thir::ThirProgram;
use crate::spine_stage4_mir::MirProgram;
use crate::spine_stage5_verify::{DesignProofErasureMetadata, VerifiedProgram};
use crate::spine_stage6_rust0::SpineRustArtifact;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

pub use diagnostics::parse_desugar_diagnostic;
pub use p1_pipeline::{
    SpineP1FullReport, SystemSpecIrSummary, spine_p1_build_source, spine_p1_check_source,
    spine_p1_run_source,
};
pub use pipeline::{
    spine_build_program, spine_build_source, spine_check_program, spine_check_source,
    spine_check_workspace, spine_run_program, spine_run_source,
};
pub use rust0_quality::{
    Rust0QualityAudit, enforce_final_rust0_quality_contract, polish_final_rust0_source,
    verify_final_paradigm_and_rust0,
};

pub const STAGE_1_2: &str = "stage1_2_cst_hir";
pub const STAGE_3: &str = "stage3_thir";
pub const STAGE_4: &str = "stage4_mir";
pub const STAGE_5: &str = "stage5_verify";
pub const STAGE_6_RUST0: &str = "stage6_rust0";
pub const STAGE_6_VM: &str = "stage6_vm";

/// Unified proof-level diagnostic emitted by any stage of the 6-stage single spine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedDiagnostic {
    pub code: String,
    pub stage: String,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub derivation: Vec<String>,
    pub witness: Option<String>,
    pub fix_hint: String,
}

impl UnifiedDiagnostic {
    /// Renders a structured, proof-level human-readable diagnostic report.
    pub fn render_human(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "error[{}] ({}) at {}:{}:{}: {}",
            self.code, self.stage, self.file, self.line, self.col, self.message
        );
        if !self.derivation.is_empty() {
            let _ = writeln!(out, "  derivation:");
            for (idx, step) in self.derivation.iter().enumerate() {
                let _ = writeln!(out, "    {}. {}", idx + 1, step);
            }
        }
        if let Some(ref w) = self.witness {
            let _ = writeln!(out, "  witness/counterexample: {}", w);
        }
        if !self.fix_hint.is_empty() {
            let _ = writeln!(out, "  fix: {}", self.fix_hint);
        }
        out
    }
}

/// Summary report produced after running Stages 1 through 5 across a workspace or single file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpineCheckReport {
    pub stages_passed: Vec<String>,
    pub module_count: usize,
    pub checked_expr_count: usize,
    pub constants_folded: usize,
    pub dead_stmts_removed: usize,
    pub wall2_designs_verified: usize,
    pub diagnostics: Vec<UnifiedDiagnostic>,
}

/// Full output of Stages 1 through 6A (Rust-0 high-performance backend emission).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineBuildOutput {
    pub check_report: SpineCheckReport,
    pub rust_artifact: SpineRustArtifact,
}

/// Compiled per-module unit preserving Stage 3 THIR summary, Stage 4 optimized MIR,
/// and Stage 5 Wall 2 verification & proof-erasure metadata for Stage 6A/6B backends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledUnit {
    pub file: String,
    pub program: Program,
    pub thir: ThirProgram,
    pub mir: MirProgram,
    pub verified: VerifiedProgram,
    pub proof_erasure: Vec<DesignProofErasureMetadata>,
}
