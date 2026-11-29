// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]
// @spec(SPEC-M4)

//! `gift-interop`: Semantic AST lifter, shadow cutover verifier, repository
//! scanner, incremental lift-sync triage, and zero-drift polyglot SDK bindgen
//! for Gift v1.0.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)

pub mod ast_semantic_lifter;
pub mod interop_lifter_shadow;
pub mod lift_sync_triage;
pub mod polyglot_sdk_bindgen;
pub mod repo_lifter_scanner;
