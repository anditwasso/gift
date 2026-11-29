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
use crate::stack_bound::{
    DEFAULT_EMBEDDED_THREAD_STACK_BYTES, MAX_COREM0_STACK_BYTES, StackBudget,
};
use crate::workspace_manifest::{
    CompilerLimits, ERR_LIMIT_STACK_LAW, LimitsConfig, Rust0ArchitectureLimits,
    Rust0MechanizationLimits,
};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

pub use diagnostics::parse_desugar_diagnostic;
pub use p1_pipeline::{
    SpineP1CheckedProgram, SpineP1FullReport, SystemSpecIrSummary, spine_p1_build_source,
    spine_p1_build_source_with_config, spine_p1_check_source, spine_p1_check_source_with_config,
    spine_p1_compile_source, spine_p1_compile_source_with_config, spine_p1_run_source,
    spine_p1_run_source_with_config,
};
pub use pipeline::{
    spine_build_program, spine_build_program_with_config, spine_build_source,
    spine_build_source_with_config, spine_check_program, spine_check_program_with_config,
    spine_check_source, spine_check_source_with_config, spine_check_workspace,
    spine_check_workspace_with_config, spine_run_program, spine_run_program_with_config,
    spine_run_source, spine_run_source_with_config,
};
pub use rust0_quality::{
    Rust0QualityAudit, audit_rust0_architecture_compliance, enforce_final_rust0_quality_contract,
    enforce_final_rust0_quality_contract_with_limits, polish_final_rust0_source,
    polish_final_rust0_source_with_limits, verify_final_paradigm_and_rust0,
};

pub const STAGE_1_2: &str = "stage1_2_cst_hir";
pub const STAGE_3: &str = "stage3_thir";
pub const STAGE_4: &str = "stage4_mir";
pub const STAGE_5: &str = "stage5_verify";
pub const STAGE_6_RUST0: &str = "stage6_rust0";
pub const STAGE_6_VM: &str = "stage6_vm";

/// Default Zone B struct boxing threshold in bytes (Class 2 default).
pub const DEFAULT_ZONE_B_BOX_THRESHOLD_BYTES: usize = 1_024;

/// Target-derived Class 1 stack policy threaded through Stages 1 through 6.
///
/// Enforces the Class 1 physical stack law:
/// `ptr_bytes in {4, 8}`, `thread_stack_bytes > 0`, and
/// `1 <= max_step_stack_bytes <= thread_stack_bytes / 4`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetStackPolicy {
    pub target_profile: String,
    pub ptr_bytes: u8,
    pub thread_stack_bytes: usize,
    pub max_step_stack_bytes: usize,
}

impl TargetStackPolicy {
    /// Conservative embedded `core_m0` default (`PTR = 4`, 64 KiB thread stack -> 16 KiB step budget).
    pub fn embedded_default() -> Self {
        Self {
            target_profile: "embedded_ptr4".to_string(),
            ptr_bytes: 4,
            thread_stack_bytes: DEFAULT_EMBEDDED_THREAD_STACK_BYTES,
            max_step_stack_bytes: MAX_COREM0_STACK_BYTES,
        }
    }

    /// Resolves a Class 1 validated [`TargetStackPolicy`] from `gift.toml [limits.*]` for `target_name`.
    pub fn from_limits(limits: &LimitsConfig, target_name: &str) -> Result<Self, String> {
        let max_step_stack_bytes = limits.effective_step_stack_bytes(target_name)?;
        let target = limits.targets.get(target_name).ok_or_else(|| {
            format!("[{ERR_LIMIT_STACK_LAW}] unknown target profile '{target_name}'")
        })?;
        Ok(Self {
            target_profile: target_name.to_string(),
            ptr_bytes: target.ptr_bytes,
            thread_stack_bytes: target.thread_stack_bytes,
            max_step_stack_bytes,
        })
    }

    /// Converts this policy into a [`StackBudget`] for call-graph verification.
    pub const fn as_stack_budget(&self) -> StackBudget {
        StackBudget {
            thread_stack_bytes: self.thread_stack_bytes,
            max_step_stack_bytes: self.max_step_stack_bytes,
        }
    }

    /// Validates the Class 1 physical pointer-width and stack-ceiling laws.
    pub fn validate_class1_law(&self) -> Result<(), String> {
        if self.ptr_bytes != 4 && self.ptr_bytes != 8 {
            return Err(format!(
                "[{ERR_LIMIT_STACK_LAW}] target '{}': ptr_bytes={} is invalid (only 4 or 8 allowed)",
                self.target_profile, self.ptr_bytes
            ));
        }
        self.as_stack_budget()
            .validate_class1_law()
            .map_err(|diag| format!("[{}] {}", diag.code, diag.message))
    }
}

impl Default for TargetStackPolicy {
    fn default() -> Self {
        Self::embedded_default()
    }
}

/// Canonical end-to-end configuration for the 6-stage Single-Spine compiler pipeline.
///
/// Threads `gift.toml [limits.*]` (`TargetStackPolicy`, `max_step_stack_bytes`, diagnostic caps)
/// and middle-end/backend optimization toggles cleanly through Stages 1 through 6.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpinePipelineConfig {
    /// Target-derived Class 1 stack policy (`[limits.targets.<name>]` + `[limits.core_m0]`).
    pub target_stack_policy: TargetStackPolicy,
    /// Effective worst-case `core_m0` step stack ceiling in bytes (defaults to `16_384`).
    pub max_step_stack_bytes: usize,
    /// Enables Stage 4 MIR constant folding, dead-code elimination, and P-1 middle-end passes.
    pub enable_mir_opt: bool,
    /// Enables Stage 5 Wall 2 proof-erasure metadata derivation and proof-erased Rust-0 lowering.
    pub enable_proof_erasure: bool,
    /// Enables zero-padding alignment-descending struct and design state layout reordering.
    pub enable_layout_opt: bool,
    /// Byte threshold above which Zone B structs are promoted for boxed helpers.
    pub zone_b_box_threshold_bytes: usize,
    /// Maximum diagnostics retained per pipeline invocation (`[limits.compiler].max_diagnostics`).
    pub max_diagnostics: usize,
    /// `[limits.rust0_mechanization]` thresholds and guardrails for Stage 6A Rust-0 passes.
    pub rust0_mechanization: Rust0MechanizationLimits,
    /// `[limits.rust0_architecture]` thresholds and guardrails for Stage 6A architecture synthesis.
    pub rust0_architecture: Rust0ArchitectureLimits,
}

impl Default for SpinePipelineConfig {
    fn default() -> Self {
        let target_stack_policy = TargetStackPolicy::embedded_default();
        let max_step_stack_bytes = target_stack_policy.max_step_stack_bytes;
        Self {
            target_stack_policy,
            max_step_stack_bytes,
            enable_mir_opt: true,
            enable_proof_erasure: true,
            enable_layout_opt: true,
            zone_b_box_threshold_bytes: DEFAULT_ZONE_B_BOX_THRESHOLD_BYTES,
            max_diagnostics: CompilerLimits::default().max_diagnostics,
            rust0_mechanization: Rust0MechanizationLimits::default(),
            rust0_architecture: Rust0ArchitectureLimits::default(),
        }
    }
}

impl SpinePipelineConfig {
    /// Constructs a validated [`SpinePipelineConfig`] from `gift.toml [limits.*]` for `target_name`.
    pub fn from_workspace_limits(limits: &LimitsConfig, target_name: &str) -> Result<Self, String> {
        limits
            .validate_class1_laws()
            .map_err(|violations| violations.join("; "))?;
        let target_stack_policy = TargetStackPolicy::from_limits(limits, target_name)?;
        let max_step_stack_bytes = target_stack_policy.max_step_stack_bytes;
        let cfg = Self {
            target_stack_policy,
            max_step_stack_bytes,
            max_diagnostics: limits.compiler.max_diagnostics.max(1),
            rust0_mechanization: limits.rust0_mechanization.clone(),
            rust0_architecture: limits.rust0_architecture.clone(),
            ..Self::default()
        };
        cfg.validate()?;
        Ok(cfg)
    }

    /// Replaces the target stack policy and synchronizes `max_step_stack_bytes`.
    #[must_use]
    pub fn with_target_stack_policy(mut self, policy: TargetStackPolicy) -> Self {
        self.max_step_stack_bytes = policy.max_step_stack_bytes;
        self.target_stack_policy = policy;
        self
    }

    /// Overrides the step stack ceiling on both `max_step_stack_bytes` and `target_stack_policy`.
    #[must_use]
    pub fn with_max_step_stack_bytes(mut self, bytes: usize) -> Self {
        self.max_step_stack_bytes = bytes;
        self.target_stack_policy.max_step_stack_bytes = bytes;
        self
    }

    /// Returns the effective Class 1 step stack ceiling in bytes.
    pub const fn effective_max_step_stack_bytes(&self) -> usize {
        if self.max_step_stack_bytes < self.target_stack_policy.max_step_stack_bytes {
            self.max_step_stack_bytes
        } else {
            self.target_stack_policy.max_step_stack_bytes
        }
    }

    /// Validates Class 1 stack laws and positive pipeline bounds.
    pub fn validate(&self) -> Result<(), String> {
        self.target_stack_policy.validate_class1_law()?;
        let law_ceiling = self.target_stack_policy.thread_stack_bytes / 4;
        if self.max_step_stack_bytes == 0 || self.max_step_stack_bytes > law_ceiling {
            return Err(format!(
                "[{ERR_LIMIT_STACK_LAW}] max_step_stack_bytes={} violates Class 1 stack law (must be 1..={law_ceiling}, derived from thread_stack_bytes={}/4)",
                self.max_step_stack_bytes, self.target_stack_policy.thread_stack_bytes
            ));
        }
        if self.max_diagnostics == 0 {
            return Err(format!(
                "[{ERR_LIMIT_STACK_LAW}] max_diagnostics must be >= 1"
            ));
        }
        Ok(())
    }
}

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
