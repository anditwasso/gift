//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
//! Gift Final Paradigm & Soundness Checker (Rust 2024, pure `std`):
//!
//!   Zero mutable-receiver methods (`a.f(b)` strictly pure value).
//!
//!   MVS-2A value semantics & local `for` slot `<-` / `+=` / `-=` legality.
//!
//!   Maranget matrix pattern-matching exhaustiveness & redundant arm detection.
//!
//!   Bounded `for` termination, `check cond else { e : Never }` divergence,
//!    and unit-typed `when` without `else`.

mod checker;
mod hir_bridge;
mod maranget;
mod model;
#[cfg(test)]
mod tests;

use crate::llm_compact_diag::{DiagDomain, ErrorCode, SourceSpan, UnifiedDiagnostic};

pub use checker::FinalParadigmChecker;
pub use hir_bridge::check_hir_with_final_paradigm;
pub use maranget::{MarangetReport, check_match_exhaustiveness};
pub use model::{
    CtorSig, DEFAULT_MAX_LOOP_BOUND, Expr, FnItem, ForBound, LoopSlotDecl, MatchArm, MethodSig,
    Pattern, ReceiverKind, SlotUpdateOp, Stmt, TypeEnv, TypeSig,
};

/// Builds a [`UnifiedDiagnostic`] from a full canonical `E-<DOMAIN>-<SLUG>` code literal.
///
/// Total by construction: the crate denies `clippy::expect_used` and `clippy::panic`, and a
/// diagnostic-emitting path must never unwind. Every call site passes a canonical literal, so
/// the fallback arm is unreachable in practice and merely keeps the function total.
fn paradigm_error(
    full_code: &str,
    span: SourceSpan,
    message: impl Into<String>,
) -> UnifiedDiagnostic {
    match ErrorCode::parse(full_code) {
        Some(parsed) => UnifiedDiagnostic::error(parsed.domain, parsed.slug, span, message),
        None => UnifiedDiagnostic::error(
            DiagDomain::Ver,
            "MALFORMED-DIAGNOSTIC-CODE",
            span,
            format!("{full_code}: {}", message.into()),
        ),
    }
}

fn is_forbidden_runtime_type_inspect_op(name: &str) -> bool {
    matches!(
        name,
        "typeof"
            | "instanceof"
            | "type_id"
            | "type_name_of_val"
            | "downcast"
            | "downcast_ref"
            | "downcast_mut"
            | "is_instance"
    )
}
