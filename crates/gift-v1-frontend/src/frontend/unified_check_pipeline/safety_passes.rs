//! @spec(SPEC-M4) @adr(ADR-072, ADR-073)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use crate::diagnostic_catalog_ssot::{
    ERR_E_COL_NONDETERMINISTIC, ERR_E_EFF_CORE_M0_IMPURE, ERR_E_EFF_CPS_IN_NONCPS,
    ERR_E_LIT_DURATION_NO_DAYS, ERR_E_REC_UNBOUNDED_RECURSION, ERR_E_SEC_FIREWALL_AUDIT_MISSING,
    ERR_E_SEC_TAINT_UNVALIDATED_INGRESS, ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A, ERR_E_W2_ASYNC,
    ERR_E_W2_ASYNC_FORBIDDEN, ERR_E_W2_UNSAFE_FORBIDDEN,
};

use crate::zone_c_ffi_gate::{
    ExecutionZone, ZoneCViolation, scan_surface_source_for_zone_c_violations,
};

use super::collector::FindingCollector;
use super::masking::{
    find_ident_occurrences, find_substring_occurrences, is_ident_continue, is_ident_start,
};

// ============================================================================
// Pass 3: Determinism Ban (`HashMap`/`HashSet`, `1d` duration)
// ============================================================================

pub(super) fn scan_determinism_ban(masked: &str, collector: &mut FindingCollector) {
    for forbidden in ["HashMap", "HashSet"] {
        for (line, col) in find_ident_occurrences(masked, forbidden) {
            collector.push(
                ERR_E_COL_NONDETERMINISTIC,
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
                            ERR_E_LIT_DURATION_NO_DAYS,
                            line_idx.saturating_add(1),
                            start.saturating_add(1),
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
// Pass 4: 3-Zone Rust Boundary & Zone C FFI Zero-Contamination
// ============================================================================

const ZONE_A_FORBIDDEN_IO_PATHS: [&str; 8] = [
    "std::fs",
    "std::io",
    "std::net",
    "std::process",
    "std::env",
    "std::thread",
    "std::time::SystemTime",
    "std::time::Instant",
];

const CPS_CONSTRUCTS: [&str; 4] = ["Retry", "Compensate", "Within", "Parallel"];

pub(super) fn infer_execution_zone(src: &str) -> ExecutionZone {
    let lower = src.to_ascii_lowercase();
    let mentions_a = lower.contains("core_m0") || lower.contains("zone_a");
    let mentions_b = lower.contains("dist_m2") || lower.contains("zone_b");
    let mentions_c = lower.contains("app_host") || lower.contains("zone_c");

    if mentions_c && !mentions_a && !mentions_b {
        ExecutionZone::ZoneCFfiHost
    } else if mentions_b && !mentions_a {
        ExecutionZone::ZoneBDistM2
    } else {
        ExecutionZone::ZoneACoreM0
    }
}

pub(super) fn scan_zone_c_zero_contamination(
    src: &str,
    masked: &str,
    collector: &mut FindingCollector,
) {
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
                        ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A,
                        line,
                        col,
                        format!("Zone C FFI contamination in {zone}: {violation}"),
                    );
                    collector.push(
                        ERR_E_EFF_CORE_M0_IMPURE,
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
                        ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A,
                        line,
                        col,
                        format!("forbidden `unsafe` in {zone}: {violation}"),
                    );
                    collector.push(
                        ERR_E_W2_UNSAFE_FORBIDDEN,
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
                        ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A,
                        line,
                        col,
                        format!("raw pointer forbidden in {zone} surface ABI: {violation}"),
                    );
                }
            }
            ZoneCViolation::UnsanitizedIngressTaint => {
                collector.push(
                    ERR_E_SEC_TAINT_UNVALIDATED_INGRESS,
                    1,
                    1,
                    violation.to_string(),
                );
            }
            ZoneCViolation::UncontainedPanicBoundary => {
                collector.push(
                    ERR_E_SEC_FIREWALL_AUDIT_MISSING,
                    1,
                    1,
                    violation.to_string(),
                );
            }
        }
    }

    match zone {
        ExecutionZone::ZoneACoreM0 => {
            scan_zone_a_purity_and_recursion(src, masked, collector);
            scan_raw_tokio_forbidden(zone, masked, collector);
            scan_untrusted_taint_firewall(zone, masked, collector);
        }
        ExecutionZone::ZoneBDistM2 => {
            scan_zone_b_async_effect_isolation(masked, collector);
            scan_raw_tokio_forbidden(zone, masked, collector);
            scan_untrusted_taint_firewall(zone, masked, collector);
        }
        ExecutionZone::ZoneCFfiHost => {
            scan_zone_c_quarantine_firewall(masked, collector);
        }
    }
}

fn scan_raw_tokio_forbidden(zone: ExecutionZone, masked: &str, collector: &mut FindingCollector) {
    for (line, col) in find_substring_occurrences(masked, "tokio::") {
        collector.push(
            ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A,
            line,
            col,
            format!(
                "raw `tokio::` async runtime construct is forbidden in {zone}; isolate host async I/O in Zone C"
            ),
        );
    }
}

fn scan_zone_a_purity_and_recursion(src: &str, masked: &str, collector: &mut FindingCollector) {
    // 1. Zone A no-IO / purity check
    for io_path in ZONE_A_FORBIDDEN_IO_PATHS {
        for (line, col) in find_substring_occurrences(masked, io_path) {
            collector.push(
                ERR_E_EFF_CORE_M0_IMPURE,
                line,
                col,
                format!(
                    "Zone A (`core_m0`) forbids host I/O or nondeterministic std primitive `{io_path}`"
                ),
            );
        }
    }

    // 2. Zone A no-async check
    for (line, col) in find_ident_occurrences(masked, "async") {
        collector.push(
            ERR_E_W2_ASYNC,
            line,
            col,
            "Zone A (`core_m0` / Rust-0) forbids `async` blocks and functions",
        );
    }
    for (line, col) in find_substring_occurrences(masked, ".await") {
        collector.push(
            ERR_E_W2_ASYNC,
            line,
            col,
            "Zone A (`core_m0` / Rust-0) forbids `.await` expressions",
        );
    }

    // 3. Zone A bounded-recursion check (direct self-recursion without `decreases`)
    scan_zone_a_unbounded_self_recursion(src, masked, collector);
}

fn scan_zone_b_async_effect_isolation(masked: &str, collector: &mut FindingCollector) {
    for (line, col) in find_ident_occurrences(masked, "async") {
        collector.push(
            ERR_E_W2_ASYNC_FORBIDDEN,
            line,
            col,
            "Zone B (`dist_m2`) forbids raw `async`; isolate async I/O behind declared effect ports or Zone C",
        );
    }
    for (line, col) in find_substring_occurrences(masked, ".await") {
        collector.push(
            ERR_E_W2_ASYNC_FORBIDDEN,
            line,
            col,
            "Zone B (`dist_m2`) forbids raw `.await`; isolate async I/O behind declared effect ports or Zone C",
        );
    }

    let has_non_cps_region = !find_ident_occurrences(masked, "TxSync").is_empty()
        || !find_substring_occurrences(masked, "!CPS").is_empty();
    if has_non_cps_region {
        for cps_kw in CPS_CONSTRUCTS {
            for (line, col) in find_ident_occurrences(masked, cps_kw) {
                collector.push(
                    ERR_E_EFF_CPS_IN_NONCPS,
                    line,
                    col,
                    format!(
                        "CPS construct `{cps_kw}` is forbidden inside a `!CPS` / `TxSync` region in Zone B"
                    ),
                );
            }
        }
    }
}

fn scan_untrusted_taint_firewall(
    zone: ExecutionZone,
    masked: &str,
    collector: &mut FindingCollector,
) {
    let untrusted_hits = find_ident_occurrences(masked, "Untrusted");
    if untrusted_hits.is_empty() {
        return;
    }
    let has_validate = !find_ident_occurrences(masked, "validate").is_empty();
    if !has_validate {
        for (line, col) in untrusted_hits {
            collector.push(
                ERR_E_SEC_TAINT_UNVALIDATED_INGRESS,
                line,
                col,
                format!(
                    "`Untrusted<T>` value from Zone C cannot enter {zone} without an explicit `validate()` boundary check"
                ),
            );
        }
    }
}

fn scan_zone_c_quarantine_firewall(masked: &str, collector: &mut FindingCollector) {
    let mut ffi_sites = find_ident_occurrences(masked, "extern");
    ffi_sites.extend(find_substring_occurrences(masked, "#[link"));
    ffi_sites.extend(find_ident_occurrences(masked, "unsafe"));
    if ffi_sites.is_empty() {
        return;
    }
    let has_catch_unwind = !find_ident_occurrences(masked, "catch_unwind").is_empty();
    if !has_catch_unwind {
        for (line, col) in ffi_sites {
            collector.push(
                ERR_E_SEC_FIREWALL_AUDIT_MISSING,
                line,
                col,
                "Zone C (`app_host`) host FFI/unsafe wrapper lacks mandatory `catch_unwind` panic-containment firewall",
            );
        }
    }
}

fn has_decreases_annotation(raw_lines: &[&str], one_based_line: usize) -> bool {
    let idx = one_based_line.saturating_sub(1);
    let start = idx.saturating_sub(2);
    let end = idx.saturating_add(1).min(raw_lines.len());
    raw_lines
        .get(start..end)
        .unwrap_or(&[])
        .iter()
        .any(|line| line.to_ascii_lowercase().contains("decreases"))
}

fn line_has_standalone_call(line_text: &str, fn_name: &str) -> bool {
    let chars: Vec<char> = line_text.chars().collect();
    let len = chars.len();
    let mut i = 0usize;
    while i < len {
        if is_ident_start(chars[i]) {
            let start = i;
            while i < len && is_ident_continue(chars[i]) {
                i += 1;
            }
            let prev_is_dot = start > 0 && chars[start - 1] == '.';
            let token: String = chars[start..i].iter().collect();
            if !prev_is_dot && token == fn_name {
                let mut j = i;
                while j < len && chars[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && chars[j] == '(' {
                    return true;
                }
            }
        } else {
            i += 1;
        }
    }
    false
}

fn extract_fn_decl_name(line_text: &str) -> Option<(String, usize)> {
    let chars: Vec<char> = line_text.chars().collect();
    let len = chars.len();
    let mut i = 0usize;
    while i < len {
        if is_ident_start(chars[i]) {
            let start = i;
            while i < len && is_ident_continue(chars[i]) {
                i += 1;
            }
            let kw: String = chars[start..i].iter().collect();
            if kw == "fn" || kw == "decide" {
                let mut j = i;
                while j < len && chars[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && is_ident_start(chars[j]) {
                    let name_start = j;
                    while j < len && is_ident_continue(chars[j]) {
                        j += 1;
                    }
                    let name: String = chars[name_start..j].iter().collect();
                    let mut k = j;
                    while k < len && chars[k].is_ascii_whitespace() {
                        k += 1;
                    }
                    if k < len && (chars[k] == '(' || chars[k] == '<') {
                        return Some((name, start.saturating_add(1)));
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn scan_zone_a_unbounded_self_recursion(src: &str, masked: &str, collector: &mut FindingCollector) {
    let raw_lines: Vec<&str> = src.lines().collect();
    let masked_lines: Vec<&str> = masked.lines().collect();
    let mut idx = 0usize;

    while idx < masked_lines.len() {
        let line_text = masked_lines[idx];
        if let Some((fn_name, col)) = extract_fn_decl_name(line_text) {
            let decl_line = idx.saturating_add(1);
            // Locate the opening brace of this function body (skipping extern/trait signatures ending in `;`).
            let mut scan_idx = idx;
            let mut brace_depth: usize = 0;
            let mut found_open_brace = false;
            let mut body_start_idx = idx;

            while scan_idx < masked_lines.len() {
                let mut saw_semicolon_before_brace = false;
                for ch in masked_lines[scan_idx].chars() {
                    if ch == '{' {
                        brace_depth = brace_depth.saturating_add(1);
                        if !found_open_brace {
                            found_open_brace = true;
                            body_start_idx = scan_idx;
                        }
                    } else if ch == '}' && found_open_brace {
                        brace_depth = brace_depth.saturating_sub(1);
                    } else if ch == ';' && !found_open_brace {
                        saw_semicolon_before_brace = true;
                        break;
                    }
                }
                if saw_semicolon_before_brace || (found_open_brace && brace_depth == 0) {
                    break;
                }
                scan_idx += 1;
            }

            if found_open_brace {
                let mut calls_self = false;
                let end_idx = scan_idx.min(masked_lines.len().saturating_sub(1));
                for (offset, masked_line) in
                    masked_lines[body_start_idx..=end_idx].iter().enumerate()
                {
                    let body_idx = body_start_idx + offset;
                    let slice = if body_idx == idx {
                        // On single-line `fn f(x: Int) -> Int { f(x) }`, only inspect text after `{`.
                        masked_line.split_once('{').map_or("", |(_, after)| after)
                    } else {
                        masked_line
                    };
                    if line_has_standalone_call(slice, &fn_name) {
                        calls_self = true;
                        break;
                    }
                }

                if calls_self && !has_decreases_annotation(&raw_lines, decl_line) {
                    collector.push(
                        ERR_E_REC_UNBOUNDED_RECURSION,
                        decl_line,
                        col,
                        format!(
                            "Zone A (`core_m0`) function `{fn_name}` performs direct recursion without a `decreases` termination measure"
                        ),
                    );
                }
            }
            idx = scan_idx.saturating_add(1);
        } else {
            idx += 1;
        }
    }
}
