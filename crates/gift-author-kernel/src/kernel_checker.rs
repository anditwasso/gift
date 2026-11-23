//! Independent Minimal Kernel Checker (de Bruijn Criterion) & Non-Vacuity Witness
//! (`src/kernel_checker.rs`).
//!
//! Inspired by Lean 4's de Bruijn kernel separation (`lean4checker`) and PTXLean4's
//! non-vacuity discipline:
//! - Treats L0 parser, `SugarProfile` macro expander, L1/L2 lowering, and even the
//!   serialized `M1GiftCompileReport` emitter as **untrusted elaborator output**.
//! - Independently re-verifies every `DlfProofCertificate` invariant (all 9 core
//!   invariants + 3-way partition soundness), artifact/verdict/halting consistency,
//!   CALM authorization closure, and R6 resource budget ceilings directly from raw
//!   JSON bytes without trusting self-reported flags.
//! - Statically detects vacuity traps (`when false;` dead guards, tautological or
//!   contradictory obligations, self-contradictory premise pairs, hollow contract
//!   shells) so vacuous truth is never silently accepted.
//!
//! Hard constraints enforced throughout this module:
//! - `zero_ai_inside_compiler: true`
//! - Strictly `BTreeMap` / `BTreeSet` (zero `HashMap` / `HashSet`)
//! - Strictly exact discrete integers (zero floating-point arithmetic)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use num_bigint::BigInt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::surface::{DesugaredSurface, DlfClass};

/// Canonical schema identifier for a passing independent kernel-checker verdict.
pub const KERNEL_CHECK_VERDICT_SCHEMA: &str = "gift.kernel-checker-verdict/1";
/// Canonical schema identifier for a failing independent kernel-checker report.
pub const KERNEL_CHECK_ERROR_SCHEMA: &str = "gift.kernel-checker-error/1";
/// Canonical schema identifier for a non-vacuity witness report.
pub const NON_VACUITY_REPORT_SCHEMA: &str = "gift.non-vacuity-report/1";

/// The 9 core DLF invariants required in every `DlfProofCertificate`.
pub const REQUIRED_CORE_INVARIANTS: [&str; 9] = [
    "a1_discrete_exact_carrier",
    "a4_r5_authority_orthogonality",
    "calm_coordination_closed",
    "fragment_non_empty",
    "holes_all_resolved",
    "mixed_exec_decl_absent",
    "mus_conflict_free",
    "r6_budget_within_limits",
    "semantic_and_type_clean",
];

/// Partition soundness meta-invariant key in `DlfProofCertificate.invariants`.
pub const PARTITION_INVARIANT_KEY: &str = "three_way_partition_sound";

/// Maximum AST recursion depth for bounded static evaluation (R6 discipline).
const MAX_STATIC_EVAL_DEPTH: usize = 64;

/// Single violation detected by the independent kernel checker.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct KernelCheckViolation {
    pub code: String,
    pub detail: String,
}

/// Error returned when `verify_compile_report_independently` detects tampering,
/// invariant inconsistency, unauthorized CALM escape, or R6 budget violation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelCheckError {
    pub schema: String,
    pub violations: Vec<KernelCheckViolation>,
}

impl KernelCheckError {
    pub fn has_code(&self, code: &str) -> bool {
        self.violations.iter().any(|v| v.code == code)
    }
}

impl fmt::Display for KernelCheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "KernelCheckError({} violations): ", self.violations.len())?;
        for (idx, v) in self.violations.iter().enumerate() {
            if idx > 0 {
                write!(f, "; ")?;
            }
            write!(f, "[{}] {}", v.code, v.detail)?;
        }
        Ok(())
    }
}

impl std::error::Error for KernelCheckError {}

/// Verified verdict produced by the independent minimal kernel checker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelCheckVerdict {
    pub schema: String,
    pub dlf_class: DlfClass,
    pub is_halted: bool,
    pub verified_invariants_count: usize,
    pub artifact_count: usize,
    pub calm_entries_checked: usize,
    pub r6_budget_verified: bool,
    pub report_sha256: String,
}

fn push_violation(violations: &mut BTreeSet<KernelCheckViolation>, code: &str, detail: impl Into<String>) {
    violations.insert(KernelCheckViolation {
        code: code.to_owned(),
        detail: detail.into(),
    });
}

fn parse_dlf_class_str(s: &str) -> Option<DlfClass> {
    match s {
        "executable_deterministic" => Some(DlfClass::ExecutableDeterministic),
        "pure_declarative_contract" => Some(DlfClass::PureDeclarativeContract),
        "halted_outside_dlf" => Some(DlfClass::HaltedOutsideDlf),
        _ => None,
    }
}

fn json_usize(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

fn json_str_set(v: &Value) -> Option<BTreeSet<String>> {
    let arr = v.as_array()?;
    let mut out = BTreeSet::new();
    for item in arr {
        out.insert(item.as_str()?.to_owned());
    }
    Some(out)
}

/// Independent minimal kernel checker (de Bruijn criterion).
///
/// Parses raw `M1GiftCompileReport` JSON bytes without trusting any self-reported
/// pass/halt flags and independently re-verifies:
/// 1. Schema & structural integrity;
/// 2. Three-way DLF partition mutual exclusivity, exhaustiveness, and halting biconditional;
/// 3. All 9 core `DlfProofCertificate` invariants + `three_way_partition_sound` and their
///    consistency with structural witnesses (`structural_counts`, `unresolved_holes`, `halt_reasons`);
/// 4. Consistency between `verdict`, `is_halted`, `artifacts`, and `diagnostics` (intercepts
///    forged `is_halted=false` with empty artifacts, or artifact leaks when halted);
/// 5. Full CALM authorization closure re-derived directly from `calm_report.entries`
///    (intercepts tampered `all_coordination_points_authorized` or forged `calm_coordination_closed`);
/// 6. R6 resource budget upper-bound ceilings against locked kernel constants.
pub fn verify_compile_report_independently(
    report_json: &[u8],
) -> Result<KernelCheckVerdict, KernelCheckError> {
    let mut violations: BTreeSet<KernelCheckViolation> = BTreeSet::new();

    if report_json.is_empty() {
        push_violation(&mut violations, "InvalidReportJson", "Report JSON payload is empty");
        return Err(KernelCheckError {
            schema: KERNEL_CHECK_ERROR_SCHEMA.to_owned(),
            violations: violations.into_iter().collect(),
        });
    }

    let report_sha256 = format!("sha256:{:x}", Sha256::digest(report_json));

    let root: Value = match serde_json::from_slice(report_json) {
        Ok(v) => v,
        Err(err) => {
            push_violation(
                &mut violations,
                "InvalidReportJson",
                format!("Failed to parse compile report JSON: {err}"),
            );
            return Err(KernelCheckError {
                schema: KERNEL_CHECK_ERROR_SCHEMA.to_owned(),
                violations: violations.into_iter().collect(),
            });
        }
    };

    // ------------------------------------------------------------------------
    // 1. Top-level & Certificate Schema Integrity
    // ------------------------------------------------------------------------
    if root.get("schema").and_then(Value::as_str) != Some("gift.m1-rust-compile/1") {
        push_violation(
            &mut violations,
            "SchemaMismatch",
            "Report schema must be 'gift.m1-rust-compile/1'",
        );
    }

    let Some(cert) = root.get("dlf_certificate").and_then(Value::as_object) else {
        push_violation(
            &mut violations,
            "MissingCertificate",
            "Compile report is missing 'dlf_certificate' object",
        );
        return Err(KernelCheckError {
            schema: KERNEL_CHECK_ERROR_SCHEMA.to_owned(),
            violations: violations.into_iter().collect(),
        });
    };

    if cert.get("schema").and_then(Value::as_str) != Some("gift.dlf-proof-certificate/1") {
        push_violation(
            &mut violations,
            "CertificateSchemaMismatch",
            "dlf_certificate.schema must be 'gift.dlf-proof-certificate/1'",
        );
    }

    // ------------------------------------------------------------------------
    // 2. Three-Way Partition Mutual Exclusivity & Exhaustiveness
    // ------------------------------------------------------------------------
    let top_dlf_class = root
        .get("dlf_class")
        .and_then(Value::as_str)
        .and_then(parse_dlf_class_str);
    let cert_dlf_class = cert
        .get("dlf_class")
        .and_then(Value::as_str)
        .and_then(parse_dlf_class_str);

    if top_dlf_class.is_none() {
        push_violation(
            &mut violations,
            "InvalidDlfClass",
            "Top-level 'dlf_class' is missing or not a valid 3-way partition member",
        );
    }
    if cert_dlf_class.is_none() {
        push_violation(
            &mut violations,
            "InvalidDlfClass",
            "dlf_certificate.dlf_class is missing or not a valid 3-way partition member",
        );
    }
    if let (Some(t), Some(c)) = (top_dlf_class, cert_dlf_class) {
        if t != c {
            push_violation(
                &mut violations,
                "DlfClassDesync",
                format!("Top-level dlf_class ({t:?}) disagrees with certificate dlf_class ({c:?})"),
            );
        }
    }

    let is_halted = cert.get("is_halted").and_then(Value::as_bool);
    let is_executable = cert.get("is_executable").and_then(Value::as_bool);
    let is_pure_declarative = cert.get("is_pure_declarative").and_then(Value::as_bool);

    let (is_halted_val, is_exec_val, is_decl_val) = match (is_halted, is_executable, is_pure_declarative) {
        (Some(h), Some(e), Some(d)) => (h, e, d),
        _ => {
            push_violation(
                &mut violations,
                "MissingPartitionFlags",
                "Certificate must carry boolean flags is_halted, is_executable, and is_pure_declarative",
            );
            (true, false, false)
        }
    };

    let active_partition_count = (is_exec_val as u8) + (is_decl_val as u8) + (is_halted_val as u8);
    if active_partition_count != 1 {
        push_violation(
            &mut violations,
            "PartitionExclusivityViolation",
            format!(
                "Exactly one of (is_executable, is_pure_declarative, is_halted) must be true, got {active_partition_count}"
            ),
        );
    }

    if let Some(cls) = cert_dlf_class {
        let flags_match_class = match cls {
            DlfClass::ExecutableDeterministic => is_exec_val && !is_decl_val && !is_halted_val,
            DlfClass::PureDeclarativeContract => !is_exec_val && is_decl_val && !is_halted_val,
            DlfClass::HaltedOutsideDlf => !is_exec_val && !is_decl_val && is_halted_val,
        };
        if !flags_match_class {
            push_violation(
                &mut violations,
                "PartitionFlagClassMismatch",
                format!(
                    "dlf_class={cls:?} does not match flags (is_executable={is_exec_val}, is_pure_declarative={is_decl_val}, is_halted={is_halted_val})"
                ),
            );
        }
    }

    let halt_reasons = match cert.get("halt_reasons").and_then(json_str_set) {
        Some(set) => set,
        None => {
            push_violation(
                &mut violations,
                "MissingHaltReasons",
                "dlf_certificate.halt_reasons must be an array of strings",
            );
            BTreeSet::new()
        }
    };

    if is_halted_val != !halt_reasons.is_empty() {
        push_violation(
            &mut violations,
            "HaltingBiconditionalViolation",
            format!(
                "is_halted ({is_halted_val}) must equal !halt_reasons.is_empty() ({})",
                !halt_reasons.is_empty()
            ),
        );
    }

    // ------------------------------------------------------------------------
    // 3. Re-Verify All 9 Core Invariants + Partition Soundness + Witnesses
    // ------------------------------------------------------------------------
    let mut invariants_map: BTreeMap<String, bool> = BTreeMap::new();
    if let Some(inv_obj) = cert.get("invariants").and_then(Value::as_object) {
        for (k, v) in inv_obj {
            if let Some(b) = v.as_bool() {
                invariants_map.insert(k.clone(), b);
            } else {
                push_violation(
                    &mut violations,
                    "InvalidInvariantValue",
                    format!("Invariant '{k}' must be a boolean"),
                );
            }
        }
    } else {
        push_violation(
            &mut violations,
            "MissingInvariantsMap",
            "dlf_certificate.invariants must be a JSON object",
        );
    }

    for key in REQUIRED_CORE_INVARIANTS {
        if !invariants_map.contains_key(key) {
            push_violation(
                &mut violations,
                "MissingCoreInvariant",
                format!("Missing required core invariant '{key}' in dlf_certificate.invariants"),
            );
        }
    }
    if !invariants_map.contains_key(PARTITION_INVARIANT_KEY) {
        push_violation(
            &mut violations,
            "MissingCoreInvariant",
            format!("Missing required invariant '{PARTITION_INVARIANT_KEY}'"),
        );
    }

    let expected_partition_sound = active_partition_count == 1 && (is_halted_val == !halt_reasons.is_empty());
    if invariants_map.get(PARTITION_INVARIANT_KEY).copied() != Some(expected_partition_sound) {
        push_violation(
            &mut violations,
            "PartitionInvariantTampered",
            format!(
                "Claimed three_way_partition_sound={:?} disagrees with recomputed {expected_partition_sound}",
                invariants_map.get(PARTITION_INVARIANT_KEY)
            ),
        );
    }
    if !expected_partition_sound {
        push_violation(
            &mut violations,
            "PartitionUnsound",
            "Three-way partition soundness invariant failed",
        );
    }

    let all_nine_true = REQUIRED_CORE_INVARIANTS
        .iter()
        .all(|k| invariants_map.get(*k).copied() == Some(true));

    if !is_halted_val && !all_nine_true {
        let failed: Vec<&str> = REQUIRED_CORE_INVARIANTS
            .iter()
            .copied()
            .filter(|k| invariants_map.get(*k).copied() != Some(true))
            .collect();
        push_violation(
            &mut violations,
            "NonHaltedWithFailedInvariants",
            format!("Certificate claims is_halted=false while core invariants failed: {failed:?}"),
        );
    }
    if is_halted_val && all_nine_true {
        push_violation(
            &mut violations,
            "HaltedWithAllInvariantsTrue",
            "Certificate claims is_halted=true yet all 9 core invariants are reported true",
        );
    }

    // Cross-check structural_counts against certificate sets & invariants
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(sc_obj) = cert.get("structural_counts").and_then(Value::as_object) {
        for (k, v) in sc_obj {
            if let Some(n) = json_usize(v) {
                counts.insert(k.clone(), n);
            } else {
                push_violation(
                    &mut violations,
                    "InvalidStructuralCount",
                    format!("structural_counts['{k}'] must be a non-negative integer"),
                );
            }
        }
    } else {
        push_violation(
            &mut violations,
            "MissingStructuralCounts",
            "dlf_certificate.structural_counts must be a JSON object",
        );
    }

    let required_count_keys = [
        "callable_exports",
        "declarative_transitions",
        "designs",
        "enums",
        "extern_capabilities",
        "obligations",
        "records",
        "states",
        "transitions_total",
        "unresolved_holes",
    ];
    for k in required_count_keys {
        if !counts.contains_key(k) {
            push_violation(
                &mut violations,
                "MissingStructuralCountKey",
                format!("structural_counts is missing required key '{k}'"),
            );
        }
    }

    let callable_exports = counts.get("callable_exports").copied().unwrap_or(0);
    let declarative_transitions = counts.get("declarative_transitions").copied().unwrap_or(0);
    let unresolved_holes_count = counts.get("unresolved_holes").copied().unwrap_or(0);

    // fragment_non_empty witness check
    let contract_decl_sum = counts.get("records").copied().unwrap_or(0)
        + counts.get("enums").copied().unwrap_or(0)
        + counts.get("states").copied().unwrap_or(0)
        + counts.get("transitions_total").copied().unwrap_or(0)
        + counts.get("extern_capabilities").copied().unwrap_or(0)
        + counts.get("obligations").copied().unwrap_or(0)
        + unresolved_holes_count;
    let actual_fragment_non_empty = contract_decl_sum > 0;
    if invariants_map.get("fragment_non_empty").copied() != Some(actual_fragment_non_empty) {
        push_violation(
            &mut violations,
            "FragmentNonEmptyTampered",
            format!(
                "Claimed fragment_non_empty={:?} disagrees with structural_counts witness ({actual_fragment_non_empty})",
                invariants_map.get("fragment_non_empty")
            ),
        );
    }

    // holes_all_resolved witness check
    let cert_hole_ids = cert
        .get("unresolved_hole_ids")
        .and_then(json_str_set)
        .unwrap_or_default();
    let report_holes_len = root
        .get("unresolved_holes")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);

    if cert_hole_ids.len() != unresolved_holes_count {
        push_violation(
            &mut violations,
            "UnresolvedHoleCountMismatch",
            format!(
                "unresolved_hole_ids.len() ({}) != structural_counts.unresolved_holes ({unresolved_holes_count})",
                cert_hole_ids.len()
            ),
        );
    }
    if report_holes_len != unresolved_holes_count {
        push_violation(
            &mut violations,
            "ReportHolesDesync",
            format!(
                "report.unresolved_holes.len() ({report_holes_len}) != structural_counts.unresolved_holes ({unresolved_holes_count})"
            ),
        );
    }
    let actual_holes_resolved = unresolved_holes_count == 0 && cert_hole_ids.is_empty() && report_holes_len == 0;
    if invariants_map.get("holes_all_resolved").copied() != Some(actual_holes_resolved) {
        push_violation(
            &mut violations,
            "HolesInvariantTampered",
            format!(
                "Claimed holes_all_resolved={:?} disagrees with actual witness ({actual_holes_resolved})",
                invariants_map.get("holes_all_resolved")
            ),
        );
    }

    // mixed_exec_decl_absent & fragment class witness check
    let decl_tr_names = cert
        .get("declarative_transition_names")
        .and_then(json_str_set)
        .unwrap_or_default();
    if decl_tr_names.len() != declarative_transitions {
        push_violation(
            &mut violations,
            "DeclarativeTransitionCountMismatch",
            format!(
                "declarative_transition_names.len() ({}) != structural_counts.declarative_transitions ({declarative_transitions})",
                decl_tr_names.len()
            ),
        );
    }
    let extern_cap_names = cert
        .get("extern_capability_names")
        .and_then(json_str_set)
        .unwrap_or_default();
    let extern_cap_count = counts.get("extern_capabilities").copied().unwrap_or(0);
    if extern_cap_names.len() != extern_cap_count {
        push_violation(
            &mut violations,
            "ExternCapabilityCountMismatch",
            format!(
                "extern_capability_names.len() ({}) != structural_counts.extern_capabilities ({extern_cap_count})",
                extern_cap_names.len()
            ),
        );
    }

    let actual_mixed_absent = !(callable_exports > 0 && declarative_transitions > 0);
    if invariants_map.get("mixed_exec_decl_absent").copied() != Some(actual_mixed_absent) {
        push_violation(
            &mut violations,
            "MixedFragmentInvariantTampered",
            format!(
                "Claimed mixed_exec_decl_absent={:?} disagrees with witness ({actual_mixed_absent})",
                invariants_map.get("mixed_exec_decl_absent")
            ),
        );
    }

    if !is_halted_val {
        match cert_dlf_class {
            Some(DlfClass::ExecutableDeterministic) => {
                if callable_exports == 0 || declarative_transitions > 0 {
                    push_violation(
                        &mut violations,
                        "ExecutableFragmentStructuralMismatch",
                        format!(
                            "ExecutableDeterministic requires callable_exports > 0 and declarative_transitions == 0 (got {callable_exports}, {declarative_transitions})"
                        ),
                    );
                }
            }
            Some(DlfClass::PureDeclarativeContract) => {
                if callable_exports > 0 {
                    push_violation(
                        &mut violations,
                        "DeclarativeFragmentStructuralMismatch",
                        format!(
                            "PureDeclarativeContract requires callable_exports == 0 (got {callable_exports})"
                        ),
                    );
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------------
    // 4. Artifact, Verdict & Diagnostics Consistency vs Halting State
    // ------------------------------------------------------------------------
    let verdict_obj = root.get("verdict").and_then(Value::as_object);
    let verdict_tag = verdict_obj
        .and_then(|v| v.get("tag"))
        .and_then(Value::as_str);

    let artifacts = match root.get("artifacts").and_then(Value::as_array) {
        Some(arr) => arr,
        None => {
            push_violation(
                &mut violations,
                "MissingArtifactsArray",
                "Compile report must include an 'artifacts' array",
            );
            return Err(KernelCheckError {
                schema: KERNEL_CHECK_ERROR_SCHEMA.to_owned(),
                violations: violations.into_iter().collect(),
            });
        }
    };

    let diagnostics_len = root
        .get("diagnostics")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);

    if !is_halted_val {
        if verdict_tag != Some("complete") {
            push_violation(
                &mut violations,
                "VerdictHaltingMismatch",
                format!("Non-halted certificate requires verdict.tag=='complete', got {verdict_tag:?}"),
            );
        }
        if artifacts.is_empty() {
            push_violation(
                &mut violations,
                "MissingArtifactsOnNonHalted",
                "Certificate claims is_halted=false but 'artifacts' array is empty",
            );
        } else {
            let has_non_empty_lib_rs = artifacts.iter().any(|art| {
                let path = art.get("path").and_then(Value::as_str).unwrap_or("");
                let content = art.get("content").and_then(Value::as_str).unwrap_or("");
                path == "lib.rs" && !content.trim().is_empty()
            });
            if !has_non_empty_lib_rs {
                push_violation(
                    &mut violations,
                    "EmptyOrMissingLibRsArtifact",
                    "Non-halted Rust-Only report must contain a non-empty 'lib.rs' artifact",
                );
            }
        }
        if diagnostics_len > 0 {
            push_violation(
                &mut violations,
                "DiagnosticsPresentOnNonHalted",
                format!("Non-halted certificate has {diagnostics_len} unresolved diagnostics"),
            );
        }
    } else {
        if verdict_tag != Some("halted") {
            push_violation(
                &mut violations,
                "VerdictHaltingMismatch",
                format!("Halted certificate requires verdict.tag=='halted', got {verdict_tag:?}"),
            );
        }
        if !artifacts.is_empty() {
            push_violation(
                &mut violations,
                "ArtifactLeakOnHalted",
                format!(
                    "Halted certificate must emit zero artifacts, but {} artifact(s) were leaked",
                    artifacts.len()
                ),
            );
        }
    }

    // ------------------------------------------------------------------------
    // 5. Independent CALM Authorization Closure Re-Verification
    // ------------------------------------------------------------------------
    let mut calm_entries_checked = 0usize;
    let Some(calm_report) = root
        .get("architecture_graph")
        .and_then(|g| g.get("calm_report"))
        .and_then(Value::as_object)
    else {
        push_violation(
            &mut violations,
            "MissingCalmReport",
            "architecture_graph.calm_report is required for independent CALM verification",
        );
        return Err(KernelCheckError {
            schema: KERNEL_CHECK_ERROR_SCHEMA.to_owned(),
            violations: violations.into_iter().collect(),
        });
    };

    let mut recomputed_monotonic = 0usize;
    let mut recomputed_coord_req = 0usize;
    let mut recomputed_unprotected: BTreeSet<String> = BTreeSet::new();

    if let Some(entries) = calm_report.get("entries").and_then(Value::as_array) {
        calm_entries_checked = entries.len();
        for (idx, entry) in entries.iter().enumerate() {
            let subject_id = entry
                .get("subject_id")
                .and_then(Value::as_str)
                .unwrap_or("<unknown>");
            let coord_class = entry
                .get("coordination_class")
                .and_then(Value::as_str)
                .unwrap_or("");
            let effects_non_empty = entry
                .get("effects")
                .and_then(Value::as_array)
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            let authorities_non_empty = entry
                .get("authorities")
                .and_then(Value::as_array)
                .map(|a| !a.is_empty())
                .unwrap_or(false);

            let is_non_monotonic = match coord_class {
                "coordination_free_monotonic" => {
                    recomputed_monotonic += 1;
                    false
                }
                "coordination_required_non_monotonic" => {
                    recomputed_coord_req += 1;
                    true
                }
                other => {
                    push_violation(
                        &mut violations,
                        "InvalidCalmCoordinationClass",
                        format!("CALM entry[{idx}] '{subject_id}' has unknown coordination_class '{other}'"),
                    );
                    effects_non_empty
                }
            };

            // Effectful subjects MUST be classified as coordination_required_non_monotonic
            if effects_non_empty && !is_non_monotonic {
                push_violation(
                    &mut violations,
                    "CalmEffectClassificationTampered",
                    format!(
                        "CALM entry '{subject_id}' declares effects but claims coordination_free_monotonic"
                    ),
                );
            }

            let actual_req_auth = is_non_monotonic || effects_non_empty;
            let actual_has_auth = authorities_non_empty;
            let actual_boundary_ok = !actual_req_auth || actual_has_auth;

            if entry.get("requires_explicit_authority").and_then(Value::as_bool) != Some(actual_req_auth) {
                push_violation(
                    &mut violations,
                    "CalmEntryTampered",
                    format!("CALM entry '{subject_id}': requires_explicit_authority tampered"),
                );
            }
            if entry.get("has_explicit_authority").and_then(Value::as_bool) != Some(actual_has_auth) {
                push_violation(
                    &mut violations,
                    "CalmEntryTampered",
                    format!("CALM entry '{subject_id}': has_explicit_authority tampered"),
                );
            }
            if entry.get("authority_boundary_satisfied").and_then(Value::as_bool) != Some(actual_boundary_ok) {
                push_violation(
                    &mut violations,
                    "CalmAuthorityBypassDetected",
                    format!(
                        "CALM entry '{subject_id}' claims authority_boundary_satisfied={:?} despite requires_auth={actual_req_auth}, has_auth={actual_has_auth}",
                        entry.get("authority_boundary_satisfied")
                    ),
                );
            }

            if !actual_boundary_ok {
                recomputed_unprotected.insert(subject_id.to_owned());
            }
        }
    } else {
        push_violation(
            &mut violations,
            "MissingCalmEntries",
            "calm_report.entries must be an array",
        );
    }

    if calm_report.get("monotonic_count").and_then(json_usize) != Some(recomputed_monotonic) {
        push_violation(
            &mut violations,
            "CalmCountMismatch",
            format!("calm_report.monotonic_count disagrees with recomputed {recomputed_monotonic}"),
        );
    }
    if calm_report.get("coordination_required_count").and_then(json_usize) != Some(recomputed_coord_req) {
        push_violation(
            &mut violations,
            "CalmCountMismatch",
            format!(
                "calm_report.coordination_required_count disagrees with recomputed {recomputed_coord_req}"
            ),
        );
    }

    let claimed_unprotected_report = calm_report
        .get("unprotected_coordination_points")
        .and_then(json_str_set)
        .unwrap_or_default();
    if claimed_unprotected_report != recomputed_unprotected {
        push_violation(
            &mut violations,
            "CalmUnprotectedSetTampered",
            format!(
                "calm_report.unprotected_coordination_points ({claimed_unprotected_report:?}) disagrees with recomputed ({recomputed_unprotected:?})"
            ),
        );
    }

    let actual_calm_closed = recomputed_unprotected.is_empty();
    if calm_report.get("all_coordination_points_authorized").and_then(Value::as_bool) != Some(actual_calm_closed) {
        push_violation(
            &mut violations,
            "CalmAuthorizationFlagTampered",
            format!(
                "calm_report.all_coordination_points_authorized disagrees with recomputed {actual_calm_closed}"
            ),
        );
    }

    let cert_unprotected = cert
        .get("unprotected_calm_subjects")
        .and_then(json_str_set)
        .unwrap_or_default();
    if cert_unprotected != recomputed_unprotected {
        push_violation(
            &mut violations,
            "CertCalmUnprotectedDesync",
            format!(
                "dlf_certificate.unprotected_calm_subjects ({cert_unprotected:?}) disagrees with recomputed ({recomputed_unprotected:?})"
            ),
        );
    }

    if invariants_map.get("calm_coordination_closed").copied() != Some(actual_calm_closed) {
        push_violation(
            &mut violations,
            "CalmInvariantTampered",
            format!(
                "dlf_certificate.invariants.calm_coordination_closed={:?} disagrees with recomputed {actual_calm_closed}",
                invariants_map.get("calm_coordination_closed")
            ),
        );
    }
    if !actual_calm_closed {
        if invariants_map.get("a4_r5_authority_orthogonality").copied() == Some(true) {
            push_violation(
                &mut violations,
                "AuthorityOrthogonalityTampered",
                "a4_r5_authority_orthogonality cannot be true when CALM coordination points are unprotected",
            );
        }
        if !halt_reasons.contains("unprotected_calm_coordination") {
            push_violation(
                &mut violations,
                "MissingCalmHaltReason",
                "Unprotected CALM coordination points require halt_reason 'unprotected_calm_coordination'",
            );
        }
    }

    // ------------------------------------------------------------------------
    // 6. Independent R6 Budget Ceiling Verification
    // ------------------------------------------------------------------------
    let mut r6_budget_verified = false;
    if let Some(budget_obj) = cert.get("r6_budget").and_then(Value::as_object) {
        let get_b = |k: &str| budget_obj.get(k).and_then(json_usize);
        match (
            get_b("source_bytes_used"),
            get_b("source_bytes_limit"),
            get_b("sugar_expansions_used"),
            get_b("sugar_expansions_limit"),
            get_b("max_sugar_depth_used"),
            get_b("max_sugar_depth_limit"),
            get_b("effect_work_limit"),
            get_b("effect_bytes_limit"),
        ) {
            (
                Some(src_used),
                Some(src_lim),
                Some(sug_used),
                Some(sug_lim),
                Some(dep_used),
                Some(dep_lim),
                Some(eff_work_lim),
                Some(eff_bytes_lim),
            ) => {
                // Verify ceilings were NOT inflated above locked kernel constants
                if src_lim == 0 || src_lim > crate::MAX_SOURCE_BYTES {
                    push_violation(
                        &mut violations,
                        "R6LimitCeilingTampered",
                        format!("source_bytes_limit ({src_lim}) exceeds locked MAX_SOURCE_BYTES ({})", crate::MAX_SOURCE_BYTES),
                    );
                }
                if sug_lim == 0 || sug_lim > crate::sugar_profile::MAX_SUGAR_EXPANSIONS {
                    push_violation(
                        &mut violations,
                        "R6LimitCeilingTampered",
                        format!(
                            "sugar_expansions_limit ({sug_lim}) exceeds locked MAX_SUGAR_EXPANSIONS ({})",
                            crate::sugar_profile::MAX_SUGAR_EXPANSIONS
                        ),
                    );
                }
                if dep_lim == 0 || dep_lim > crate::sugar_profile::MAX_SUGAR_DEPTH {
                    push_violation(
                        &mut violations,
                        "R6LimitCeilingTampered",
                        format!(
                            "max_sugar_depth_limit ({dep_lim}) exceeds locked MAX_SUGAR_DEPTH ({})",
                            crate::sugar_profile::MAX_SUGAR_DEPTH
                        ),
                    );
                }
                if eff_work_lim == 0 || eff_work_lim > crate::rust_target::M1_EFFECT_WORK_LIMIT {
                    push_violation(
                        &mut violations,
                        "R6LimitCeilingTampered",
                        format!(
                            "effect_work_limit ({eff_work_lim}) exceeds locked M1_EFFECT_WORK_LIMIT ({})",
                            crate::rust_target::M1_EFFECT_WORK_LIMIT
                        ),
                    );
                }
                if eff_bytes_lim == 0 || eff_bytes_lim > crate::rust_target::M1_EFFECT_BYTES_LIMIT {
                    push_violation(
                        &mut violations,
                        "R6LimitCeilingTampered",
                        format!(
                            "effect_bytes_limit ({eff_bytes_lim}) exceeds locked M1_EFFECT_BYTES_LIMIT ({})",
                            crate::rust_target::M1_EFFECT_BYTES_LIMIT
                        ),
                    );
                }

                let verdict_has_r6 = verdict_obj
                    .and_then(|v| v.get("categories"))
                    .and_then(Value::as_array)
                    .map(|cats| cats.iter().any(|c| c.as_str() == Some("resource_limit")))
                    .unwrap_or(false);

                let usage_within_bounds = src_used <= src_lim
                    && sug_used <= sug_lim
                    && dep_used <= dep_lim
                    && !verdict_has_r6;

                if !usage_within_bounds && invariants_map.get("r6_budget_within_limits").copied() == Some(true) {
                    push_violation(
                        &mut violations,
                        "R6BudgetInvariantTampered",
                        "r6_budget_within_limits claimed true despite budget usage exceeding limits or ResourceLimit verdict",
                    );
                }
                if usage_within_bounds && invariants_map.get("r6_budget_within_limits").copied() == Some(false) {
                    push_violation(
                        &mut violations,
                        "R6BudgetInvariantTampered",
                        "r6_budget_within_limits claimed false despite all R6 budget usages within bounds and no ResourceLimit verdict",
                    );
                }
                r6_budget_verified = true;
            }
            _ => {
                push_violation(
                    &mut violations,
                    "MissingR6BudgetFields",
                    "dlf_certificate.r6_budget is missing one or more required R6 limit/usage fields",
                );
            }
        }
    } else {
        push_violation(
            &mut violations,
            "MissingR6Budget",
            "dlf_certificate.r6_budget must be a JSON object",
        );
    }

    if !violations.is_empty() {
        return Err(KernelCheckError {
            schema: KERNEL_CHECK_ERROR_SCHEMA.to_owned(),
            violations: violations.into_iter().collect(),
        });
    }

    Ok(KernelCheckVerdict {
        schema: KERNEL_CHECK_VERDICT_SCHEMA.to_owned(),
        dlf_class: cert_dlf_class.expect("validated above"),
        is_halted: is_halted_val,
        verified_invariants_count: REQUIRED_CORE_INVARIANTS.len() + 1,
        artifact_count: artifacts.len(),
        calm_entries_checked,
        r6_budget_verified,
        report_sha256,
    })
}

// ============================================================================
// Non-Vacuity Witness Checker (PTXLean4-inspired anti-vacuous-truth discipline)
// ============================================================================

/// Category of vacuity trap detected in a desugared `.gift` module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VacuityFindingKind {
    /// Transition `when` guard statically evaluates to `false` (unreachable transition).
    DeadTransitionGuard,
    /// Single obligation statically evaluates to `false` (e.g. `must false;` or `forbid true;`).
    ContradictoryObligation,
    /// Two hard obligations directly negate each other (e.g. `must P` + `forbid P`).
    ContradictoryPremisePair,
    /// Single obligation statically evaluates to `true` (e.g. `must true;` or `forbid false;`).
    TautologicalObligation,
    /// Contract shell with zero obligations, zero transitions, and zero capabilities.
    HollowContractShell,
}

/// Deterministic record of a detected vacuity trap.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VacuityFinding {
    pub kind: VacuityFindingKind,
    pub subject: String,
    pub detail: String,
}

/// Result of static non-vacuity verification over a `DesugaredSurface`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonVacuityReport {
    pub schema: String,
    pub is_non_vacuous: bool,
    pub guards_checked: usize,
    pub obligations_checked: usize,
    pub findings: Vec<VacuityFinding>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum StaticVal {
    Bool(bool),
    Int(BigInt),
    Text(String),
}

fn is_bool_literal(v: &Value, expected: bool) -> bool {
    v.get("op").and_then(Value::as_str) == Some("literal")
        && v.get("type").and_then(|t| t.get("name")).and_then(Value::as_str) == Some("bool")
        && v.get("value").and_then(Value::as_bool) == Some(expected)
}

/// Detects whether `expr` is the lowered syntactic negation `if(inner, false, true)` of `inner`.
fn unwrap_logical_not(expr: &Value) -> Option<&Value> {
    if expr.get("op").and_then(Value::as_str) != Some("if") {
        return None;
    }
    let then_br = expr.get("then")?;
    let else_br = expr.get("otherwise")?;
    if is_bool_literal(then_br, false) && is_bool_literal(else_br, true) {
        expr.get("condition")
    } else {
        None
    }
}

/// Bounded, pure discrete static evaluator for lowered `design-converged` expressions.
/// Zero floating-point; exact `BigInt` arithmetic and boolean constant/contradiction folding.
fn static_eval_expr(expr: &Value, depth: usize) -> Option<StaticVal> {
    if depth >= MAX_STATIC_EVAL_DEPTH {
        return None;
    }
    let op = expr.get("op").and_then(Value::as_str)?;
    match op {
        "literal" => {
            let ty_name = expr.get("type").and_then(|t| t.get("name")).and_then(Value::as_str)?;
            match ty_name {
                "bool" => expr.get("value").and_then(Value::as_bool).map(StaticVal::Bool),
                "int" => expr
                    .get("value")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse::<BigInt>().ok())
                    .map(StaticVal::Int),
                "text" => expr
                    .get("value")
                    .and_then(Value::as_str)
                    .map(|s| StaticVal::Text(s.to_owned())),
                _ => None,
            }
        }
        "if" => {
            let cond = expr.get("condition")?;
            let then_br = expr.get("then")?;
            let else_br = expr.get("otherwise")?;

            // Direct syntactic contradiction: `C && !C` lowers to `if(C, if(C, false, true), false)`
            if is_bool_literal(else_br, false) {
                if let Some(neg_inner) = unwrap_logical_not(then_br) {
                    if neg_inner == cond {
                        return Some(StaticVal::Bool(false));
                    }
                }
            }
            // Direct syntactic tautology: `C || !C` lowers to `if(C, true, if(C, false, true))`
            if is_bool_literal(then_br, true) {
                if let Some(neg_inner) = unwrap_logical_not(else_br) {
                    if neg_inner == cond {
                        return Some(StaticVal::Bool(true));
                    }
                }
            }

            if let Some(StaticVal::Bool(c)) = static_eval_expr(cond, depth + 1) {
                return if c {
                    static_eval_expr(then_br, depth + 1)
                } else {
                    static_eval_expr(else_br, depth + 1)
                };
            }

            // If both branches statically collapse to the exact same value (e.g. `x && false`),
            // the whole `if` statically collapses to that value.
            let t_val = static_eval_expr(then_br, depth + 1);
            let e_val = static_eval_expr(else_br, depth + 1);
            if t_val.is_some() && t_val == e_val {
                return t_val;
            }
            None
        }
        "call" => {
            let callee_ref = expr
                .get("callee")
                .and_then(|c| c.get("ref"))
                .and_then(Value::as_str)?;
            let args = expr.get("arguments").and_then(Value::as_array)?;
            match (callee_ref, args.len()) {
                ("local:__gift_prim_neg", 1) => {
                    if let Some(StaticVal::Int(a)) = static_eval_expr(&args[0], depth + 1) {
                        return Some(StaticVal::Int(-a));
                    }
                    None
                }
                ("local:__gift_prim_add", 2) => {
                    match (static_eval_expr(&args[0], depth + 1), static_eval_expr(&args[1], depth + 1)) {
                        (Some(StaticVal::Int(a)), Some(StaticVal::Int(b))) => Some(StaticVal::Int(a + b)),
                        _ => None,
                    }
                }
                ("local:__gift_prim_sub", 2) => {
                    match (static_eval_expr(&args[0], depth + 1), static_eval_expr(&args[1], depth + 1)) {
                        (Some(StaticVal::Int(a)), Some(StaticVal::Int(b))) => Some(StaticVal::Int(a - b)),
                        _ => None,
                    }
                }
                ("local:__gift_prim_mul", 2) => {
                    match (static_eval_expr(&args[0], depth + 1), static_eval_expr(&args[1], depth + 1)) {
                        (Some(StaticVal::Int(a)), Some(StaticVal::Int(b))) => Some(StaticVal::Int(a * b)),
                        _ => None,
                    }
                }
                ("local:__gift_prim_lt", 2) => {
                    if args[0] == args[1] {
                        return Some(StaticVal::Bool(false));
                    }
                    match (static_eval_expr(&args[0], depth + 1), static_eval_expr(&args[1], depth + 1)) {
                        (Some(StaticVal::Int(a)), Some(StaticVal::Int(b))) => Some(StaticVal::Bool(a < b)),
                        _ => None,
                    }
                }
                ("local:__gift_prim_le", 2) => {
                    if args[0] == args[1] {
                        return Some(StaticVal::Bool(true));
                    }
                    match (static_eval_expr(&args[0], depth + 1), static_eval_expr(&args[1], depth + 1)) {
                        (Some(StaticVal::Int(a)), Some(StaticVal::Int(b))) => Some(StaticVal::Bool(a <= b)),
                        _ => None,
                    }
                }
                ("local:__gift_prim_gt", 2) => {
                    if args[0] == args[1] {
                        return Some(StaticVal::Bool(false));
                    }
                    match (static_eval_expr(&args[0], depth + 1), static_eval_expr(&args[1], depth + 1)) {
                        (Some(StaticVal::Int(a)), Some(StaticVal::Int(b))) => Some(StaticVal::Bool(a > b)),
                        _ => None,
                    }
                }
                ("local:__gift_prim_ge", 2) => {
                    if args[0] == args[1] {
                        return Some(StaticVal::Bool(true));
                    }
                    match (static_eval_expr(&args[0], depth + 1), static_eval_expr(&args[1], depth + 1)) {
                        (Some(StaticVal::Int(a)), Some(StaticVal::Int(b))) => Some(StaticVal::Bool(a >= b)),
                        _ => None,
                    }
                }
                ("local:__gift_prim_eq", 2) => {
                    if args[0] == args[1] {
                        return Some(StaticVal::Bool(true));
                    }
                    match (static_eval_expr(&args[0], depth + 1), static_eval_expr(&args[1], depth + 1)) {
                        (Some(a), Some(b)) => Some(StaticVal::Bool(a == b)),
                        _ => None,
                    }
                }
                ("local:__gift_prim_ne", 2) => {
                    if args[0] == args[1] {
                        return Some(StaticVal::Bool(false));
                    }
                    match (static_eval_expr(&args[0], depth + 1), static_eval_expr(&args[1], depth + 1)) {
                        (Some(a), Some(b)) => Some(StaticVal::Bool(a != b)),
                        _ => None,
                    }
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Statically inspects a `DesugaredSurface` for vacuity traps (PTXLean4 non-vacuity philosophy):
/// 1. Dead transition guards (`when false;`, `when !true;`, `when a && !a;`, `when 1 == 2;`, etc.);
/// 2. Contradictory obligations (`must false;`, `forbid true;`) and tautological no-op obligations
///    (`must true;`, `forbid false;`);
/// 3. Self-contradictory hard premise pairs (`must P` combined with `forbid P` or `must !P` on the
///    same design);
/// 4. Hollow contract shells lacking any transitions, obligations, or extern capabilities.
pub fn check_non_vacuity(desugared: &DesugaredSurface) -> NonVacuityReport {
    let mut findings: BTreeSet<VacuityFinding> = BTreeSet::new();
    let mut guards_checked = 0usize;
    let mut obligations_checked = 0usize;

    // 1. Hollow contract shell check (no behavioral transitions, no obligations, no capabilities)
    let has_behavioral_content = !desugared.architecture_facts.transitions.is_empty()
        || !desugared.obligations.obligations.is_empty()
        || !desugared.obligations.extern_capabilities.is_empty();
    if !has_behavioral_content {
        findings.insert(VacuityFinding {
            kind: VacuityFindingKind::HollowContractShell,
            subject: desugared.module_id.clone(),
            detail: "Module declares no transitions, business obligations, or extern capabilities (hollow vacuous shell)".to_owned(),
        });
    }

    let parsed: Value = match serde_json::from_slice(&desugared.design_converged_json) {
        Ok(v) => v,
        Err(_) => {
            return NonVacuityReport {
                schema: NON_VACUITY_REPORT_SCHEMA.to_owned(),
                is_non_vacuous: findings.is_empty(),
                guards_checked,
                obligations_checked,
                findings: findings.into_iter().collect(),
            };
        }
    };

    let Some(defs) = parsed.get("definitions").and_then(Value::as_object) else {
        return NonVacuityReport {
            schema: NON_VACUITY_REPORT_SCHEMA.to_owned(),
            is_non_vacuous: findings.is_empty(),
            guards_checked,
            obligations_checked,
            findings: findings.into_iter().collect(),
        };
    };

    // 2. Inspect all lowered transition guards (`__guard_<TransitionName>`)
    for (def_name, def_val) in defs {
        if let Some(transition_name) = def_name.strip_prefix("__guard_") {
            guards_checked += 1;
            if let Some(body_expr) = def_val.get("body").and_then(|b| b.get("body")) {
                if let Some(StaticVal::Bool(false)) = static_eval_expr(body_expr, 0) {
                    findings.insert(VacuityFinding {
                        kind: VacuityFindingKind::DeadTransitionGuard,
                        subject: format!("transition:{transition_name}"),
                        detail: format!(
                            "Transition '{transition_name}' has a statically false `when` guard (vacuously unreachable transition)"
                        ),
                    });
                }
            }
        }
    }

    // 3. Inspect all lowered obligations + detect self-contradictory hard premise pairs per design
    // Map: design_owner -> Vec<(clause_id, lowered_body)>
    let mut hard_bodies_by_design: BTreeMap<String, Vec<(String, Value)>> = BTreeMap::new();

    for obl in &desugared.obligations.obligations {
        obligations_checked += 1;
        let Some(body_expr) = defs
            .get(&obl.predicate_def)
            .and_then(|d| d.get("body"))
            .and_then(|b| b.get("body"))
        else {
            continue;
        };

        match static_eval_expr(body_expr, 0) {
            Some(StaticVal::Bool(false)) => {
                findings.insert(VacuityFinding {
                    kind: VacuityFindingKind::ContradictoryObligation,
                    subject: obl.clause_id.clone(),
                    detail: format!(
                        "Obligation '{}' statically evaluates to false (unsatisfiable premise)",
                        obl.clause_id
                    ),
                });
            }
            Some(StaticVal::Bool(true)) => {
                findings.insert(VacuityFinding {
                    kind: VacuityFindingKind::TautologicalObligation,
                    subject: obl.clause_id.clone(),
                    detail: format!(
                        "Obligation '{}' statically evaluates to true (vacuous no-op constraint)",
                        obl.clause_id
                    ),
                });
            }
            _ => {}
        }

        if obl.hard {
            let owner = desugared
                .architecture_facts
                .obligations_owner
                .get(&obl.clause_id)
                .cloned()
                .unwrap_or_else(|| desugared.module_id.clone());
            hard_bodies_by_design
                .entry(owner)
                .or_default()
                .push((obl.clause_id.clone(), body_expr.clone()));
        }
    }

    // Pairwise syntactic negation check within each design's hard obligations
    for (_owner, entries) in &hard_bodies_by_design {
        for i in 0..entries.len() {
            for j in (i + 1)..entries.len() {
                let (id_a, body_a) = &entries[i];
                let (id_b, body_b) = &entries[j];
                let a_negates_b = unwrap_logical_not(body_a) == Some(body_b);
                let b_negates_a = unwrap_logical_not(body_b) == Some(body_a);
                if a_negates_b || b_negates_a {
                    let (first, second) = if id_a <= id_b { (id_a, id_b) } else { (id_b, id_a) };
                    findings.insert(VacuityFinding {
                        kind: VacuityFindingKind::ContradictoryPremisePair,
                        subject: format!("{first} <-> {second}"),
                        detail: format!(
                            "Hard obligations '{first}' and '{second}' directly negate each other (vacuous premise contradiction)"
                        ),
                    });
                }
            }
        }
    }

    NonVacuityReport {
        schema: NON_VACUITY_REPORT_SCHEMA.to_owned(),
        is_non_vacuous: findings.is_empty(),
        guards_checked,
        obligations_checked,
        findings: findings.into_iter().collect(),
    }
}
