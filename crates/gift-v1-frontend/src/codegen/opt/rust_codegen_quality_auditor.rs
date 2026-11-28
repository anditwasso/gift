// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Phase D Extreme Rust Codegen Quality & Zero-Allocation Static Auditor.
//!
//! Audits Rust 2024 crates emitted by [`crate::spine_stage6_rust0`] and
//! [`crate::rust0_master_backend`] against all eight Phase D quality invariants:
//!
//!   Crate-level `#![forbid(unsafe_code)]` present.
//!
//!   Zero `unsafe` blocks/items anywhere in emitted code.
//!
//!   Zero hot-path heap allocations (`Box::new`, `Vec::new`, `Vec::with_capacity`,
//!    `String::new`, `String::from`, `.to_string()`, `.to_owned()`, `format!`, `vec![`)
//!    and borrow-first `&str` parameter signatures (no owned read-only `String` params).
//!
//!   Zero redundant `.clone()` calls on the hot path.
//!
//!   Zero `dyn` trait-object dynamic dispatch.
//!
//!   Zero non-deterministic hash collections (`HashMap`, `HashSet`, `RandomState`).
//!
//!   Deterministic `#[repr(C)]` layout on emitted `design` state structs (with optional opt-in `#[repr(align(64))]` for multi-core contention lines).
//!
//!   Extreme `[profile.release]` (`opt-level = 3`, `lto = "fat"`, `codegen-units = 1`).

use crate::spine_driver::spine_build_source;
use crate::spine_stage6_rust0::SpineRustArtifact;
use std::collections::{BTreeMap, BTreeSet};

/// Basis points awarded per satisfied Phase D invariant (`8 * 1_250 = 10_000` bps).
const BPS_PER_INVARIANT: u32 = 1_250;

/// Forbidden hot-path heap-allocation tokens (non-comment, non-string-literal code).
const HOT_PATH_ALLOC_TOKENS: [&str; 9] = [
    "Box::new",
    "Vec::new",
    "Vec::with_capacity",
    "String::new",
    "String::from",
    ".to_string()",
    ".to_owned()",
    "format!",
    "vec![",
];

/// Forbidden non-deterministic hash collection/hasher tokens.
const NONDETERMINISTIC_HASH_TOKENS: [&str; 3] = ["HashMap", "HashSet", "RandomState"];

/// Structured Phase D static quality audit report for an emitted Rust 2024 crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustQualityAuditReport {
    pub forbid_unsafe_present: bool,
    pub zero_unsafe_blocks: bool,
    pub zero_heap_alloc_on_hot_path: bool,
    pub zero_redundant_clones: bool,
    pub zero_dyn_dispatch: bool,
    pub zero_nondeterministic_hash: bool,
    pub cache_line_aligned_designs: bool,
    pub release_profile_lto_fat: bool,
    pub quality_score_bps: u32,
    pub violations: Vec<String>,
}

/// Audits an emitted [`SpineRustArtifact`] (`Cargo.toml` + `src/lib.rs`) against all eight
/// Phase D quality and zero-allocation invariants.
pub fn audit_emitted_rust_artifact(
    artifact: &SpineRustArtifact,
    has_designs: bool,
) -> RustQualityAuditReport {
    let mut violations: Vec<String> = Vec::new();
    let stripped_lines = strip_comments_and_strings_by_line(&artifact.lib_rs);

    // 1. Crate-level `#![forbid(unsafe_code)]` attribute.
    let forbid_unsafe_present = check_forbid_unsafe_present(&stripped_lines);
    if !forbid_unsafe_present {
        violations.push(
            "missing crate-level `#![forbid(unsafe_code)]` attribute in src/lib.rs".to_owned(),
        );
    }

    // 2. Zero `unsafe` blocks, functions, traits, or impls.
    let mut zero_unsafe_blocks = true;
    for (idx, line) in stripped_lines.iter().enumerate() {
        if contains_ident_token(line, "unsafe") {
            zero_unsafe_blocks = false;
            violations.push(format!(
                "src/lib.rs:{}: forbidden `unsafe` token detected",
                idx + 1
            ));
        }
    }

    // 3. Zero hot-path heap allocations + borrow-first `&str` parameter signatures.
    let mut zero_heap_alloc_on_hot_path = true;
    for (idx, line) in stripped_lines.iter().enumerate() {
        for token in HOT_PATH_ALLOC_TOKENS {
            if line.contains(token) {
                zero_heap_alloc_on_hot_path = false;
                violations.push(format!(
                    "src/lib.rs:{}: forbidden hot-path heap allocation `{token}`",
                    idx + 1
                ));
            }
        }
    }
    let owned_str_param_issues = check_borrow_first_str_params(&stripped_lines);
    if !owned_str_param_issues.is_empty() {
        zero_heap_alloc_on_hot_path = false;
        violations.extend(owned_str_param_issues);
    }

    // 4. Zero redundant `.clone()` calls on the hot path.
    let mut zero_redundant_clones = true;
    for (idx, line) in stripped_lines.iter().enumerate() {
        if line.contains(".clone()") {
            zero_redundant_clones = false;
            violations.push(format!(
                "src/lib.rs:{}: forbidden redundant `.clone()` call on hot path",
                idx + 1
            ));
        }
    }

    // 5. Zero `dyn` trait-object dynamic dispatch.
    let mut zero_dyn_dispatch = true;
    for (idx, line) in stripped_lines.iter().enumerate() {
        if line.contains("dyn ") || contains_ident_token(line, "dyn") {
            zero_dyn_dispatch = false;
            violations.push(format!(
                "src/lib.rs:{}: forbidden dynamic dispatch `dyn` token",
                idx + 1
            ));
        }
    }

    // 6. Zero non-deterministic `HashMap` / `HashSet` / `RandomState`.
    let mut zero_nondeterministic_hash = true;
    for (idx, line) in stripped_lines.iter().enumerate() {
        for token in NONDETERMINISTIC_HASH_TOKENS {
            if contains_ident_token(line, token) {
                zero_nondeterministic_hash = false;
                violations.push(format!(
                    "src/lib.rs:{}: forbidden non-deterministic hash type `{token}` (use BTreeMap/BTreeSet)",
                    idx + 1
                ));
            }
        }
    }

    // 7. Deterministic `#[repr(C)]` layout on design state structs (optional opt-in `#[repr(align(64))]`).
    let cache_line_aligned_designs = if has_designs {
        let design_issues = check_design_cache_line_alignment(&stripped_lines);
        if design_issues.is_empty() {
            true
        } else {
            violations.extend(design_issues);
            false
        }
    } else {
        true
    };

    // 8. Extreme `[profile.release]` (`opt-level = 3`, `lto = "fat"`, `codegen-units = 1`).
    let profile_issues = check_extreme_release_profile(&artifact.cargo_toml);
    let release_profile_lto_fat = profile_issues.is_empty();
    violations.extend(profile_issues);

    let checks = [
        forbid_unsafe_present,
        zero_unsafe_blocks,
        zero_heap_alloc_on_hot_path,
        zero_redundant_clones,
        zero_dyn_dispatch,
        zero_nondeterministic_hash,
        cache_line_aligned_designs,
        release_profile_lto_fat,
    ];
    let passed_count: u32 = checks.iter().filter(|passed| **passed).count() as u32;
    let quality_score_bps = passed_count * BPS_PER_INVARIANT;

    RustQualityAuditReport {
        forbid_unsafe_present,
        zero_unsafe_blocks,
        zero_heap_alloc_on_hot_path,
        zero_redundant_clones,
        zero_dyn_dispatch,
        zero_nondeterministic_hash,
        cache_line_aligned_designs,
        release_profile_lto_fat,
        quality_score_bps,
        violations,
    }
}

/// Compiles a `.gift` source file through [`crate::spine_driver::spine_build_source`] and
/// audits the emitted `Cargo.toml` and `src/lib.rs` against all eight Phase D quality invariants.
///
/// Returns `quality_score_bps == 10_000` when every invariant passes.
pub fn compile_and_audit_gift_quality(
    crate_name: &str,
    file_name: &str,
    source: &str,
) -> Result<RustQualityAuditReport, String> {
    let built = spine_build_source(crate_name, file_name, source).map_err(|diags| {
        let rendered: Vec<String> = diags
            .iter()
            .map(|diag| diag.render_human().trim().to_owned())
            .collect();
        rendered.join("\n")
    })?;

    let has_designs =
        built.check_report.wall2_designs_verified > 0 || source_declares_design(source);

    Ok(audit_emitted_rust_artifact(
        &built.rust_artifact,
        has_designs,
    ))
}

/// Returns `true` if the stripped source contains `#![forbid(unsafe_code)]`.
fn check_forbid_unsafe_present(stripped_lines: &[String]) -> bool {
    for line in stripped_lines {
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.contains("#![forbid(unsafe_code)]") {
            return true;
        }
    }
    false
}

/// Inspects emitted `pub fn` signatures to verify read-only string parameters use
/// borrow-first `&str` rather than owned `String`.
fn check_borrow_first_str_params(stripped_lines: &[String]) -> Vec<String> {
    let mut issues = Vec::new();
    for (idx, line) in stripped_lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.starts_with("pub fn ") && !trimmed.starts_with("fn ") {
            continue;
        }
        let Some(open_paren) = trimmed.find('(') else {
            continue;
        };
        let Some(close_rel) = trimmed[open_paren + 1..].find(')') else {
            continue;
        };
        let params_str = &trimmed[open_paren + 1..open_paren + 1 + close_rel];
        for raw_param in split_top_level_commas(params_str) {
            let param = raw_param.trim();
            if param.is_empty() || param.starts_with('&') || param.starts_with("self") {
                continue;
            }
            let Some((lhs, rhs)) = param.split_once(':') else {
                continue;
            };
            let param_binding = lhs.trim();
            let param_ty = rhs.trim();
            let is_mutated = param_binding.starts_with("mut ");
            if !is_mutated && (param_ty == "String" || param_ty == "std::string::String") {
                issues.push(format!(
                    "src/lib.rs:{}: non-borrow-first owned `String` parameter `{param_binding}` (expected `&str`)",
                    idx + 1
                ));
            }
        }
    }
    issues
}

/// Verifies that emitted `design` state structs (and `StepScratch` when present) carry
/// `#[repr(C)]`. Single-writer state machines are NOT failed for omitting blind
/// `#[repr(align(64))]`, which is allowed only as an explicit multi-core contention opt-in.
fn check_design_cache_line_alignment(stripped_lines: &[String]) -> Vec<String> {
    let mut issues = Vec::new();

    // Identify all structs that implement `step_in_place` (canonical design state machines).
    let mut step_impl_structs: BTreeSet<String> = BTreeSet::new();
    let mut active_impl_struct: Option<String> = None;
    for line in stripped_lines {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("impl ") {
            let name = rest
                .split(|c: char| c.is_whitespace() || c == '{' || c == '<')
                .next()
                .unwrap_or("")
                .trim();
            if !name.is_empty() {
                active_impl_struct = Some(name.to_owned());
            }
        }
        if trimmed.contains("fn step_in_place")
            && let Some(ref target) = active_impl_struct
        {
            step_impl_structs.insert(target.clone());
        }
        if trimmed == "}" {
            active_impl_struct = None;
        }
    }

    // Collect every `pub struct <Name>` with its immediately preceding attribute block.
    let mut struct_attrs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut pending_attrs: Vec<String> = Vec::new();
    for line in stripped_lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("#[") && !trimmed.starts_with("#![") {
            pending_attrs.push(trimmed.to_owned());
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("pub struct ") {
            let struct_name = rest
                .split(|c: char| c.is_whitespace() || c == '{' || c == '(' || c == ';' || c == '<')
                .next()
                .unwrap_or("")
                .trim();
            if !struct_name.is_empty() {
                struct_attrs.insert(struct_name.to_owned(), pending_attrs.clone());
            }
        }
        pending_attrs.clear();
    }

    // Determine the set of design state structs that must carry deterministic `#[repr(C)]` layout.
    let mut target_structs: BTreeSet<String> = step_impl_structs;
    if struct_attrs.contains_key("StepScratch") {
        target_structs.insert("StepScratch".to_owned());
    }
    if target_structs.is_empty() {
        for name in struct_attrs.keys() {
            if name.ends_with("State") {
                target_structs.insert(name.clone());
            }
        }
    }

    if target_structs.is_empty() {
        issues.push(
            "design program emitted no `#[repr(C)]` state struct (`pub struct <Name>State`)"
                .to_owned(),
        );
        return issues;
    }

    for struct_name in &target_structs {
        let Some(attrs) = struct_attrs.get(struct_name) else {
            issues.push(format!(
                "design state struct `{struct_name}` definition not found in src/lib.rs"
            ));
            continue;
        };
        let mut has_repr_c = false;
        for attr in attrs {
            let compact: String = attr.chars().filter(|c| !c.is_whitespace()).collect();
            if compact.contains("#[repr(C)]")
                || compact.contains("#[repr(C,")
                || compact.contains(",C)]")
            {
                has_repr_c = true;
            }
        }
        if !has_repr_c {
            issues.push(format!(
                "design state struct `{struct_name}` is missing `#[repr(C)]`"
            ));
        }
    }

    issues
}

/// Parses `Cargo.toml` into deterministic `BTreeMap` sections and validates `[profile.release]`.
fn check_extreme_release_profile(cargo_toml: &str) -> Vec<String> {
    let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current_section = String::new();

    for raw_line in cargo_toml.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current_section = line[1..line.len() - 1].trim().to_owned();
            sections.entry(current_section.clone()).or_default();
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            sections
                .entry(current_section.clone())
                .or_default()
                .insert(key.trim().to_owned(), value.trim().to_owned());
        }
    }

    let mut issues = Vec::new();
    let Some(release) = sections.get("profile.release") else {
        issues.push("Cargo.toml is missing `[profile.release]` section".to_owned());
        return issues;
    };

    let opt_ok = release
        .get("opt-level")
        .is_some_and(|v| v == "3" || v == "\"3\"");
    if !opt_ok {
        issues.push("Cargo.toml [profile.release] must set `opt-level = 3`".to_owned());
    }

    let lto_ok = release.get("lto").is_some_and(|v| v == "\"fat\"");
    if !lto_ok {
        issues.push("Cargo.toml [profile.release] must set `lto = \"fat\"`".to_owned());
    }

    let cgu_ok = release.get("codegen-units").is_some_and(|v| v == "1");
    if !cgu_ok {
        issues.push("Cargo.toml [profile.release] must set `codegen-units = 1`".to_owned());
    }

    issues
}

/// Strips TOML `#` comments outside quoted strings.
fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_quotes = false;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_quotes => {
                i += 2;
                continue;
            }
            b'"' => in_quotes = !in_quotes,
            b'#' if !in_quotes => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

/// Returns `true` if raw `.gift` source declares at least one `design <Ident>` item.
fn source_declares_design(source: &str) -> bool {
    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("//") {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("design ") {
            let ident = rest
                .split(|c: char| c.is_whitespace() || c == '{')
                .next()
                .unwrap_or("");
            if !ident.is_empty() {
                return true;
            }
        }
    }
    false
}

/// Strips `//` line comments, nested `/* ... */` block comments, and `"..."` string literals
/// while preserving line indices (`1`-to-`1` correspondence with original lines).
fn strip_comments_and_strings_by_line(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i = 0usize;
    let mut block_depth = 0usize;
    let mut in_line_comment = false;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];

        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
                out.push('\n');
            }
            i += 1;
            continue;
        }

        if block_depth > 0 {
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                block_depth += 1;
                i += 2;
                continue;
            }
            if b == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                block_depth -= 1;
                i += 2;
                continue;
            }
            if b == b'\n' {
                out.push('\n');
            }
            i += 1;
            continue;
        }

        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
                out.push(' ');
            } else if b == b'\n' {
                out.push('\n');
            }
            i += 1;
            continue;
        }

        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            in_line_comment = true;
            i += 2;
            continue;
        }

        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            block_depth = 1;
            i += 2;
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push(' ');
            i += 1;
            continue;
        }

        let ch = source[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }

    out.lines().map(|l| l.to_owned()).collect()
}

/// Splits a comma-separated parameter list while respecting nested `<...>` and `(...)`.
fn split_top_level_commas(input: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut angle_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut start = 0usize;

    for (idx, ch) in input.char_indices() {
        match ch {
            '<' => angle_depth += 1,
            '>' => angle_depth = angle_depth.saturating_sub(1),
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            ',' if angle_depth == 0 && paren_depth == 0 && bracket_depth == 0 => {
                parts.push(&input[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start <= input.len() {
        parts.push(&input[start..]);
    }
    parts
}

/// Returns `true` if `source` contains `ident` as a standalone Rust identifier token.
fn contains_ident_token(source: &str, ident: &str) -> bool {
    let bytes = source.as_bytes();
    let needle = ident.as_bytes();
    if needle.is_empty() || bytes.len() < needle.len() {
        return false;
    }

    let mut i = 0usize;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let prev_is_ident = i > 0 && is_ident_continue(bytes[i - 1]);
            let after = i + needle.len();
            let next_is_ident = after < bytes.len() && is_ident_continue(bytes[after]);
            if !prev_is_ident && !next_is_ident {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Returns `true` if byte is an ASCII identifier continuation character.
const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean_release_cargo_toml() -> String {
        [
            "[package]",
            "name = \"gift_audit_fixture\"",
            "version = \"0.1.0\"",
            "edition = \"2024\"",
            "",
            "[profile.release]",
            "opt-level = 3",
            "lto = \"fat\"",
            "codegen-units = 1",
            "panic = \"abort\"",
            "strip = \"symbols\"",
        ]
        .join("\n")
    }

    fn make_synthetic_artifact(lib_rs: &str, cargo_toml: &str) -> SpineRustArtifact {
        SpineRustArtifact {
            cargo_toml: cargo_toml.to_owned(),
            lib_rs: lib_rs.to_owned(),
            hot_path_zero_alloc: true,
            clones_eliminated: 0,
        }
    }

    #[test]
    fn audits_clean_pure_gift_program_at_10000_bps() {
        let src = r#"
            module audit.pure_math;

            fn compute_fee(base: Int, fee: Int) -> Int {
                if base > 100 {
                    base +? fee
                } else {
                    base *? 2 +? fee
                }
            }

            fn main() -> Int {
                compute_fee(120, 5)
            }
        "#;

        let report = compile_and_audit_gift_quality("audit_pure_math", "pure_math.gift", src)
            .expect("clean pure Gift program must compile and audit");

        assert!(report.forbid_unsafe_present);
        assert!(report.zero_unsafe_blocks);
        assert!(report.zero_heap_alloc_on_hot_path);
        assert!(report.zero_redundant_clones);
        assert!(report.zero_dyn_dispatch);
        assert!(report.zero_nondeterministic_hash);
        assert!(report.cache_line_aligned_designs);
        assert!(report.release_profile_lto_fat);
        assert_eq!(report.quality_score_bps, 10_000);
        assert!(
            report.violations.is_empty(),
            "violations: {:?}",
            report.violations
        );
    }

    #[test]
    fn audits_borrow_first_str_param_gift_program_at_10000_bps() {
        let src = r#"
            module audit.borrow_str;

            fn price_with_tier(tier: String, base: Int, fee: Int) -> Int {
                if tier == "vip" {
                    base +? fee
                } else {
                    base *? 2 +? fee
                }
            }
        "#;

        let built = spine_build_source("audit_borrow_str", "borrow_str.gift", src)
            .expect("borrow-first Str program must compile");
        assert!(
            built
                .rust_artifact
                .lib_rs
                .contains("pub fn price_with_tier(tier: &str, base: i128, fee: i128) -> i128")
        );

        let report = compile_and_audit_gift_quality("audit_borrow_str", "borrow_str.gift", src)
            .expect("borrow-first Str program must audit");
        assert_eq!(report.quality_score_bps, 10_000);
        assert!(report.zero_heap_alloc_on_hot_path);
        assert!(report.violations.is_empty());

        // Synthetic non-borrow-first `String` parameter must be flagged.
        let owned_str_artifact = make_synthetic_artifact(
            "#![forbid(unsafe_code)]\npub fn bad_str(tier: String) -> usize { tier.len() }\n",
            &clean_release_cargo_toml(),
        );
        let bad_report = audit_emitted_rust_artifact(&owned_str_artifact, false);
        assert!(!bad_report.zero_heap_alloc_on_hot_path);
        assert_eq!(bad_report.quality_score_bps, 8_750);
        assert!(
            bad_report
                .violations
                .iter()
                .any(|v| v.contains("non-borrow-first owned `String` parameter"))
        );
    }

    #[test]
    fn audits_design_state_machine_with_align64_at_10000_bps() {
        let src = r#"
            design Vault {
                state from_bal: Int = 100;
                state to_bal: Int = 0;

                on Transfer(amt: Int) when from_bal >= amt {
                    from_bal = from_bal -? amt;
                    to_bal = to_bal +? amt;
                }

                spec conserves from_bal + to_bal;
            }
        "#;

        let report = compile_and_audit_gift_quality("audit_vault_sm", "vault.gift", src)
            .expect("verified conserving design must compile and audit");

        assert!(report.cache_line_aligned_designs);
        assert!(report.forbid_unsafe_present);
        assert!(report.release_profile_lto_fat);
        assert_eq!(report.quality_score_bps, 10_000);
        assert!(
            report.violations.is_empty(),
            "violations: {:?}",
            report.violations
        );

        // Single-writer `#[repr(C)]` design without blind `#[repr(align(64))]` must PASS.
        let single_writer_design = make_synthetic_artifact(
            "#![forbid(unsafe_code)]\n#[repr(C)]\npub struct VaultState { pub bal: i128 }\nimpl VaultState { pub fn step_in_place(&mut self) {} }\n",
            &clean_release_cargo_toml(),
        );
        let sw_report = audit_emitted_rust_artifact(&single_writer_design, true);
        assert!(sw_report.cache_line_aligned_designs);
        assert_eq!(sw_report.quality_score_bps, 10_000);
        assert!(sw_report.violations.is_empty());

        // Explicit multi-core opt-in `#[repr(C)] #[repr(align(64))]` must also PASS.
        let aligned_design = make_synthetic_artifact(
            "#![forbid(unsafe_code)]\n#[repr(C)]\n#[repr(align(64))]\npub struct VaultState { pub bal: i128 }\nimpl VaultState { pub fn step_in_place(&mut self) {} }\n",
            &clean_release_cargo_toml(),
        );
        let aligned_report = audit_emitted_rust_artifact(&aligned_design, true);
        assert!(aligned_report.cache_line_aligned_designs);
        assert_eq!(aligned_report.quality_score_bps, 10_000);

        // Synthetic design missing `#[repr(C)]` must fail layout check.
        let missing_repr_c = make_synthetic_artifact(
            "#![forbid(unsafe_code)]\npub struct VaultState { pub bal: i128 }\nimpl VaultState { pub fn step_in_place(&mut self) {} }\n",
            &clean_release_cargo_toml(),
        );
        let bad_report = audit_emitted_rust_artifact(&missing_repr_c, true);
        assert!(!bad_report.cache_line_aligned_designs);
        assert_eq!(bad_report.quality_score_bps, 8_750);
        assert!(
            bad_report
                .violations
                .iter()
                .any(|v| v.contains("#[repr(C)]"))
        );
    }

    #[test]
    fn catches_synthetic_box_vec_alloc_and_redundant_clone() {
        let bad_lib = r#"
            #![forbid(unsafe_code)]
            pub fn leaky(x: &str) -> usize {
                let boxed = Box::new(42_i128);
                let mut items: Vec<i128> = Vec::new();
                items.push(*boxed);
                let dup = x.clone();
                items.len() + dup.len()
            }
        "#;

        let artifact = make_synthetic_artifact(bad_lib, &clean_release_cargo_toml());
        let report = audit_emitted_rust_artifact(&artifact, false);

        assert!(!report.zero_heap_alloc_on_hot_path);
        assert!(!report.zero_redundant_clones);
        assert!(report.forbid_unsafe_present);
        assert!(report.zero_unsafe_blocks);
        assert!(report.zero_dyn_dispatch);
        assert!(report.zero_nondeterministic_hash);
        assert_eq!(report.quality_score_bps, 7_500);
        assert!(report.violations.iter().any(|v| v.contains("Box::new")));
        assert!(report.violations.iter().any(|v| v.contains("Vec::new")));
        assert!(report.violations.iter().any(|v| v.contains(".clone()")));
    }

    #[test]
    fn catches_synthetic_dyn_dispatch_and_hashmap() {
        let bad_lib = r#"
            #![forbid(unsafe_code)]
            use std::collections::HashMap;

            pub trait Handler {
                fn handle(&self) -> u64;
            }

            pub fn dispatch(h: &dyn Handler) -> usize {
                let map: HashMap<u64, u64> = HashMap::default();
                let _ = h.handle();
                map.len()
            }
        "#;

        let artifact = make_synthetic_artifact(bad_lib, &clean_release_cargo_toml());
        let report = audit_emitted_rust_artifact(&artifact, false);

        assert!(!report.zero_dyn_dispatch);
        assert!(!report.zero_nondeterministic_hash);
        assert!(report.forbid_unsafe_present);
        assert!(report.zero_unsafe_blocks);
        assert_eq!(report.quality_score_bps, 7_500);
        assert!(report.violations.iter().any(|v| v.contains("`dyn`")));
        assert!(report.violations.iter().any(|v| v.contains("HashMap")));
    }

    #[test]
    fn catches_missing_forbid_unsafe_unsafe_block_and_weak_release_profile() {
        let bad_lib = r#"
            pub fn risky(x: i128) -> i128 {
                unsafe { x }
            }
        "#;
        let weak_cargo_toml = r#"
            [package]
            name = "weak_profile"
            version = "0.1.0"
            edition = "2024"

            [profile.release]
            opt-level = 2
            lto = "thin"
            codegen-units = 16
        "#;

        let artifact = make_synthetic_artifact(bad_lib, weak_cargo_toml);
        let report = audit_emitted_rust_artifact(&artifact, false);

        assert!(!report.forbid_unsafe_present);
        assert!(!report.zero_unsafe_blocks);
        assert!(!report.release_profile_lto_fat);
        assert_eq!(report.quality_score_bps, 6_250);
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.contains("#![forbid(unsafe_code)]"))
        );
        assert!(report.violations.iter().any(|v| v.contains("`unsafe`")));
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.contains("opt-level = 3"))
        );
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.contains("lto = \"fat\""))
        );
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.contains("codegen-units = 1"))
        );
    }

    #[test]
    fn ignores_forbidden_tokens_in_comments_and_string_literals() {
        let clean_with_docs = r#"
            #![forbid(unsafe_code)]
            //! Guarantees: zero HashMap/HashSet, zero Box::new, zero dyn dispatch, zero unsafe.
            /* Block comment mentioning Vec::new, .clone(), and HashSet. */

            pub fn label_code(name: &str) -> usize {
                let tag = "HashMap Box::new dyn unsafe .clone()";
                name.len() + tag.len()
            }
        "#;

        let artifact = make_synthetic_artifact(clean_with_docs, &clean_release_cargo_toml());
        let report = audit_emitted_rust_artifact(&artifact, false);

        assert_eq!(report.quality_score_bps, 10_000);
        assert!(
            report.violations.is_empty(),
            "violations: {:?}",
            report.violations
        );
    }
}
