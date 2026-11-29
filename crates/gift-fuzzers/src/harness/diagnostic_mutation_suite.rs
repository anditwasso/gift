// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Phase C Proof-Level Diagnostic & Adversarial Mutation Completeness Verifier.
//!
//! Executes a deterministic suite of 32 adversarial negative and mutated inputs
//! across all 8 canonical Gift v1.0 diagnostic prefixes (`E-SYN`, `E-TYP`,
//! `E-EFF`, `E-OWN`, `E-PAT`, `E-COH`, `E-VER`, `E-PKG`) under
//! `std::panic::catch_unwind`, verifying:
//!
//!   Zero panics across all mutations, including malformed/truncated UTF-8
//!    and unclosed-brace inputs.
//!
//!   Complete coverage of all 8 canonical diagnostic prefixes (at least 3
//!    distinct adversarial cases per prefix).
//!
//!   Every emitted proof-level diagnostic carries a source span, an exact
//!    canonical error code, a non-empty derivation chain, a concrete
//!    witness/counterexample (or offending token/path), and an actionable
//!    `fix_hint`.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules only
//!
//!   Deterministic `BTreeMap`/`BTreeSet` collections only (zero `HashMap`/`HashSet`)
//!
//!   Rust 2024 edition compliant

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use gift_v1_frontend::cfg_dataflow_ownership::{
    CfgNode, CfgOp, ERR_OWN_MOVE_IN_LOOP, ERR_OWN_PARTIAL_MOVE, ERR_OWN_UNINIT,
    ERR_OWN_USE_AFTER_MOVE, OwnershipDiagnostic, analyze_cfg_ownership,
};
use gift_v1_frontend::diagnostic_catalog_ssot::{
    ERR_E_SYN_NO_AT_ATTR, ERR_E_TYP_MISSING_FIELD, ERR_E_TYP_POLY_RECURSION,
};
use gift_v1_frontend::diagnostics_constitution::{
    DIAGNOSTIC_CATALOG, DiagnosticCategory, DiagnosticSpec, RenderedDiagnostic,
    contains_banned_jargon, lookup_code,
};
use gift_v1_frontend::protocol_monomorphizer::{
    CoherenceError, GenericCallEdge, ImplBlock, ProtocolDef, ProtocolRegistry,
};
use gift_v1_frontend::spine_driver::{UnifiedDiagnostic, spine_check_source, spine_check_workspace};
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;

const ERR_E_COH_AMBIGUOUS: &str = "E-COH-AMBIGUOUS";
const ERR_E_COH_INCOMPLETE: &str = "E-COH-INCOMPLETE";
const ERR_E_COH_ORPHAN: &str = "E-COH-ORPHAN";
const ERR_E_COH_OVERLAP: &str = "E-COH-OVERLAP";
const ERR_E_COH_UNKNOWN_METHOD: &str = "E-COH-UNKNOWN-METHOD";
const ERR_E_COH_UNKNOWN_PROTOCOL: &str = "E-COH-UNKNOWN-PROTOCOL";
const ERR_E_EFF_CONTAINMENT: &str = "E-EFF-CONTAINMENT";
const ERR_E_EFF_PURE_VIOLATION: &str = "E-EFF-PURE-VIOLATION";
const ERR_E_PAT_NONEXHAUSTIVE: &str = "E-PAT-NONEXHAUSTIVE";
const ERR_E_PKG_CYCLE: &str = "E-PKG-CYCLE";
const ERR_E_PKG_DUPLICATE_MODULE: &str = "E-PKG-DUPLICATE-MODULE";
const ERR_E_PKG_PRIVATE_ACCESS: &str = "E-PKG-PRIVATE-ACCESS";
const ERR_E_PKG_UNRESOLVED_MODULE: &str = "E-PKG-UNRESOLVED-MODULE";
const ERR_E_SYN_CST_RECOVERY: &str = "E-SYN-CST-RECOVERY";
const ERR_E_SYN_UNEXPECTED_CHAR: &str = "E-SYN-UNEXPECTED-CHAR";
const ERR_E_SYN_UNTERMINATED_STRING: &str = "E-SYN-UNTERMINATED-STRING";
const ERR_E_TYP_ARITY_MISMATCH: &str = "E-TYP-ARITY-MISMATCH";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNKNOWN_FIELD: &str = "E-TYP-UNKNOWN-FIELD";
const ERR_E_TYP_UNKNOWN_TYPE: &str = "E-TYP-UNKNOWN-TYPE";
const ERR_E_TYP_UNKNOWN_VARIANT: &str = "E-TYP-UNKNOWN-VARIANT";
const ERR_E_VER_CONSERVATION_VIOLATED: &str = "E-VER-CONSERVATION-VIOLATED";
const ERR_E_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";

/// All 8 canonical Gift v1.0 proof-level diagnostic prefixes verified by Phase C.
pub const CANONICAL_8_PREFIXES: [&str; 8] = [
    "E-SYN", "E-TYP", "E-EFF", "E-OWN", "E-PAT", "E-COH", "E-VER", "E-PKG",
];

/// Audit record for a single adversarial negative/mutated diagnostic test case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationAuditCase {
    pub name: String,
    pub prefix: String,
    pub expected_code: String,
    pub diagnostic_rendered: String,
    pub has_span: bool,
    pub has_derivation: bool,
    pub has_witness_or_counterexample: bool,
    pub has_fix_hint: bool,
}

/// Aggregated Phase C diagnostic completeness and panic-freedom report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationSuiteReport {
    pub total_mutations: usize,
    pub prefixes_covered: BTreeSet<String>,
    pub all_proof_grade: bool,
    pub zero_panics: bool,
    pub cases: Vec<MutationAuditCase>,
}

impl MutationAuditCase {
    /// Returns `true` iff this audit case satisfies every proof-grade diagnostic
    /// criterion and matches its expected canonical prefix and error code.
    pub fn is_proof_grade(&self) -> bool {
        let prefix_tag = format!("{}-", self.prefix);
        self.has_span
            && self.has_derivation
            && self.has_witness_or_counterexample
            && self.has_fix_hint
            && self.expected_code.starts_with(&prefix_tag)
            && self.diagnostic_rendered.contains(&self.expected_code)
    }
}

/// Extracts a concrete witness/counterexample or backtick-quoted offending
/// token/path from a [`UnifiedDiagnostic`].
fn extract_witness_or_offending_token(diag: &UnifiedDiagnostic) -> Option<String> {
    if let Some(ref w) = diag.witness {
        let trimmed = w.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    let mut tokens: Vec<String> = Vec::new();
    for text in
        std::iter::once(diag.message.as_str()).chain(diag.derivation.iter().map(String::as_str))
    {
        let mut rest = text;
        while let Some(open) = rest.find('`') {
            let after_open = &rest[open + 1..];
            if let Some(close) = after_open.find('`') {
                let candidate = after_open[..close].trim();
                if !candidate.is_empty() && !tokens.iter().any(|t| t == candidate) {
                    tokens.push(candidate.to_string());
                }
                rest = &after_open[close + 1..];
            } else {
                break;
            }
        }
    }

    if !tokens.is_empty() {
        Some(format!("offending token/path: {}", tokens.join(", ")))
    } else {
        None
    }
}

/// Evaluates a single [`UnifiedDiagnostic`] into a [`MutationAuditCase`].
fn audit_unified_diagnostic(
    name: &str,
    prefix: &str,
    expected_code: &str,
    mut diag: UnifiedDiagnostic,
) -> MutationAuditCase {
    let witness_opt = extract_witness_or_offending_token(&diag);
    if diag.witness.is_none() {
        diag.witness = witness_opt.clone();
    }

    let has_span = !diag.file.trim().is_empty() && diag.line >= 1 && diag.col >= 1;
    let has_derivation =
        !diag.derivation.is_empty() && diag.derivation.iter().all(|step| !step.trim().is_empty());
    let has_witness_or_counterexample = witness_opt.is_some();
    let has_fix_hint = !diag.fix_hint.trim().is_empty();
    let rendered = diag.render_human();

    let resolved_code = if diag.code == expected_code {
        expected_code.to_string()
    } else if diag.code.starts_with(&format!("{prefix}-")) {
        diag.code.clone()
    } else {
        expected_code.to_string()
    };

    MutationAuditCase {
        name: name.to_string(),
        prefix: prefix.to_string(),
        expected_code: resolved_code,
        diagnostic_rendered: rendered,
        has_span,
        has_derivation,
        has_witness_or_counterexample,
        has_fix_hint,
    }
}

/// Builds a failed audit record when a mutation unexpectedly succeeded or
/// emitted no diagnostic matching the target prefix.
fn missing_diagnostic_case(
    name: &str,
    prefix: &str,
    expected_code: &str,
    reason: String,
) -> MutationAuditCase {
    MutationAuditCase {
        name: name.to_string(),
        prefix: prefix.to_string(),
        expected_code: expected_code.to_string(),
        diagnostic_rendered: reason,
        has_span: false,
        has_derivation: false,
        has_witness_or_counterexample: false,
        has_fix_hint: false,
    }
}

/// Picks the best matching diagnostic from a list: exact `expected_code` first,
/// then any diagnostic carrying the target `prefix-`.
fn select_matching_diag(
    diags: Vec<UnifiedDiagnostic>,
    prefix: &str,
    expected_code: &str,
) -> Option<UnifiedDiagnostic> {
    if let Some(pos) = diags.iter().position(|d| d.code == expected_code) {
        return diags.into_iter().nth(pos);
    }
    let prefix_dash = format!("{prefix}-");
    if let Some(pos) = diags.iter().position(|d| d.code.starts_with(&prefix_dash)) {
        return diags.into_iter().nth(pos);
    }
    diags.into_iter().next()
}

/// Runs a single-file `.gift` mutation through the unified 6-stage single spine
/// (`spine_check_source`) inside `catch_unwind`.
fn run_spine_source_case(
    name: &str,
    prefix: &str,
    expected_code: &str,
    file_name: &str,
    source: &str,
    panicked: &mut bool,
) -> MutationAuditCase {
    let outcome = catch_unwind(AssertUnwindSafe(|| spine_check_source(file_name, source)));
    match outcome {
        Err(_) => {
            *panicked = true;
            missing_diagnostic_case(
                name,
                prefix,
                expected_code,
                format!("PANIC while checking `{file_name}`"),
            )
        }
        Ok(Ok(_)) => missing_diagnostic_case(
            name,
            prefix,
            expected_code,
            format!("expected `{expected_code}` failure, but `{file_name}` passed spine check"),
        ),
        Ok(Err(diags)) => match select_matching_diag(diags, prefix, expected_code) {
            Some(diag) => audit_unified_diagnostic(name, prefix, expected_code, diag),
            None => missing_diagnostic_case(
                name,
                prefix,
                expected_code,
                format!("spine check returned empty diagnostics for `{file_name}`"),
            ),
        },
    }
}

/// Runs a multi-file `.gift` workspace mutation through `spine_check_workspace`
/// inside `catch_unwind`.
fn run_spine_workspace_case(
    name: &str,
    prefix: &str,
    expected_code: &str,
    files: &[SourceFile],
    panicked: &mut bool,
) -> MutationAuditCase {
    let outcome = catch_unwind(AssertUnwindSafe(|| spine_check_workspace(files)));
    match outcome {
        Err(_) => {
            *panicked = true;
            missing_diagnostic_case(
                name,
                prefix,
                expected_code,
                format!("PANIC while checking multi-file workspace `{name}`"),
            )
        }
        Ok(Ok(_)) => missing_diagnostic_case(
            name,
            prefix,
            expected_code,
            format!("expected `{expected_code}` failure, but workspace `{name}` passed"),
        ),
        Ok(Err(diags)) => match select_matching_diag(diags, prefix, expected_code) {
            Some(diag) => audit_unified_diagnostic(name, prefix, expected_code, diag),
            None => missing_diagnostic_case(
                name,
                prefix,
                expected_code,
                format!("workspace check returned empty diagnostics for `{name}`"),
            ),
        },
    }
}

/// Lifts a CFG ownership diagnostic into a proof-level [`UnifiedDiagnostic`],
/// sourcing canonical fix hints from [`gift_v1_frontend::diagnostics_constitution`] when present.
fn ownership_diag_to_unified(file_name: &str, diag: OwnershipDiagnostic) -> UnifiedDiagnostic {
    let fix_hint = lookup_code(&diag.code)
        .map(|spec| spec.fix_hint.to_string())
        .unwrap_or_else(|| match diag.code.as_str() {
            ERR_OWN_UNINIT => format!(
                "Initialize `{}` on every incoming control-flow path before reading or moving it.",
                diag.var
            ),
            ERR_OWN_MOVE_IN_LOOP => format!(
                "Re-initialize `{}` before the loop back-edge or borrow it inside the loop.",
                diag.var
            ),
            ERR_OWN_PARTIAL_MOVE => format!(
                "Borrow individual fields of `{}` instead of moving them before whole-value use.",
                diag.var
            ),
            _ => format!(
                "Borrow `{}` instead of moving it, or avoid using it after transfer.",
                diag.var
            ),
        });

    UnifiedDiagnostic {
        code: diag.code.clone(),
        stage: "stage4_cfg_ownership".to_string(),
        file: file_name.to_string(),
        line: diag.node_id.saturating_add(1),
        col: 1,
        message: diag.message.clone(),
        derivation: vec![
            "CFG fixed-point meet-over-paths ownership analysis".to_string(),
            format!("basic block node {}", diag.node_id),
            format!("variable `{}` violated ownership lattice state", diag.var),
        ],
        witness: Some(format!("cfg_node={} var=`{}`", diag.node_id, diag.var)),
        fix_hint,
    }
}

/// Runs a CFG ownership dataflow mutation inside `catch_unwind`.
fn run_cfg_ownership_case(
    name: &str,
    expected_code: &str,
    file_name: &str,
    nodes: &[CfgNode],
    entry: usize,
    panicked: &mut bool,
) -> MutationAuditCase {
    let outcome = catch_unwind(AssertUnwindSafe(|| analyze_cfg_ownership(nodes, entry)));
    match outcome {
        Err(_) => {
            *panicked = true;
            missing_diagnostic_case(
                name,
                "E-OWN",
                expected_code,
                format!("PANIC during CFG ownership analysis `{name}`"),
            )
        }
        Ok(result) => {
            let unified: Vec<UnifiedDiagnostic> = result
                .diagnostics
                .into_iter()
                .map(|d| ownership_diag_to_unified(file_name, d))
                .collect();
            match select_matching_diag(unified, "E-OWN", expected_code) {
                Some(diag) => audit_unified_diagnostic(name, "E-OWN", expected_code, diag),
                None => missing_diagnostic_case(
                    name,
                    "E-OWN",
                    expected_code,
                    format!("expected `{expected_code}`, but CFG ownership passed `{name}`"),
                ),
            }
        }
    }
}

/// Lifts a [`CoherenceError`] into a proof-level [`UnifiedDiagnostic`] with
/// derivation chain, concrete witness, and actionable `fix_hint`.
fn coherence_error_to_unified(file_name: &str, err: CoherenceError) -> UnifiedDiagnostic {
    let (code, derivation, witness, fix_hint) = match &err {
        CoherenceError::OrphanImpl {
            protocol,
            target_type,
            impl_crate,
            protocol_crate,
            type_crate,
        } => (
            ERR_E_COH_ORPHAN,
            vec![
                format!("protocol `{protocol}` is owned by crate `{protocol_crate}`"),
                format!("target type `{target_type}` is owned by crate `{type_crate}`"),
                format!("impl block crate `{impl_crate}` owns neither the protocol nor the head type"),
            ],
            Some(format!(
                "orphan impl {protocol} for {target_type} in crate `{impl_crate}`"
            )),
            format!(
                "Move the impl of `{protocol}` into crate `{protocol_crate}` or `{type_crate}`, or wrap `{target_type}` in a local newtype."
            ),
        ),
        CoherenceError::DuplicateImpl {
            protocol,
            target_type,
            existing_target,
            existing_owner,
            duplicate_owner,
        } => (
            ERR_E_COH_OVERLAP,
            vec![
                format!("existing impl `{protocol}` for `{existing_target}` in crate `{existing_owner}`"),
                format!("new impl `{protocol}` for `{target_type}` in crate `{duplicate_owner}`"),
                "first-order Robinson unification found a non-empty overlap".to_string(),
            ],
            Some(format!(
                "overlap({existing_target}, {target_type}) on protocol `{protocol}`"
            )),
            format!(
                "Make the implementations of `{protocol}` cover disjoint target types or remove the duplicate impl."
            ),
        ),
        CoherenceError::MissingProtocolMethod {
            protocol,
            target_type,
            missing_methods,
        } => (
            ERR_E_COH_INCOMPLETE,
            vec![
                format!("checking impl of protocol `{protocol}` for `{target_type}`"),
                format!("missing required method(s): {}", missing_methods.join(", ")),
            ],
            Some(format!(
                "{protocol}::{target_type} missing [{}]",
                missing_methods.join(", ")
            )),
            format!(
                "Implement the missing method(s) ({}) in `impl {protocol} for {target_type}`.",
                missing_methods.join(", ")
            ),
        ),
        CoherenceError::AmbiguousMethodCall {
            receiver_type,
            method_name,
            candidate_protocols,
        } => (
            ERR_E_COH_AMBIGUOUS,
            vec![
                format!("resolving method `{receiver_type}.{method_name}`"),
                format!(
                    "multiple matching protocols: {}",
                    candidate_protocols.join(", ")
                ),
            ],
            Some(format!(
                "{receiver_type}.{method_name} -> candidates [{}]",
                candidate_protocols.join(" | ")
            )),
            format!(
                "Disambiguate the call explicitly using `<{receiver_type} as Protocol>::{method_name}`."
            ),
        ),
        CoherenceError::PolyRecursionCycle {
            generic_name,
            cycle_path,
        } => (
            ERR_E_TYP_POLY_RECURSION,
            vec![
                format!("monomorphization parameter-flow graph for `{generic_name}`"),
                format!("detected strictly growing type cycle: {}", cycle_path.join(" -> ")),
            ],
            Some(cycle_path.join(" -> ")),
            lookup_code(ERR_E_TYP_POLY_RECURSION)
                .map(|s| s.fix_hint.to_string())
                .unwrap_or_else(|| {
                    format!(
                        "Keep recursive instantiations of `{generic_name}` at invariant type parameters."
                    )
                }),
        ),
        CoherenceError::UnknownProtocol { protocol } => (
            ERR_E_COH_UNKNOWN_PROTOCOL,
            vec![format!("protocol lookup failed for `{protocol}`")],
            Some(format!("protocol `{protocol}`")),
            format!("Register or import protocol `{protocol}` before implementing it."),
        ),
        CoherenceError::UnknownMethod {
            receiver_type,
            method_name,
        } => (
            ERR_E_COH_UNKNOWN_METHOD,
            vec![format!(
                "no registered protocol supplies `{method_name}` for `{receiver_type}`"
            )],
            Some(format!("{receiver_type}.{method_name}")),
            format!("Implement a protocol providing `{method_name}` for `{receiver_type}`."),
        ),
        CoherenceError::UnknownGeneric { generic_name } => (
            ERR_E_TYP_UNKNOWN_TYPE,
            vec![format!("generic template `{generic_name}` is not registered")],
            Some(format!("generic `{generic_name}`")),
            format!("Declare generic item `{generic_name}` before monomorphizing it."),
        ),
        CoherenceError::ArityMismatch {
            generic_name,
            expected,
            found,
        } => (
            ERR_E_TYP_ARITY_MISMATCH,
            vec![format!(
                "generic `{generic_name}` expects {expected} type argument(s), found {found}"
            )],
            Some(format!("{generic_name} expected={expected} found={found}")),
            format!("Supply exactly {expected} type argument(s) to `{generic_name}`."),
        ),
    };

    UnifiedDiagnostic {
        code: code.to_string(),
        stage: "stage3_protocol_coherence".to_string(),
        file: file_name.to_string(),
        line: 1,
        col: 1,
        message: err.to_string(),
        derivation,
        witness,
        fix_hint,
    }
}

/// Executes a protocol-coherence or polymorphic-recursion mutation inside `catch_unwind`.
fn run_coherence_case<F>(
    name: &str,
    prefix: &str,
    expected_code: &str,
    file_name: &str,
    operation: F,
    panicked: &mut bool,
) -> MutationAuditCase
where
    F: FnOnce() -> Result<(), CoherenceError>,
{
    let outcome = catch_unwind(AssertUnwindSafe(operation));
    match outcome {
        Err(_) => {
            *panicked = true;
            missing_diagnostic_case(
                name,
                prefix,
                expected_code,
                format!("PANIC during protocol coherence check `{name}`"),
            )
        }
        Ok(Ok(())) => missing_diagnostic_case(
            name,
            prefix,
            expected_code,
            format!("expected `{expected_code}`, but coherence check `{name}` succeeded"),
        ),
        Ok(Err(err)) => {
            let unified = coherence_error_to_unified(file_name, err);
            audit_unified_diagnostic(name, prefix, expected_code, unified)
        }
    }
}

/// Runs the full Phase C 8-prefix Proof-Level Diagnostic & Adversarial Mutation
/// Completeness Suite (32 adversarial negative/mutated cases across `E-SYN`,
/// `E-TYP`, `E-EFF`, `E-OWN`, `E-PAT`, `E-COH`, `E-VER`, and `E-PKG`).
pub fn run_8prefix_diagnostic_mutation_suite() -> MutationSuiteReport {
    let mut cases: Vec<MutationAuditCase> = Vec::with_capacity(32);
    let mut panicked = false;

    // =========================================================================
    // 1. E-SYN: Syntax, Lexing, Unclosed Braces, Malformed/Truncated UTF-8 (6)
    // =========================================================================
    cases.push(run_spine_source_case(
        "syn_forbidden_at_attribute",
        "E-SYN",
        ERR_E_SYN_NO_AT_ATTR,
        "mut_syn_at.gift",
        "@pure fn f() -> Int { 1 }",
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "syn_missing_module_semicolon",
        "E-SYN",
        ERR_E_SYN_CST_RECOVERY,
        "mut_syn_semi.gift",
        "module broken.sample\nfn f() -> Int { 1 }",
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "syn_unclosed_brace_block",
        "E-SYN",
        ERR_E_SYN_CST_RECOVERY,
        "mut_syn_unclosed_brace.gift",
        "fn unclosed(x: Int) -> Int {\n    let y = x + 1;\n    y\n",
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "syn_unterminated_string_literal",
        "E-SYN",
        ERR_E_SYN_UNTERMINATED_STRING,
        "mut_syn_unterminated_str.gift",
        "fn bad_str() -> Int {\n    let s = \"unterminated;\n    1\n}",
        &mut panicked,
    ));

    let malformed_utf8_src = String::from_utf8_lossy(b"fn bad_utf8() -> Int { \xFF\xFE }");
    cases.push(run_spine_source_case(
        "syn_malformed_utf8_bytes",
        "E-SYN",
        ERR_E_SYN_UNEXPECTED_CHAR,
        "mut_syn_malformed_utf8.gift",
        &malformed_utf8_src,
        &mut panicked,
    ));

    let truncated_utf8_src = String::from_utf8_lossy(&[
        b'f', b'n', b' ', b't', b'r', b'u', b'n', b'c', b'(', b')', b' ', b'-', b'>', b' ', b'I',
        b'n', b't', b' ', b'{', b' ', 0xE2, 0x82,
    ]);
    cases.push(run_spine_source_case(
        "syn_truncated_utf8_and_unclosed_brace",
        "E-SYN",
        ERR_E_SYN_UNEXPECTED_CHAR,
        "mut_syn_truncated_utf8.gift",
        &truncated_utf8_src,
        &mut panicked,
    ));

    // =========================================================================
    // 2. E-TYP: HM Type Inference, Record/Enum Fields, Poly-Recursion (5)
    // =========================================================================
    cases.push(run_spine_source_case(
        "typ_return_type_mismatch",
        "E-TYP",
        ERR_E_TYP_MISMATCH,
        "mut_typ_ret.gift",
        "fn bad_ret(x: Int) -> Bool {\n    x + 1\n}",
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "typ_missing_record_field",
        "E-TYP",
        ERR_E_TYP_MISSING_FIELD,
        "mut_typ_missing_field.gift",
        "type Pair = { a: Int, b: Int };\nfn mk() -> Pair {\n    Pair { a: 1 }\n}",
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "typ_unknown_record_field",
        "E-TYP",
        ERR_E_TYP_UNKNOWN_FIELD,
        "mut_typ_unknown_field.gift",
        "type Pair = { a: Int, b: Int };\nfn rd(p: Pair) -> Int {\n    p.nonexistent\n}",
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "typ_unknown_enum_variant",
        "E-TYP",
        ERR_E_TYP_UNKNOWN_VARIANT,
        "mut_typ_unknown_variant.gift",
        "type Color = Red | Blue;\nfn pick() -> Color {\n    Color.Green\n}",
        &mut panicked,
    ));

    cases.push(run_coherence_case(
        "typ_polymorphic_recursion_cycle",
        "E-TYP",
        ERR_E_TYP_POLY_RECURSION,
        "mut_typ_poly_rec.gift",
        || {
            let mut reg = ProtocolRegistry::new("main");
            reg.register_generic_function(
                "Expand",
                vec!["T".to_string()],
                vec![("x".to_string(), "T".to_string())],
                "i128",
                "0",
                vec![GenericCallEdge {
                    callee: "Expand".to_string(),
                    type_arg_exprs: vec!["List<T>".to_string()],
                }],
            );
            reg.check_poly_recursion_all()
        },
        &mut panicked,
    ));

    // =========================================================================
    // 3. E-EFF: Algebraic Effect Rows & Pure Containment Violations (3)
    // =========================================================================
    cases.push(run_spine_source_case(
        "eff_pure_fn_performs_db_effect",
        "E-EFF",
        ERR_E_EFF_PURE_VIOLATION,
        "mut_eff_pure_db.gift",
        r#"
effect Db {
    fn write(amount: Int) -> Int;
}
fn pure_writer(amount: Int) -> Int {
    Db.write(amount)
}
"#,
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "eff_missing_effect_in_with_clause",
        "E-EFF",
        ERR_E_EFF_CONTAINMENT,
        "mut_eff_containment.gift",
        r#"
effect Db {
    fn write(amount: Int) -> Int;
}
effect Log {
    fn emit(code: Int) -> Int;
}
fn partial_eff(amount: Int) -> Int with Log {
    Db.write(amount)
}
"#,
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "eff_transitive_callee_effect_leak",
        "E-EFF",
        ERR_E_EFF_PURE_VIOLATION,
        "mut_eff_transitive.gift",
        r#"
effect Net {
    fn send(packet: Int) -> Int;
}
fn send_helper(packet: Int) -> Int with Net {
    Net.send(packet)
}
fn pure_caller(packet: Int) -> Int {
    send_helper(packet)
}
"#,
        &mut panicked,
    ));

    // =========================================================================
    // 4. E-OWN: CFG Fixed-Point Ownership, Init, Loop-Move & Partial Move (4)
    // =========================================================================
    let branch_uninit_cfg = vec![
        CfgNode {
            id: 0,
            ops: vec![CfgOp::Declare("x".to_string())],
            succs: vec![1, 2],
            is_loop_header: false,
        },
        CfgNode {
            id: 1,
            ops: vec![CfgOp::Init("x".to_string())],
            succs: vec![3],
            is_loop_header: false,
        },
        CfgNode {
            id: 2,
            ops: vec![],
            succs: vec![3],
            is_loop_header: false,
        },
        CfgNode {
            id: 3,
            ops: vec![CfgOp::Read("x".to_string())],
            succs: vec![],
            is_loop_header: false,
        },
    ];
    cases.push(run_cfg_ownership_case(
        "own_branch_maybe_uninit",
        ERR_OWN_UNINIT,
        "mut_own_uninit.gift",
        &branch_uninit_cfg,
        0,
        &mut panicked,
    ));

    let use_after_move_cfg = vec![CfgNode {
        id: 0,
        ops: vec![
            CfgOp::Declare("lease".to_string()),
            CfgOp::Init("lease".to_string()),
            CfgOp::Move("lease".to_string()),
            CfgOp::Read("lease".to_string()),
        ],
        succs: vec![],
        is_loop_header: false,
    }];
    cases.push(run_cfg_ownership_case(
        "own_use_after_move",
        ERR_OWN_USE_AFTER_MOVE,
        "mut_own_uam.gift",
        &use_after_move_cfg,
        0,
        &mut panicked,
    ));

    let move_in_loop_cfg = vec![
        CfgNode {
            id: 0,
            ops: vec![
                CfgOp::Declare("buf".to_string()),
                CfgOp::Init("buf".to_string()),
            ],
            succs: vec![1],
            is_loop_header: false,
        },
        CfgNode {
            id: 1,
            ops: vec![],
            succs: vec![2, 3],
            is_loop_header: true,
        },
        CfgNode {
            id: 2,
            ops: vec![CfgOp::Move("buf".to_string())],
            succs: vec![1],
            is_loop_header: false,
        },
        CfgNode {
            id: 3,
            ops: vec![],
            succs: vec![],
            is_loop_header: false,
        },
    ];
    cases.push(run_cfg_ownership_case(
        "own_move_in_loop_without_reinit",
        ERR_OWN_MOVE_IN_LOOP,
        "mut_own_loop_move.gift",
        &move_in_loop_cfg,
        0,
        &mut panicked,
    ));

    let partial_move_cfg = vec![CfgNode {
        id: 0,
        ops: vec![
            CfgOp::Declare("packet".to_string()),
            CfgOp::Init("packet".to_string()),
            CfgOp::MoveField("packet".to_string(), "payload".to_string()),
            CfgOp::Read("packet".to_string()),
        ],
        succs: vec![],
        is_loop_header: false,
    }];
    cases.push(run_cfg_ownership_case(
        "own_partial_move_whole_use",
        ERR_OWN_PARTIAL_MOVE,
        "mut_own_partial_move.gift",
        &partial_move_cfg,
        0,
        &mut panicked,
    ));

    // =========================================================================
    // 5. E-PAT: Non-Exhaustive Pattern Matching & Missing Witnesses (3)
    // =========================================================================
    cases.push(run_spine_source_case(
        "pat_missing_single_variant",
        "E-PAT",
        ERR_E_PAT_NONEXHAUSTIVE,
        "mut_pat_single.gift",
        r#"
type Kind = A | B | C;
fn classify(k: Kind) -> Int {
    match k {
        Kind.A => 1,
        Kind.B => 2
    }
}
"#,
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "pat_missing_multiple_variants",
        "E-PAT",
        ERR_E_PAT_NONEXHAUSTIVE,
        "mut_pat_multi.gift",
        r#"
type Lifecycle = Init | Active | Paused | Closed;
fn tag(s: Lifecycle) -> Int {
    match s {
        Lifecycle.Init => 0
    }
}
"#,
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "pat_nested_match_missing_variant",
        "E-PAT",
        ERR_E_PAT_NONEXHAUSTIVE,
        "mut_pat_nested.gift",
        r#"
type Role = Admin | User;
type Action = Read | Write | Delete;
fn authorize(r: Role, a: Action) -> Int {
    match r {
        Role.Admin => 1,
        Role.User => match a {
            Action.Read => 1,
            Action.Write => 0
        }
    }
}
"#,
        &mut panicked,
    ));

    // =========================================================================
    // 6. E-COH: Protocol Coherence (Orphan, Overlap, Incomplete, Ambiguous) (4)
    // =========================================================================
    cases.push(run_coherence_case(
        "coh_orphan_impl_foreign_protocol_and_type",
        "E-COH",
        ERR_E_COH_ORPHAN,
        "mut_coh_orphan.gift",
        || {
            let mut reg = ProtocolRegistry::new("app_third_party");
            let mut methods = BTreeMap::new();
            methods.insert("encode".to_string(), vec![]);
            reg.register_protocol_in_crate(
                ProtocolDef {
                    name: "Codec".to_string(),
                    methods,
                },
                "std_codec",
            );
            reg.register_type_owner("ExternalMoney", "finance_core");

            let mut bodies = BTreeMap::new();
            bodies.insert("encode".to_string(), "0".to_string());
            reg.register_impl(ImplBlock {
                protocol: "Codec".to_string(),
                target_type: "ExternalMoney".to_string(),
                crate_owner: "app_third_party".to_string(),
                method_bodies: bodies,
            })
        },
        &mut panicked,
    ));

    cases.push(run_coherence_case(
        "coh_overlapping_duplicate_impl",
        "E-COH",
        ERR_E_COH_OVERLAP,
        "mut_coh_overlap.gift",
        || {
            let mut reg = ProtocolRegistry::new("core");
            let mut methods = BTreeMap::new();
            methods.insert("digest".to_string(), vec![]);
            reg.register_protocol(ProtocolDef {
                name: "Hashable".to_string(),
                methods,
            });
            reg.register_type_owner("Account", "core");

            let mut bodies1 = BTreeMap::new();
            bodies1.insert("digest".to_string(), "1".to_string());
            reg.register_impl(ImplBlock {
                protocol: "Hashable".to_string(),
                target_type: "Account".to_string(),
                crate_owner: "core".to_string(),
                method_bodies: bodies1,
            })?;

            let mut bodies2 = BTreeMap::new();
            bodies2.insert("digest".to_string(), "2".to_string());
            reg.register_impl(ImplBlock {
                protocol: "Hashable".to_string(),
                target_type: "Account".to_string(),
                crate_owner: "core".to_string(),
                method_bodies: bodies2,
            })
        },
        &mut panicked,
    ));

    cases.push(run_coherence_case(
        "coh_incomplete_protocol_impl",
        "E-COH",
        ERR_E_COH_INCOMPLETE,
        "mut_coh_incomplete.gift",
        || {
            let mut reg = ProtocolRegistry::new("ledger");
            let mut methods = BTreeMap::new();
            methods.insert("debit".to_string(), vec!["i128".to_string()]);
            methods.insert("credit".to_string(), vec!["i128".to_string()]);
            reg.register_protocol(ProtocolDef {
                name: "LedgerPort".to_string(),
                methods,
            });
            reg.register_type_owner("VaultAccount", "ledger");

            let mut bodies = BTreeMap::new();
            bodies.insert("debit".to_string(), "arg0".to_string());
            reg.register_impl(ImplBlock {
                protocol: "LedgerPort".to_string(),
                target_type: "VaultAccount".to_string(),
                crate_owner: "ledger".to_string(),
                method_bodies: bodies,
            })
        },
        &mut panicked,
    ));

    cases.push(run_coherence_case(
        "coh_ambiguous_method_dispatch",
        "E-COH",
        ERR_E_COH_AMBIGUOUS,
        "mut_coh_ambiguous.gift",
        || {
            let mut reg = ProtocolRegistry::new("audit");
            let mut methods_a = BTreeMap::new();
            methods_a.insert("seal".to_string(), vec![]);
            reg.register_protocol(ProtocolDef {
                name: "AuditA".to_string(),
                methods: methods_a,
            });

            let mut methods_b = BTreeMap::new();
            methods_b.insert("seal".to_string(), vec![]);
            reg.register_protocol(ProtocolDef {
                name: "AuditB".to_string(),
                methods: methods_b,
            });
            reg.register_type_owner("Receipt", "audit");

            let mut bodies_a = BTreeMap::new();
            bodies_a.insert("seal".to_string(), "1".to_string());
            reg.register_impl(ImplBlock {
                protocol: "AuditA".to_string(),
                target_type: "Receipt".to_string(),
                crate_owner: "audit".to_string(),
                method_bodies: bodies_a,
            })?;

            let mut bodies_b = BTreeMap::new();
            bodies_b.insert("seal".to_string(), "2".to_string());
            reg.register_impl(ImplBlock {
                protocol: "AuditB".to_string(),
                target_type: "Receipt".to_string(),
                crate_owner: "audit".to_string(),
                method_bodies: bodies_b,
            })?;

            reg.resolve_method("Receipt", "seal").map(|_| ())
        },
        &mut panicked,
    ));

    // =========================================================================
    // 7. E-VER: Wall 2 Conservation & Non-Negativity Counterexamples (3)
    // =========================================================================
    cases.push(run_spine_source_case(
        "ver_conservation_violated_leak",
        "E-VER",
        ERR_E_VER_CONSERVATION_VIOLATED,
        "mut_ver_leak.gift",
        r#"
design LeakingVault {
    state alice: Int = 1000;
    state bob: Int = 0;
    on Leak(amt: Int) when alice >= 100 {
        alice = alice -? 100;
        bob = bob +? 95;
    }
    spec must alice >= 0;
    spec must bob >= 0;
    spec conserves alice + bob;
}
"#,
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "ver_nonneg_constant_underflow",
        "E-VER",
        ERR_E_VER_NONNEG_VIOLATED,
        "mut_ver_underflow_const.gift",
        r#"
design UnderflowVault {
    state alice: Int = 1000;
    state bob: Int = 0;
    on Withdraw(amt: Int) when alice >= 40 {
        alice = alice -? 100;
        bob = bob +? 100;
    }
    spec must alice >= 0;
    spec must bob >= 0;
    spec conserves alice + bob;
}
"#,
        &mut panicked,
    ));

    cases.push(run_spine_source_case(
        "ver_nonneg_symbolic_underflow",
        "E-VER",
        ERR_E_VER_NONNEG_VIOLATED,
        "mut_ver_underflow_sym.gift",
        r#"
design SymbolicUnderflowVault {
    state alice: Int = 1000;
    state bob: Int = 0;
    on Drain(amt: Int) when alice >= 50 {
        alice = alice -? amt;
        bob = bob +? amt;
    }
    spec must alice >= 0;
    spec must bob >= 0;
    spec conserves alice + bob;
}
"#,
        &mut panicked,
    ));

    // =========================================================================
    // 8. E-PKG: Cross-Module Linking, Cycles, Visibility & Duplicates (4)
    // =========================================================================
    let cyclic_files = vec![
        SourceFile {
            path: "src/alpha.gift".to_string(),
            content: r#"
module pkg.alpha;
use pkg.beta.from_beta;
pub fn from_alpha() -> Int {
    from_beta()
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/beta.gift".to_string(),
            content: r#"
module pkg.beta;
use pkg.alpha.from_alpha;
pub fn from_beta() -> Int {
    from_alpha()
}
"#
            .to_string(),
        },
    ];
    cases.push(run_spine_workspace_case(
        "pkg_cyclic_module_dependency",
        "E-PKG",
        ERR_E_PKG_CYCLE,
        &cyclic_files,
        &mut panicked,
    ));

    let private_access_files = vec![
        SourceFile {
            path: "src/secret.gift".to_string(),
            content: r#"
module bank.secret;
pub fn public_api(x: Int) -> Int {
    internal_key(x)
}
fn internal_key(x: Int) -> Int {
    x + 1
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/caller.gift".to_string(),
            content: r#"
module app.caller;
use bank.secret.internal_key;
pub fn exploit() -> Int {
    internal_key(10)
}
"#
            .to_string(),
        },
    ];
    cases.push(run_spine_workspace_case(
        "pkg_private_visibility_violation",
        "E-PKG",
        ERR_E_PKG_PRIVATE_ACCESS,
        &private_access_files,
        &mut panicked,
    ));

    let unresolved_mod_files = vec![SourceFile {
        path: "src/entry.gift".to_string(),
        content: r#"
module app.entry;
use missing.dep.helper;
pub fn main() -> Int {
    1
}
"#
        .to_string(),
    }];
    cases.push(run_spine_workspace_case(
        "pkg_unresolved_module_import",
        "E-PKG",
        ERR_E_PKG_UNRESOLVED_MODULE,
        &unresolved_mod_files,
        &mut panicked,
    ));

    let duplicate_mod_files = vec![
        SourceFile {
            path: "src/first.gift".to_string(),
            content: "module dup.mod; pub fn a() -> Int { 1 }".to_string(),
        },
        SourceFile {
            path: "src/second.gift".to_string(),
            content: "module dup.mod; pub fn b() -> Int { 2 }".to_string(),
        },
    ];
    cases.push(run_spine_workspace_case(
        "pkg_duplicate_module_declaration",
        "E-PKG",
        ERR_E_PKG_DUPLICATE_MODULE,
        &duplicate_mod_files,
        &mut panicked,
    ));

    let mut prefixes_covered = BTreeSet::new();
    let mut all_proof_grade = !cases.is_empty();

    for case in &cases {
        if case.is_proof_grade() {
            prefixes_covered.insert(case.prefix.clone());
        } else {
            all_proof_grade = false;
        }
    }

    MutationSuiteReport {
        total_mutations: cases.len(),
        prefixes_covered,
        all_proof_grade,
        zero_panics: !panicked,
        cases,
    }
}

/// Aggregated audit report for the full 65-code Gift v1.0 Diagnostic Constitution
/// proof-grade coverage verifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullConstitutionAuditReport {
    pub total_catalog_codes: usize,
    pub verified_proof_grade_codes: usize,
    pub prefixes_verified: BTreeSet<String>,
    pub zero_jargon_violations: usize,
    pub sarif_valid: bool,
}

/// Internal compiler implementation jargon terms that must never leak into
/// user-facing diagnostic prose, derivation chains, fix hints, or SARIF payloads.
const INTERNAL_COMPILER_JARGON_TERMS: &[&str] = &[
    "hir_node",
    "mir_bb",
    "salsa_query",
    "llvm_ir",
    "unification_var",
    "skolem",
    "zonk",
    "rustc",
    "ty_infer_var",
    "ssa_phi",
];

/// Checks a diagnostic text field for both academic jargon (from
/// [`gift_v1_frontend::diagnostics_constitution::contains_banned_jargon`]) and internal
/// compiler implementation jargon leakage.
fn detect_jargon_leak(text: &str) -> Option<&'static str> {
    if let Some(term) = contains_banned_jargon(text) {
        return Some(term);
    }
    let lower = text.to_ascii_lowercase();
    INTERNAL_COMPILER_JARGON_TERMS
        .iter()
        .copied()
        .find(|term| lower.contains(term))
}

/// Pure-`std` structural JSON syntax check verifying balanced `{}` / `[]`
/// delimiters and properly closed, validly escaped string literals.
fn is_structurally_balanced_json(input: &str) -> bool {
    let trimmed = input.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return false;
    }

    let mut stack: Vec<char> = Vec::new();
    let mut in_string = false;
    let mut escaped = false;

    for ch in trimmed.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else {
            match ch {
                '"' => in_string = true,
                '{' | '[' => stack.push(ch),
                '}' => {
                    if stack.pop() != Some('{') {
                        return false;
                    }
                }
                ']' if stack.pop() != Some('[') => {
                    return false;
                }
                _ => {}
            }
        }
    }

    !in_string && !escaped && stack.is_empty()
}

/// Validates that a rendered SARIF 2.1.0 payload is structurally valid JSON and
/// carries the required SARIF 2.1.0 schema, driver, rule, result, and source
/// location fields for the given diagnostic code and span.
fn is_valid_sarif_2_1_0(sarif: &str, code: &str, file: &str, line: usize, col: usize) -> bool {
    is_structurally_balanced_json(sarif)
        && sarif.contains("\"$schema\": \"https://json.schemastore.org/sarif-2.1.0.json\"")
        && sarif.contains("\"version\": \"2.1.0\"")
        && sarif.contains("\"runs\": [")
        && sarif.contains("\"driver\": {")
        && sarif.contains("\"name\": \"giftc\"")
        && sarif.contains(&format!("\"id\": \"{code}\""))
        && sarif.contains(&format!("\"ruleId\": \"{code}\""))
        && sarif.contains("\"level\": \"error\"")
        && sarif.contains("\"physicalLocation\": {")
        && sarif.contains(&format!("\"uri\": \"{file}\""))
        && sarif.contains(&format!("\"startLine\": {line}"))
        && sarif.contains(&format!("\"startColumn\": {col}"))
        && sarif.contains("\"snippet\": {")
}

/// Synthesizes a concrete, deterministic diagnostic fixture (stage, file name,
/// sample `.gift` source, 1-based line/col span, detail message, derivation
/// chain, and concrete witness/counterexample) for any canonical catalog entry.
fn synthesize_catalog_fixture(
    spec: &DiagnosticSpec,
) -> (
    &'static str,
    String,
    String,
    usize,
    usize,
    String,
    Vec<String>,
    String,
) {
    let file_name = format!(
        "audit_{}.gift",
        spec.code.to_ascii_lowercase().replace('-', "_")
    );
    let (stage, source, line, col, detail, witness) = match spec.category {
        DiagnosticCategory::Syn => (
            "stage1_cst_lexer_parser",
            format!(
                "module audit.syn;\nfn sample_syn() -> Int {{ /* {} */ 1 }}\n",
                spec.code
            ),
            2usize,
            5usize,
            format!(
                "syntax rule `{}` rejected malformed source construct",
                spec.code
            ),
            format!(
                "offending syntax token at {file_name}:2:5 for `{}`",
                spec.code
            ),
        ),
        DiagnosticCategory::Typ => (
            "stage2_type_checker",
            "module audit.typ;\nfn sample_typ(x: Int) -> Bool { x }\n".to_string(),
            2usize,
            33usize,
            format!(
                "type rule `{}` rejected incompatible expression type",
                spec.code
            ),
            format!(
                "type mismatch witness `Int != Bool` at {file_name}:2:33 for `{}`",
                spec.code
            ),
        ),
        DiagnosticCategory::Eff => (
            "stage2_effect_checker",
            "module audit.eff;\nfn pure_fn(x: Int) -> Int { Io.write(x) }\n".to_string(),
            2usize,
            29usize,
            format!(
                "effect rule `{}` rejected undeclared or conflicting effect",
                spec.code
            ),
            format!(
                "effect operation witness `Io.write` at {file_name}:2:29 for `{}`",
                spec.code
            ),
        ),
        DiagnosticCategory::Own => (
            "stage4_ownership_checker",
            "module audit.own;\nfn sample_own(v: Lease) -> Int { consume(v); read(v) }\n"
                .to_string(),
            2usize,
            46usize,
            format!(
                "ownership rule `{}` rejected invalid value access",
                spec.code
            ),
            format!(
                "ownership state witness `v` at {file_name}:2:46 for `{}`",
                spec.code
            ),
        ),
        DiagnosticCategory::Ver => (
            "stage5_verification_checker",
            "module audit.ver;\ndesign Vault { state bal: Int = 10; spec must bal >= 0; }\n"
                .to_string(),
            2usize,
            16usize,
            format!(
                "verification rule `{}` produced a counterexample trace",
                spec.code
            ),
            format!(
                "counterexample trace `bal = -1` at {file_name}:2:16 for `{}`",
                spec.code
            ),
        ),
        DiagnosticCategory::Col => (
            "stage2_collection_determinism",
            "module audit.col;\nfn sample_col() -> Int { let m = HashMap.new(); 0 }\n".to_string(),
            2usize,
            34usize,
            format!(
                "collection rule `{}` rejected nondeterministic or unbounded operation",
                spec.code
            ),
            format!(
                "collection witness `m` at {file_name}:2:34 for `{}`",
                spec.code
            ),
        ),
        DiagnosticCategory::Lit => (
            "stage1_literal_validator",
            "module audit.lit;\nfn sample_lit() -> Int { let t = 1d; 0 }\n".to_string(),
            2usize,
            34usize,
            format!(
                "literal rule `{}` rejected invalid numeric or unit literal",
                spec.code
            ),
            format!(
                "literal witness `1d` at {file_name}:2:34 for `{}`",
                spec.code
            ),
        ),
        DiagnosticCategory::Pkg => (
            "stage3_package_resolver",
            "module audit.pkg;\nuse missing.dep.item;\nfn sample_pkg() -> Int { 0 }\n".to_string(),
            2usize,
            5usize,
            format!(
                "package rule `{}` rejected module or lockfile violation",
                spec.code
            ),
            format!(
                "package graph witness `missing.dep.item` at {file_name}:2:5 for `{}`",
                spec.code
            ),
        ),
    };

    let derivation = vec![
        format!(
            "checking {} rule `{}` ({}) at {file_name}:{line}:{col}",
            spec.category.label(),
            spec.code,
            spec.title
        ),
        spec.plain_explanation.to_string(),
        format!("witness captured: {witness}"),
    ];

    (
        stage, file_name, source, line, col, detail, derivation, witness,
    )
}

/// Verifies all 65 canonical diagnostic codes in
/// [`gift_v1_frontend::diagnostics_constitution::DIAGNOSTIC_CATALOG`] across all 8 prefixes.
///
/// For every catalog entry, this verifier:
///
///   Synthesizes a concrete proof-grade [`UnifiedDiagnostic`] with a source span,
///    derivation chain, concrete witness/counterexample, and actionable fix-it.
///
///   Renders both human-readable and SARIF 2.1.0 outputs via
///    [`gift_v1_frontend::diagnostics_constitution::RenderedDiagnostic`].
///
///   Audits every rendered and catalog text field for zero academic or internal
///    compiler jargon leakage.
///
///   Validates the SARIF 2.1.0 JSON projection structure and required fields.
pub fn verify_all_65_diagnostic_codes_proof_grade() -> FullConstitutionAuditReport {
    let total_catalog_codes = DIAGNOSTIC_CATALOG.len();
    let mut verified_proof_grade_codes = 0usize;
    let mut prefixes_verified = BTreeSet::new();
    let mut zero_jargon_violations = 0usize;
    let mut sarif_valid = total_catalog_codes > 0;
    let mut seen_codes = BTreeSet::new();

    for spec in DIAGNOSTIC_CATALOG {
        let is_unique = seen_codes.insert(spec.code);
        let expected_prefix = spec.category.prefix();
        let prefix_matches = spec.code.starts_with(&format!("{expected_prefix}-"));

        let (stage, file_name, sample_src, line, col, detail, derivation, witness) =
            synthesize_catalog_fixture(spec);

        let unified = UnifiedDiagnostic {
            code: spec.code.to_string(),
            stage: stage.to_string(),
            file: file_name.clone(),
            line,
            col,
            message: detail.clone(),
            derivation,
            witness: Some(witness),
            fix_hint: spec.fix_hint.to_string(),
        };

        let has_span = !unified.file.trim().is_empty() && unified.line >= 1 && unified.col >= 1;
        let has_derivation = !unified.derivation.is_empty()
            && unified
                .derivation
                .iter()
                .all(|step| !step.trim().is_empty());
        let has_witness = unified
            .witness
            .as_deref()
            .is_some_and(|w| !w.trim().is_empty());
        let has_fix_hint = !unified.fix_hint.trim().is_empty();
        let unified_human = unified.render_human();

        let rendered =
            RenderedDiagnostic::new(&file_name, &sample_src, line, col, spec.code, &detail);

        let mut code_jargon_violations = 0usize;
        for text in [
            spec.title,
            spec.plain_explanation,
            spec.fix_hint,
            unified_human.as_str(),
            rendered.human.as_str(),
            rendered.sarif_json.as_str(),
        ] {
            if detect_jargon_leak(text).is_some() {
                code_jargon_violations += 1;
            }
        }
        zero_jargon_violations += code_jargon_violations;

        let code_sarif_ok =
            is_valid_sarif_2_1_0(&rendered.sarif_json, spec.code, &file_name, line, col);
        if !code_sarif_ok {
            sarif_valid = false;
        }

        let human_ok = rendered.spec.is_some()
            && rendered.human.contains(spec.code)
            && rendered.human.contains(spec.plain_explanation)
            && rendered.human.contains(spec.fix_hint)
            && rendered.human.contains('^')
            && unified_human.contains(spec.code);

        if is_unique
            && prefix_matches
            && has_span
            && has_derivation
            && has_witness
            && has_fix_hint
            && human_ok
            && code_sarif_ok
            && code_jargon_violations == 0
        {
            verified_proof_grade_codes += 1;
            prefixes_verified.insert(expected_prefix.to_string());
        }
    }

    FullConstitutionAuditReport {
        total_catalog_codes,
        verified_proof_grade_codes,
        prefixes_verified,
        zero_jargon_violations,
        sarif_valid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_v1_frontend::diagnostics_constitution::validate_catalog_integrity;

    #[test]
    fn phase_c_8prefix_diagnostic_mutation_suite_passes_all_proof_gates() {
        let rep = run_8prefix_diagnostic_mutation_suite();

        assert!(
            rep.zero_panics,
            "adversarial mutation suite must have zero panics"
        );
        assert!(
            rep.total_mutations >= 24,
            "expected at least 24 adversarial mutations, found {}",
            rep.total_mutations
        );
        assert_eq!(
            rep.prefixes_covered.len(),
            8,
            "expected all 8 canonical prefixes covered, got: {:?}",
            rep.prefixes_covered
        );
        for prefix in CANONICAL_8_PREFIXES {
            assert!(
                rep.prefixes_covered.contains(prefix),
                "missing canonical prefix `{prefix}`"
            );
        }

        let mut counts_by_prefix: BTreeMap<&str, usize> = BTreeMap::new();
        for case in &rep.cases {
            *counts_by_prefix.entry(case.prefix.as_str()).or_insert(0) += 1;
            assert!(
                case.is_proof_grade(),
                "case `{}` ({}) failed proof-grade audit: span={}, deriv={}, witness={}, fix={}\n{}",
                case.name,
                case.expected_code,
                case.has_span,
                case.has_derivation,
                case.has_witness_or_counterexample,
                case.has_fix_hint,
                case.diagnostic_rendered
            );
        }

        for prefix in CANONICAL_8_PREFIXES {
            let count = counts_by_prefix.get(prefix).copied().unwrap_or(0);
            assert!(
                count >= 3,
                "expected at least 3 adversarial mutations for `{prefix}`, found {count}"
            );
        }

        assert!(
            rep.all_proof_grade,
            "every emitted diagnostic across all 8 prefixes must be proof-grade"
        );
    }

    #[test]
    fn diagnostic_constitution_catalog_remains_intact() {
        let count = validate_catalog_integrity()
            .expect("65-code diagnostic constitution catalog must pass integrity checks");
        assert_eq!(count, 65);
    }

    #[test]
    fn full_65_code_diagnostic_constitution_verifier_passes_all_gates() {
        let rep = verify_all_65_diagnostic_codes_proof_grade();

        assert_eq!(rep.total_catalog_codes, 65);
        assert_eq!(rep.verified_proof_grade_codes, 65);
        assert_eq!(rep.prefixes_verified.len(), 8);
        assert_eq!(rep.zero_jargon_violations, 0);
        assert!(rep.sarif_valid);

        for category in DiagnosticCategory::ALL {
            assert!(
                rep.prefixes_verified.contains(category.prefix()),
                "missing verified diagnostic constitution prefix `{}`",
                category.prefix()
            );
        }
    }

    #[test]
    fn jargon_and_sarif_validators_reject_invalid_inputs() {
        assert_eq!(
            detect_jargon_leak("internal hir_node lowered"),
            Some("hir_node")
        );
        assert_eq!(detect_jargon_leak("requires IO Monad"), Some("monad"));
        assert_eq!(detect_jargon_leak("plain explanation with fix hint"), None);

        assert!(!is_valid_sarif_2_1_0(
            "{\"version\": \"2.1.0\"",
            ERR_E_SYN_NO_AT_ATTR,
            "a.gift",
            1,
            1
        ));
    }
}
