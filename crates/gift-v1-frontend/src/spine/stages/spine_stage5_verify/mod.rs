//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Stage 4->5 of the Gift v1.0 6-Stage Single-Spine Compiler:
//! Live Wall 2 Conservation & Non-Negativity Verification, Counterexample Witness
//! Diagnostics, and Proof-Erasure Metadata Synthesis.
//!
//! Responsibilities:
//!
//!   Extract all `DesignDecl` state machines and top-level `SpecConservesDecl` laws
//!   from a parsed `crate::Program`.
//!
//!   Recursively lower each `design`'s `spec conserves` (including chained and
//!   disjoint multi-pair conservation laws), `spec must`, and `on` transitions
//!   (supporting constant and symbolic parameter deltas, reversed guard orientations,
//!   and compound conjunctive guard lower bounds) into
//!   `vcgen_wall2_certifier::ConservationObligation`.
//!
//!   Emit explicit `E-VER-NONLINEAR-TRANSITION` / `E-VER-UNKNOWN-STATE` diagnostics
//!   instead of silently skipping unsupported or undeclared transition updates.
//!
//!   Execute LIVE Wall 2 `GFC1 v2` certification via
//!   `vcgen_wall2_certifier::certify_conservation_with_wall2` and
//!   `crate::synthesize_conservation_proof` + `gift_kernel_checker::verify_gfc1_proof`.
//!
//!   Validate the Stage 5 <-> Wall 2 cross-boundary contract (22-opcode `GFC1 v2`
//!   fail-closed stream validation, Domain 18 `GFTSPAN2` / `GFC1:V2:CERT` SHA-256 tag
//!   alignment, and target-derived `Stage5TargetStackPolicy` threading).
//!
//!   Synthesize `proof_erased_codegen::VerifiedRange` metadata for certified designs
//!   OR emit deterministic `VerifyDiagnostic` records carrying concrete counterexample
//!   witness states and actionable fix hints.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules + `gift_kernel_checker`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections only
//!
//!   Checked `i128` arithmetic throughout (zero silent overflow)

use crate::proof_erased_codegen::VerifiedRange;
use std::collections::BTreeMap;

mod guard_bounds;
mod linear_eval;
mod must_bounds;
mod proof_erasure;
mod transition_lowering;
mod type_invariants;
mod wall2_verify;

pub use proof_erasure::derive_proof_erasure_metadata;
pub use type_invariants::{
    ERR_E_VER_TYPE_INVARIANT_VIOLATED, verify_program_spine_with_mir,
    verify_program_spine_with_source, verify_program_spine_with_type_obligations,
};
pub use wall2_verify::{
    Stage5TargetStackPolicy, VerifiedProgramWithPolicy, WALL2_DOMAIN_CERT_V2,
    WALL2_DOMAIN_GFTSPAN2_FILE, WALL2_GFC1_V2_OPCODES, compute_wall2_domain_sha256,
    validate_gfc1_v2_opcode_stream, verify_program_spine, verify_program_spine_with_stack_policy,
    verify_wall2_domain_tags_aligned,
};

/// Wall 2 verification certificate for a single `design` state machine.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DesignVerificationCert {
    pub design_name: String,
    pub proof_steps: usize,
    pub wall2_verified: bool,
    pub receipt_digest: String,
}

/// Wall 2 verification certificate for a single type-owned invariant obligation
/// (`always` / `keep` / `never`) on a nominal record type.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TypeInvariantCert {
    pub type_name: String,
    pub kind: String,
    pub clause_index: usize,
    pub predicate_summary: String,
    pub checked_construction_sites: usize,
    pub proof_steps: usize,
    pub wall2_verified: bool,
    pub receipt_digest: String,
}

/// Aggregated Stage 5 verification outcome across an entire `Program`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VerifiedProgram {
    pub design_certs: Vec<DesignVerificationCert>,
    pub type_invariant_certs: Vec<TypeInvariantCert>,
    pub spec_receipt_count: usize,
    pub all_wall2_verified: bool,
}

/// Concrete verification failure diagnostic with a counterexample witness state
/// and an actionable fix hint.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VerifyDiagnostic {
    pub code: String,
    pub design_name: String,
    pub transition: String,
    pub reason: String,
    pub counterexample: BTreeMap<String, i128>,
    pub fix_hint: String,
}

/// Wall 2 proof-erasure metadata derived for a certified `design` state machine,
/// mapping verified state variables to exact `VerifiedRange` intervals backed by
/// the Wall 2 `receipt_digest`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignProofErasureMetadata {
    pub design_name: String,
    pub receipt_digest: String,
    pub verified_ranges: BTreeMap<String, VerifiedRange>,
    pub checks_eliminated: usize,
    pub checks_retained: usize,
}

#[path = "../../passes/verify_pass/mod.rs"]
mod p1_verify_pass;
pub use p1_verify_pass::*;

#[cfg(test)]
mod tests;
