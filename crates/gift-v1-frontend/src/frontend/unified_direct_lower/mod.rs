//! @spec(SPEC-M4) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Gift P-1 CST -> HIR / Rust-0 IR direct lowerer (aligned with ADR-072 / ADR-073 / ADR-074, succeeding ADR-063 / ADR-064).
//!
//! EB-2 hybrid bootstrap three-zone routing contract (ADR-073):
//!
//!   `ZoneACoreM0` (`core_m0`): deterministic pure kernel with no dynamic heap and no host FFI;
//!
//!   `ZoneBDistM2` (`dist_m2`): managed dynamic heap / algorithm / orchestration layer (direct host FFI forbidden);
//!
//!   `ZoneCAppHost` (`app_host`): host FFI adapter boundary with strict one-way isolation (`ZoneC -> ZoneB -> ZoneA` only).
//!
//! Core static lowering invariants:
//!
//!   `check cond else { e : Never }`: enforces that the `else` branch has type `HirType::Never`;
//!
//!   Bounded `for` loops: tracks loop depth, validates `break`/`continue` (`Never`) scoping, and preserves `within` fuel bounds;
//!
//!   `else`-less `when`: permits only `Unit` / `Never` branch bodies and lowers to `Unit`;
//!
//!   Unique state-transition operators `<-`/`+=`/`-=` lower explicitly to `HirStmt::StateTransition` with zero mutable-receiver methods;
//!
//!   Preserves FE-04 module-private visibility (`_helper` -> `pub(crate)`) and emits deterministic Rust-0 source.

use std::collections::{BTreeMap, BTreeSet};

use crate::unified_cst::{
    BinaryOp, BindStmt, Block, CallArg, CstFnDecl, CstItem, CstProgram, CstType, DecideDecl,
    ElseBranch, Expr, InvariantDecl, InvariantKind, LambdaParam, Literal, MatchArmBody, MatchExpr,
    Pattern, PortDecl, Stmt, TransitionOp, UnaryOp, UnitDecl, WhenExpr,
};
use crate::unified_lexer::{Span, Visibility, visibility_of};

mod eb2_zone;
mod hir_types;
mod lowerer;
mod lowerer_expr;
mod program_lower;
mod rust0_emit;
#[cfg(test)]
mod tests;

pub use eb2_zone::{Eb2ExecutionZone, classify_eb2_zone};
pub use hir_types::{
    BUILTIN_DIVERGING, HirBlock, HirDecide, HirExpr, HirExprKind, HirFnDecl, HirInvariant, HirItem,
    HirMatchArm, HirModule, HirPattern, HirPort, HirStmt, HirType, HirTypeDecl, HirTypeInvariant,
    HirUnit, LowerDiagnostic, MAX_RECURSION_DEPTH,
};
pub use lowerer::{lower_program, try_lower_program};
pub use program_lower::{
    extract_invariant_evidence, lower_cst_to_program, lower_cst_to_program_structured,
    lower_p1_source_direct, lower_p1_source_direct_structured,
};
pub use rust0_emit::{emit_rust0, rename_decide};

use hir_types::resolve_pure_method;
use lowerer::DirectLowerer;
#[cfg(test)]
use program_lower::parse_core_type_str;
use program_lower::{extract_leading_dot_check_variant, parse_hir_type_str};

pub(super) const ERR_E_LOW_UNKNOWN_CTOR_FIELD: &str = "E-LOW-UNKNOWN-CTOR-FIELD";
