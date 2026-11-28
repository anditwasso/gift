//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Stage 1 -> Stage 2 of the Gift v1.0 6-Stage Single-Spine Compiler.
//!
//! Bridges raw multi-file `.gift` source texts through:
//!
//!   Lightweight deterministic source pre-normalization (UTF-8 BOM stripping and
//!    LF line-ending normalization) so spans and witnesses are platform-independent.
//!
//!   Lossless error-recovering CST parsing (`crate::error_recovering_cst::parse_lossless_cst`)
//!    to capture multi-error syntax diagnostics and recovered IDE symbols.
//!
//!   Strict Pratt AST parsing (`crate::parse`) to produce typed `crate::Program` units.
//!
//!   Cross-module symbol extraction (`ModuleUnit`) and workspace linking
//!    (`crate::cross_module_linker::link_modules`) to verify the 3-tier visibility
//!    lattice (`Private < PubPkg < Pub`) and acyclic topological build order,
//!    emitting proof-level derivation chains, counterexample witnesses, and
//!    exhaustive per-code fix hints with zero catch-all fallbacks.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules only
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections (zero `HashMap` / `HashSet`)
//!
//!   Rust 2024 edition compliant

mod diagnostics;
#[path = "hir_bridge.rs"]
mod p1_bridge;
mod pipeline;
mod symbols;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fmt;

use crate::Program;
use crate::cross_module_linker::{LinkedWorkspace, SymbolKind, Visibility};
use crate::error_recovering_cst::parse_lossless_cst;

pub use p1_bridge::{
    P1Stage1HirOutput, lower_p1_source_to_program, lower_p1_source_to_stage1_hir,
};
pub use pipeline::{
    inspect_workspace_symbol_table, lower_sources_to_resolved,
    lower_sources_with_visibility_audit,
};

/// Verifies lossless byte-exact CST roundtrip for Stage 1 single-spine convergence,
/// wired directly to canonical `v27_unified_cst` alongside `error_recovering_cst`.
pub fn verify_stage1_rowan_cst_lossless(source: &str) -> bool {
    let lex_out = crate::v27_unified_lexer::lex(source);
    let _cst = crate::v27_unified_cst::parse(&lex_out.tokens);
    let parsed = parse_lossless_cst(source);
    crate::error_recovering_cst::reconstruct_source(&parsed.root) == source
}

// ============================================================================
// Public Stage 1 -> 2 Spine Types
// ============================================================================

/// A single raw `.gift` source file entering Stage 1 of the compiler spine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub path: String,
    pub content: String,
}

/// Structured, causal diagnostic emitted by any stage of the 6-stage compiler spine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineDiagnostic {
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

impl fmt::Display for SpineDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] ({}) {}:{}:{}: {}",
            self.code, self.stage, self.file, self.line, self.col, self.message
        )
    }
}

impl std::error::Error for SpineDiagnostic {}

/// A parsed and resolved single-file compilation unit within a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedUnit {
    pub file: String,
    pub module_name: String,
    pub program: Program,
    pub cst_error_count: usize,
}

/// Unified Stage 1 -> 2 output: topologically ordered, visibility-checked workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedWorkspace {
    pub topo_order: Vec<String>,
    pub units: BTreeMap<String, ResolvedUnit>,
    pub linked: LinkedWorkspace,
}

/// Read-only inspection view of a resolved workspace symbol and its defining file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SymbolInspectionEntry {
    pub module: String,
    pub file: String,
    pub name: String,
    pub kind: SymbolKind,
    pub visibility: Visibility,
    pub signature: String,
}

