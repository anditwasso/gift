//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! P-1 Maranget (2008) Optimal Pattern Matching Decision Tree Compiler &
//! MVS-2A Non-Lexical Lifetimes (NLL) Borrow/Move Analyzer (`p1_maranget_nll`).
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]` (zero `unsafe`)
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections
//!
//!   Zero floating-point types or operations
//!
//!   Maranget (2008) necessity + minimum branching-factor column selection heuristic,
//!   exact matrix specialization (`specialize`) and default matrix (`default_matrix`),
//!   static exhaustiveness (`is_exhaustive`), and unreachable arm detection (`unreachable_arms`)
//!
//!   MVS-2A CFG-based Non-Lexical Lifetimes (NLL) liveness & ownership state tracking
//!   (`Owned`, `SharedBorrowed`, `MutBorrowed`, `Moved`) with zero runtime RC/GC


mod ast_nll_lower;
mod maranget;
mod nll;
mod program_analysis;
#[cfg(test)]
mod tests;

pub use maranget::{
    ColumnHeuristicScore, CtorSig, DecisionTree, Pattern, PatternMatrix, PatternRow,
    TypeRegistry, compile_decision_tree,
};
pub use nll::{
    NllAnalyzer, NllBlock, NllCfg, NllDiagnostic, NllFunctionReport, NllLoan, NllLoanKind,
    NllOp, NllViolationKind, OwnershipState,
};
pub use program_analysis::{P1MarangetNllReport, analyze_p1_maranget_and_nll};

// ============================================================================
// Diagnostic Codes
// ============================================================================

/// Emitted when a `match` expression's compiled decision tree contains a `Fail` leaf.
pub const ERR_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";

/// Emitted when a `match` arm is never reached by any `Leaf` in the decision tree.
pub const WARN_PAT_REDUNDANT: &str = "W-PAT-REDUNDANT";

/// Emitted when a non-Copy variable is moved more than once without re-initialization.
pub const ERR_NLL_MOVE_AFTER_MOVE: &str = "E-NLL-MOVE-AFTER-MOVE";

/// Emitted when a variable is read or borrowed after its ownership was moved out.
pub const ERR_NLL_USE_AFTER_MOVE: &str = "E-NLL-USE-AFTER-MOVE";

/// Emitted when a mutable borrow overlaps a live shared or mutable borrow.
pub const ERR_NLL_MUT_BORROW_OVERLAP: &str = "E-NLL-MUT-BORROW-OVERLAP";

/// Emitted when a variable is moved while an NLL loan on it is still live.
pub const ERR_NLL_MOVE_WHILE_BORROWED: &str = "E-NLL-MOVE-WHILE-BORROWED";

/// Emitted when a variable is mutated/re-assigned while an NLL loan on it is still live.
pub const ERR_NLL_ASSIGN_WHILE_BORROWED: &str = "E-NLL-ASSIGN-WHILE-BORROWED";

