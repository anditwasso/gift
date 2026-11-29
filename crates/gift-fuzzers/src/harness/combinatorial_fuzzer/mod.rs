//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Deterministic Grammar-Guided `.gift` Source Text Combinatorial Program
//! Generator, 6-Stage Single-Spine 3-Way Oracle Harness, and Live
//! `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` Batch
//! Differential Oracle.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules (`spine_driver`, `vm_full_compiler`,
//!   `parse`, `check_program`)
//!
//!   Strictly deterministic `SplitMix64` PRNG
//!
//!   Deterministic `BTreeMap`/`BTreeSet` collections only (zero `HashMap`/`HashSet`)
//!
//!   Zero `gen` keyword usage (Rust 2024 compliant)
//!
//!   End-to-end 3-way oracle over REAL `.gift` source text through the unified 6-stage spine:
//!
//!   `gift_v1_frontend::spine_driver::spine_check_source` (Stages 1-5: CST/HIR, THIR, MIR/SSA, Wall 2)
//!
//!   `gift_v1_frontend::spine_driver::spine_build_source` (Stage 6A: `#![forbid(unsafe_code)]` Rust-0)
//!
//!   `gift_v1_frontend::spine_driver::spine_run_source` (Stage 6B: full-feature `gift-vm` vs exact `i128` oracle)
//!
//!   Live batch differential oracle compiling N generated multi-feature modules in a single
//!   `rustc --edition 2024 -C opt-level=3 -D warnings` invocation and checking 100% bit-exact
//!   parity against `gift-vm`.

use serde::{Deserialize, Serialize};

// ============================================================================
// Deterministic SplitMix64 PRNG (Canonical Re-Export)
// ============================================================================

pub use gift_v1_frontend::det_prng::SplitMix64;

mod core_generators;
mod design_generators;
mod ergonomic_generators;
mod helpers;
mod live_diff;
mod oracle;
#[cfg(test)]
mod tests;

pub use core_generators::generate_combinatorial_corpus;
pub use design_generators::generate_design_and_borrow_corpus;
pub use ergonomic_generators::generate_ergonomic_combinatorial_corpus;
pub use live_diff::run_live_rustc_differential_batch;
pub use oracle::{
    corpus_kind_histogram, run_combinatorial_oracle, run_combinatorial_oracle_with_backend,
    run_design_and_borrow_oracle, run_ergonomic_combinatorial_oracle,
    run_phase_d_plus_2000_case_oracle,
};

// ============================================================================
// Public Combinatorial Corpus, Oracle & Live Differential Types
// ============================================================================

/// All 10 grammar-guided valid and invalid `.gift` fuzzing categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FuzzCaseKind {
    ValidArithBranch,
    ValidLoopVarSum,
    ValidRecordMatch,
    ValidDesignVault,
    InvalidAtAttribute,
    InvalidTypeMismatch,
    InvalidNonExhaustiveMatch,
    InvalidPureEffectViolation,
    InvalidUnknownField,
    InvalidMalformedSyntax,
}

impl FuzzCaseKind {
    /// Canonical ordered list of all 10 `FuzzCaseKind` categories.
    pub const ALL: [FuzzCaseKind; 10] = [
        Self::ValidArithBranch,
        Self::ValidLoopVarSum,
        Self::ValidRecordMatch,
        Self::ValidDesignVault,
        Self::InvalidAtAttribute,
        Self::InvalidTypeMismatch,
        Self::InvalidNonExhaustiveMatch,
        Self::InvalidPureEffectViolation,
        Self::InvalidUnknownField,
        Self::InvalidMalformedSyntax,
    ];

    /// Whether programs of this category are expected to pass parsing, checking,
    /// Rust-0 codegen, and VM execution.
    pub const fn expect_valid(self) -> bool {
        matches!(
            self,
            Self::ValidArithBranch
                | Self::ValidLoopVarSum
                | Self::ValidRecordMatch
                | Self::ValidDesignVault
        )
    }
}

/// A single deterministically generated `.gift` test program and its oracle expectations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedGiftCase {
    pub seed: u64,
    pub kind: FuzzCaseKind,
    pub expect_valid: bool,
    pub source: String,
    pub expected_entry: String,
    pub expected_int_result: Option<i128>,
}

/// Aggregate result of running the 3-way combinatorial oracle over a generated corpus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FuzzOracleReport {
    pub total_cases: usize,
    pub valid_passed: usize,
    pub invalid_rejected_with_diag: usize,
    pub panics_caught: usize,
    pub failures: Vec<String>,
}

/// Aggregate result of compiling a batch of generated multi-feature `.gift` programs
/// through a single live `rustc --edition 2024 -C opt-level=3 -D warnings` invocation
/// and comparing native execution against `gift-vm`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRustcDiffReport {
    pub cases_compiled: usize,
    pub bit_exact_matches: usize,
    pub rustc_warnings_or_errors: Vec<String>,
    pub parity_mismatches: Vec<String>,
}
