//! @spec(SPEC-M4) @adr(ADR-072, ADR-073)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Gift v1.0 Unified Deep-Check Static Analysis Pipeline (Gap #2; aligned with ADR-072 / ADR-073).
//!
//! Wires all Gift v1.0 static analyzers into a single deterministic, pure-safe
//! Rust 2024 entry point (`run_full_deep_check`):
//!
//!   Syntax & Zero-`@` (`E-SYN-NO-AT-ATTR`, `crate::parse`)
//!
//!   Type & Effect Containment (`crate::check_program`, `E-TYP-*`, `E-EFF-*`)
//!
//!   Determinism Ban (`HashMap`/`HashSet` -> `E-COL-NONDETERMINISTIC`,
//!    day duration `1d` -> `E-LIT-DURATION-NO-DAYS`)
//!
//!   Zone C FFI Zero-Contamination (`extern`/`unsafe`/raw pointers in Zone A/B
//!    -> `E-EFF-*` / `E-OWN-*`, backed by `crate::zone_c_ffi_gate`)
//!
//!   Stack-Depth & Unbounded-Loop Guard (`while true` / `loop` without
//!    `max_iters`/`decreases` -> `E-VER-TERMINATION-UNPROVEN`, unbounded
//!    recursion / excessive static call depth -> `E-OWN-STACK-OVERFLOW-BOUND`)
//!
//!   Exhaustiveness & Conservation Spec Check (`E-TYP-NON-EXHAUSTIVE-MATCH`,
//!    `E-TYP-UNREACHABLE-ARM`, `E-VER-CONSERVATION-FAIL`)
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Zero `HashMap`/`HashSet` (strict `BTreeMap`/`BTreeSet` determinism)
//!
//!   Canonical 65-code `diagnostics_constitution` lookup + human & SARIF 2.1.0 output

mod collector;
mod exhaustiveness_conservation;
mod masking;
mod renderers;
mod safety_passes;
mod stack_and_loops;
mod surface_passes;
#[cfg(test)]
mod tests;

use crate::diagnostic_catalog_ssot::{ERR_E_CHK_TYPE_MISMATCH, ERR_E_CHK_UNKNOWN_TYPE};

const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNKNOWN_TYPE: &str = "E-TYP-UNKNOWN-TYPE";

use crate::zone_c_ffi_gate::{ExecutionZone, scan_surface_source_for_zone_c_violations};
use crate::{Program, check_program, parse};

use collector::{FindingCollector, normalize_diagnostic_code};
use exhaustiveness_conservation::check_exhaustiveness_and_conservation;
use masking::mask_comments_and_strings;
use renderers::{render_human_report, render_multi_sarif_json};
use safety_passes::{scan_determinism_ban, scan_zone_c_zero_contamination};
use stack_and_loops::{
    check_static_stack_depth, scan_loop_control_outside_loop, scan_unbounded_loops,
};
use surface_passes::run_final_paradigm_bridge;
use surface_passes::{
    check_entity_field_shadowing, check_external_param_mutation, scan_ambiguous_dot_variants,
    scan_boundary_signature_required, scan_forbidden_float_types, scan_runtime_type_inspect,
    scan_zero_at_attributes,
};

/// Maximum statically allowed call-chain depth for Zone A stack-bound safety.
pub const MAX_STATIC_STACK_FRAMES: usize = 32;

/// Canonical ordered pass identifiers executed by [`run_full_deep_check`].
pub const PASS_SYNTAX_AND_ZERO_AT: &str = "syntax_and_zero_at";
pub const PASS_TYPE_AND_EFFECT_CONTAINMENT: &str = "type_and_effect_containment";
pub const PASS_DETERMINISM_BAN: &str = "determinism_ban";
pub const PASS_ZONE_C_FFI_ZERO_CONTAMINATION: &str = "zone_c_ffi_zero_contamination";
pub const PASS_STACK_DEPTH_AND_UNBOUNDED_LOOP_GUARD: &str = "stack_depth_and_unbounded_loop_guard";
pub const PASS_EXHAUSTIVENESS_AND_CONSERVATION_SPEC: &str = "exhaustiveness_and_conservation_spec";

/// A single unified deep-check diagnostic finding enriched from the
/// Gift v1.0 65-code diagnostic constitution.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeepCheckFinding {
    pub code: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub plain_explanation: String,
    pub fix_hint: String,
}

/// Complete deterministic output of [`run_full_deep_check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeepCheckReport {
    pub file: String,
    pub passed: bool,
    pub passes_executed: Vec<String>,
    pub findings: Vec<DeepCheckFinding>,
    pub human_report: String,
    pub sarif_json: String,
}

/// Run all 6 Gift v1.0 static analysis passes over `src` and return a unified
/// [`DeepCheckReport`] with deduplicated, deterministically sorted findings,
/// human-readable caret diagnostics, and a SARIF 2.1.0 JSON payload.
pub fn run_full_deep_check(file: &str, src: &str) -> DeepCheckReport {
    let passes_executed = vec![
        PASS_SYNTAX_AND_ZERO_AT.to_string(),
        PASS_TYPE_AND_EFFECT_CONTAINMENT.to_string(),
        PASS_DETERMINISM_BAN.to_string(),
        PASS_ZONE_C_FFI_ZERO_CONTAMINATION.to_string(),
        PASS_STACK_DEPTH_AND_UNBOUNDED_LOOP_GUARD.to_string(),
        PASS_EXHAUSTIVENESS_AND_CONSERVATION_SPEC.to_string(),
    ];

    let masked = mask_comments_and_strings(src);
    let mut collector = FindingCollector::new();

    // Pass 1: Syntax & Zero-`@`
    scan_zero_at_attributes(&masked, &mut collector);
    let parsed_program = match parse(src) {
        Ok(prog) => Some(prog),
        Err(diag) => {
            let normalized = normalize_diagnostic_code(&diag.code);
            collector.push(
                normalized,
                diag.span.line.max(1),
                diag.span.col.max(1),
                diag.message,
            );
            None
        }
    };

    // Pass 2: Type & Effect Containment
    scan_forbidden_float_types(src, &masked, &mut collector);
    scan_runtime_type_inspect(&masked, &mut collector);
    scan_boundary_signature_required(&masked, &mut collector);
    if let Some(ref prog) = parsed_program {
        if let Err(diags) = check_program(prog) {
            for diag in diags {
                let normalized = normalize_diagnostic_code(&diag.code);
                let line = diag.span.line.max(1);
                let col = diag.span.col.max(1);
                collector.push(normalized, line, col, diag.message.as_str());
                if normalized == ERR_E_TYP_MISMATCH {
                    collector.push(ERR_E_CHK_TYPE_MISMATCH, line, col, diag.message.as_str());
                } else if normalized == ERR_E_TYP_UNKNOWN_TYPE {
                    collector.push(ERR_E_CHK_UNKNOWN_TYPE, line, col, diag.message.as_str());
                }
            }
        }
        check_external_param_mutation(prog, &mut collector);
        check_entity_field_shadowing(prog, &mut collector);
        scan_ambiguous_dot_variants(&masked, prog, &mut collector);
        run_final_paradigm_bridge(file, prog, &mut collector);
    }

    // Pass 3: Determinism Ban (`HashMap`/`HashSet`, `1d` day duration)
    scan_determinism_ban(&masked, &mut collector);

    // Pass 4: Zone C FFI Zero-Contamination (`extern`/`unsafe`/raw pointers in Zone A/B)
    scan_zone_c_zero_contamination(src, &masked, &mut collector);

    // Pass 5: Stack-Depth & Unbounded-Loop Guard
    scan_unbounded_loops(src, &masked, &mut collector);
    scan_loop_control_outside_loop(&masked, &mut collector);
    if let Some(ref prog) = parsed_program {
        check_static_stack_depth(prog, &mut collector);
    }

    // Pass 6: Exhaustiveness & Conservation Spec Check
    if let Some(ref prog) = parsed_program {
        check_exhaustiveness_and_conservation(prog, &mut collector);
    }

    let findings = collector.into_sorted_findings();
    let passed = findings.is_empty();
    let human_report = render_human_report(file, src, &passes_executed, &findings);
    let sarif_json = render_multi_sarif_json(file, src, &findings);

    DeepCheckReport {
        file: file.to_string(),
        passed,
        passes_executed,
        findings,
        human_report,
        sarif_json,
    }
}

// ============================================================================
// ADR-072 / ADR-073 Pipeline Invariants (EB-2 Three-Zone & P-1 Surface)
// ============================================================================

/// Canonical P-1 check pipeline output produced by [`check_p1_canonical_pipeline`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1CanonicalPipelineReport {
    pub module_name: String,
    pub lowered_program: Program,
    pub spine_report: crate::spine_driver::SpineP1FullReport,
}

/// Canonical P-1 static check pipeline entry point (ADR-072 / ADR-073).
///
/// Routes directly through `unified_direct_lower::lower_p1_source_direct`
/// and `spine_driver::spine_p1_check_source`, bypassing legacy v1 surface passes.
pub fn check_p1_canonical_pipeline(
    module_name: &str,
    source: &str,
) -> Result<P1CanonicalPipelineReport, Vec<String>> {
    let lowered_program = crate::unified_direct_lower::lower_p1_source_direct(source)?;
    let spine_report = crate::spine_driver::spine_p1_check_source(module_name, source)?;
    Ok(P1CanonicalPipelineReport {
        module_name: module_name.to_string(),
        lowered_program,
        spine_report,
    })
}

/// Verifies core ADR-072 / ADR-073 pipeline invariants:
///
///   EB-2 3-zone execution routing and one-way dependency boundary (`ZoneC -> ZoneB -> ZoneA`, forbidding reverse coupling to Zone C);
///
///   Zone C host FFI zero-contamination gate (Zone A / Zone B reject `extern` / `unsafe`);
///
///   P-1 22-keyword zero-overload surface contract (valid source passes; `;`, `@`, `/*`, `?.`, and legacy top-level keywords are rejected).
pub fn verify_adr073_pipeline_invariants() -> bool {
    use crate::unified_cst::validate_p1_zero_overload_surface;
    use crate::unified_direct_lower::{Eb2ExecutionZone, classify_eb2_zone};

    // 1. EB-2 3-zone routing and one-way boundary validation
    let zone_a = classify_eb2_zone(false, false);
    let zone_b = classify_eb2_zone(true, false);
    let zone_c_pure_ffi = classify_eb2_zone(false, true);
    let zone_c_heap_ffi = classify_eb2_zone(true, true);

    let routing_ok = zone_a == Eb2ExecutionZone::ZoneACoreM0
        && zone_b == Eb2ExecutionZone::ZoneBDistM2
        && zone_c_pure_ffi == Eb2ExecutionZone::ZoneCAppHost
        && zone_c_heap_ffi == Eb2ExecutionZone::ZoneCAppHost
        && !zone_a.is_zone_c_isolated()
        && !zone_b.is_zone_c_isolated()
        && zone_c_pure_ffi.is_zone_c_isolated()
        && zone_c_heap_ffi.is_zone_c_isolated();

    let unidirectional_ok = zone_a.can_depend_on(Eb2ExecutionZone::ZoneACoreM0)
        && !zone_a.can_depend_on(Eb2ExecutionZone::ZoneBDistM2)
        && !zone_a.can_depend_on(Eb2ExecutionZone::ZoneCAppHost)
        && zone_b.can_depend_on(Eb2ExecutionZone::ZoneACoreM0)
        && zone_b.can_depend_on(Eb2ExecutionZone::ZoneBDistM2)
        && !zone_b.can_depend_on(Eb2ExecutionZone::ZoneCAppHost)
        && zone_c_pure_ffi.can_depend_on(Eb2ExecutionZone::ZoneACoreM0)
        && zone_c_pure_ffi.can_depend_on(Eb2ExecutionZone::ZoneBDistM2)
        && zone_c_pure_ffi.can_depend_on(Eb2ExecutionZone::ZoneCAppHost);

    // 2. Zone C zero-contamination static gate validation
    let ffi_probe = r#"extern "C" fn raw_host_hook() { unsafe {} }"#;
    let zone_c_gate_ok =
        !scan_surface_source_for_zone_c_violations(ExecutionZone::ZoneACoreM0, ffi_probe)
            .is_empty()
            && !scan_surface_source_for_zone_c_violations(ExecutionZone::ZoneBDistM2, ffi_probe)
                .is_empty();

    // 3. P-1 22-keyword zero-overload surface contract validation
    let p1_valid_sample = "unit Account { balance: Int }\ndecide credit(a: Account, amt: Int) -> Int {\n    a.balance + amt\n}\n";
    let p1_forbidden_samples = [
        "unit A { x: Int };\n",
        "@inline\ndecide f() -> Int { 1 }\n",
        "/* block comment */\ndecide f() -> Int { 1 }\n",
        "decide f(x: Int) -> Int { x?.y }\n",
        "pub fn legacy() -> Int { 1 }\n",
    ];
    let p1_surface_ok = validate_p1_zero_overload_surface(p1_valid_sample).is_ok()
        && p1_forbidden_samples
            .iter()
            .all(|sample| validate_p1_zero_overload_surface(sample).is_err());

    routing_ok && unidirectional_ok && zone_c_gate_ok && p1_surface_ok
}
