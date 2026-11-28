//! @spec(SPEC-M4) @adr(ADR-072, ADR-073)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use crate::zone_c_ffi_gate::{
    ExecutionZone, ZoneCViolation, scan_surface_source_for_zone_c_violations,
};

use super::collector::FindingCollector;
use super::masking::{find_ident_occurrences, find_substring_occurrences, is_ident_continue};

// ============================================================================
// Pass 3: Determinism Ban (`HashMap`/`HashSet`, `1d` duration)
// ============================================================================

pub(super) fn scan_determinism_ban(masked: &str, collector: &mut FindingCollector) {
    for forbidden in ["HashMap", "HashSet"] {
        for (line, col) in find_ident_occurrences(masked, forbidden) {
            collector.push(
                "E-COL-NONDETERMINISTIC",
                line,
                col,
                format!(
                    "nondeterministic collection `{forbidden}` is forbidden; use `BTreeMap`/`BTreeSet`"
                ),
            );
        }
    }

    // Detect integer duration literals ending with `d` (e.g., `1d`, `30d`),
    // while allowing fixed-scale decimals such as `10.50d`.
    for (line_idx, line_text) in masked.lines().enumerate() {
        let chars: Vec<char> = line_text.chars().collect();
        let len = chars.len();
        let mut i = 0usize;
        while i < len {
            if chars[i].is_ascii_digit() {
                let prev_is_ident_or_dot =
                    i > 0 && (is_ident_continue(chars[i - 1]) || chars[i - 1] == '.');
                let start = i;
                while i < len && chars[i].is_ascii_digit() {
                    i += 1;
                }
                if !prev_is_ident_or_dot && i < len && chars[i] == 'd' {
                    let next_is_ident = i + 1 < len && is_ident_continue(chars[i + 1]);
                    if !next_is_ident {
                        let raw: String = chars[start..=i].iter().collect();
                        collector.push(
                            "E-LIT-DURATION-NO-DAYS",
                            line_idx + 1,
                            start + 1,
                            format!(
                                "duration literal `{raw}` uses forbidden `d` day suffix; use hours like `24h`"
                            ),
                        );
                    }
                }
            } else {
                i += 1;
            }
        }
    }
}

// ============================================================================
// Pass 4: Zone C FFI Zero-Contamination
// ============================================================================

pub(super) fn infer_execution_zone(src: &str) -> ExecutionZone {
    let lower = src.to_ascii_lowercase();
    if lower.contains("dist_m2") || lower.contains("zone_b") {
        ExecutionZone::ZoneBDistM2
    } else {
        ExecutionZone::ZoneACoreM0
    }
}

pub(super) fn scan_zone_c_zero_contamination(src: &str, masked: &str, collector: &mut FindingCollector) {
    let zone = infer_execution_zone(src);
    let violations = scan_surface_source_for_zone_c_violations(zone, masked);

    for violation in violations {
        match violation {
            ZoneCViolation::DirectZoneAToFfi | ZoneCViolation::DirectZoneBToFfi => {
                let mut locs = find_ident_occurrences(masked, "extern");
                locs.extend(find_substring_occurrences(masked, "#[link"));
                if locs.is_empty() {
                    locs.push((1, 1));
                }
                for (line, col) in locs {
                    collector.push(
                        "E-EFF-CONTAINMENT",
                        line,
                        col,
                        format!("Zone C FFI contamination in {zone}: {violation}"),
                    );
                }
            }
            ZoneCViolation::ForbiddenUnsafeBlock => {
                let mut locs = find_ident_occurrences(masked, "unsafe");
                if locs.is_empty() {
                    locs.push((1, 1));
                }
                for (line, col) in locs {
                    collector.push(
                        "E-OWN-DANGLING-BORROW",
                        line,
                        col,
                        format!("forbidden `unsafe` in {zone}: {violation}"),
                    );
                }
            }
            ZoneCViolation::RawPointerInSurfaceAbi => {
                let mut locs = find_substring_occurrences(masked, "*const");
                locs.extend(find_substring_occurrences(masked, "*mut"));
                if locs.is_empty() {
                    locs.push((1, 1));
                }
                for (line, col) in locs {
                    collector.push(
                        "E-OWN-DANGLING-BORROW",
                        line,
                        col,
                        format!("raw pointer forbidden in {zone} surface ABI: {violation}"),
                    );
                }
            }
            ZoneCViolation::UnsanitizedIngressTaint => {
                collector.push("E-VER-IFC-SECRET-LEAK", 1, 1, violation.to_string());
            }
            ZoneCViolation::UncontainedPanicBoundary => {
                collector.push("E-EFF-CONTAINMENT", 1, 1, violation.to_string());
            }
        }
    }
}
