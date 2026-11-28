// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Final Rust-0 polishing, quality contract enforcement, and paradigm verification gates.

use super::SystemSpecIrSummary;
use crate::workspace_manifest::{Rust0ArchitectureLimits, Rust0MechanizationLimits};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// Runs the v2.4 final paradigm static gates and independent Wall 2 Rust-0 `.rs` AST verifier
/// directly inside the single-spine compiler driver (`SPEC-M4` / `G-17`).
pub fn verify_final_paradigm_and_rust0(
    rust0_source: &str,
    proof_dag: &gift_kernel_checker::GfcProofDag,
) -> Result<gift_kernel_checker::rust0_ast_verifier::Rust0VerificationReceipt, String> {
    let _ = crate::final_paradigm_checker::check_single_placeholder_arg(1);
    gift_kernel_checker::rust0_ast_verifier::verify_emitted_rust0_with_gfc1(
        rust0_source,
        None,
        proof_dag,
    )
    .map_err(|e| e.to_string())
}

/// Result of the mandatory Stage 6A-Post final emitted Rust-0 quality gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rust0QualityAudit {
    pub forbid_unsafe_present: bool,
    pub invariants_passed: usize,
    pub invariants_total: usize,
}

fn has_word(haystack: &str, word: &str) -> bool {
    let mut start = 0usize;
    let hb = haystack.as_bytes();
    while let Some(pos) = haystack[start..].find(word) {
        let abs = start + pos;
        let left_ok = abs == 0 || !(hb[abs - 1].is_ascii_alphanumeric() || hb[abs - 1] == b'_');
        let end = abs + word.len();
        let right_ok = end == hb.len() || !(hb[end].is_ascii_alphanumeric() || hb[end] == b'_');
        if left_ok && right_ok {
            return true;
        }
        start = abs + word.len();
    }
    false
}

fn has_explicit_non_static_lifetime(code_only: &str) -> bool {
    let bytes = code_only.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        if bytes[i] == b'''
            && let Some(&next) = bytes.get(i + 1)
            && (next.is_ascii_alphabetic() || next == b'_')
        {
            let mut end = i + 2;
            while end < len && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                end += 1;
            }
            if bytes.get(end) != Some(&b''') {
                let ident = &code_only[i + 1..end];
                if ident != "static" {
                    return true;
                }
            }
            i = end;
            continue;
        }
        i += 1;
    }
    false
}

/// Mandatory, non-bypassable Stage 6A-Post quality gate run on EVERY default-compiled
/// Rust-0 output before it is returned to callers or written to disk.
///
/// Enforces 11 hard final Rust-0 code quality invariants (aligned with Wall 2 and
/// `Gift68_TargetDerivedSyntaxQuotient.lean`):
///
///
///   `#![forbid(unsafe_code)]` header present
///
///   Zero `unsafe` blocks/functions
///
///   Zero `todo!(` / `unimplemented!(` / `panic!(` stubs
///
///   Zero `#[allow(` warning suppressions
///
///   Zero non-deterministic hash maps/sets
///
///   Zero `.unwrap()` / `.expect(` panic-prone calls
///
///   Zero `transmute` calls
///
///   Zero `.iter().find(` linear scans
///
///   Zero `async` / `await` constructs (`E-W2-ASYNC`)
///
///   Zero explicit non-`'static` lifetime annotations (`E-W2-LIFETIME`)
///
///   Balanced `()`, `[]`, `{}` delimiters
///
/// Final Stage 6A-Polish peephole & formatting pass run on every emitted Rust-0 module
/// before [`enforce_final_rust0_quality_contract`]:
///
///
///   Fuses redundant `.collect::<Vec<_>>().into_iter()` intermediate allocations (#2);
///
///   Eliminates trailing whitespace and collapses 3+ blank lines to clean `rustfmt` rhythm.
#[must_use]
pub fn polish_final_rust0_source(rust_source: &str) -> String {
    polish_final_rust0_source_with_limits(rust_source, &Rust0MechanizationLimits::default())
}

/// Final Stage 6A-Polish peephole & formatting pass governed by `limits`
/// (`[limits.rust0_mechanization]`), including policy-gated `const fn` promotion.
#[must_use]
pub fn polish_final_rust0_source_with_limits(
    rust_source: &str,
    limits: &Rust0MechanizationLimits,
) -> String {
    let step1 =
        crate::rust0_iter_fusion_emit::fuse_intermediate_vec_chains_in_rust0(rust_source)
            .rewritten_source;
    let empty_copy = std::collections::BTreeSet::new();
    let step2 =
        crate::rust0_borrow_elision::elide_redundant_clones_in_rust0(&step1, &empty_copy)
            .optimized_source;
    let step3 = crate::rust0_match_niche_emit::optimize_rust0_matches(&step2).optimized_source;
    let non_neg = crate::rust0_branchless_arith::infer_non_negative_vars_from_source(&step3);
    let step4 =
        crate::rust0_branchless_arith::apply_branchless_and_strength_pass(&step3, &non_neg)
            .rust_source;
    let step5 = crate::rust0_const_eval_emit::promote_eligible_fns_to_const_with_policy(
        &step4,
        limits.allow_private_const_fn_auto,
        limits.forbid_pub_const_fn_auto,
    )
    .rust_source;
    let mut step6 = String::with_capacity(step5.len());
    for line in step5.lines() {
        let trimmed = line.trim();
        let eligible = trimmed.ends_with(';')
            && trimmed.matches(';').count() == 1
            && !trimmed.starts_with("//")
            && !trimmed.starts_with("/*")
            && !trimmed.starts_with('*')
            && !trimmed.starts_with('#')
            && !trimmed.contains("//")
            && !trimmed.contains("/*")
            && !trimmed.contains('{')
            && !trimmed.contains('}')
            && (trimmed.starts_with("self.")
                || trimmed.starts_with("let ")
                || trimmed.starts_with("return "));
        if eligible {
            let hoisted = crate::rust0_lifetime_elision::hoist_two_phase_self_borrows(trimmed);
            if hoisted.was_hoisted {
                let indent_len = line.len().saturating_sub(line.trim_start().len());
                step6.push_str(&line[..indent_len]);
                step6.push_str(&hoisted.rewritten_stmt);
            } else {
                step6.push_str(line);
            }
        } else {
            step6.push_str(line);
        }
        step6.push('\n');
    }
    if !step5.ends_with('\n') && step6.ends_with('\n') {
        step6.pop();
    }
    crate::rust0_clippy_pedantic_gate::autofix_emitted_rust0_pedantic(&step6).fixed_source
}

pub fn enforce_final_rust0_quality_contract(
    rust_source: &str,
) -> Result<Rust0QualityAudit, Vec<String>> {
    enforce_final_rust0_quality_contract_with_limits(
        rust_source,
        &Rust0MechanizationLimits::default(),
    )
}

/// Mandatory Stage 6A-Post final emitted Rust-0 quality gate governed by `limits`
/// (`[limits.rust0_mechanization]`), including `forbid_blind_cacheline_align`.
pub fn enforce_final_rust0_quality_contract_with_limits(
    rust_source: &str,
    limits: &Rust0MechanizationLimits,
) -> Result<Rust0QualityAudit, Vec<String>> {
    let mut errs: Vec<String> = Vec::new();
    let forbid_unsafe_present = rust_source.contains("#![forbid(unsafe_code)]");
    if !forbid_unsafe_present {
        errs.push(
            "E-CGN-P1-UNSAFE: final emitted Rust-0 must enforce #![forbid(unsafe_code)]"
                .to_string(),
        );
    }

    let _speed_cost = crate::runtime_speed_model::estimate_rust0_speed_cost(rust_source);
    let code_only = crate::rust_lex::strip_rust_comments_and_strings(rust_source);
    if has_word(&code_only, "unsafe") {
        errs.push("E-CGN-P1-UNSAFE-BLOCK: final emitted Rust-0 contains `unsafe`".to_string());
    }
    if code_only.contains("todo!(")
        || code_only.contains("unimplemented!(")
        || code_only.contains("panic!(")
    {
        errs.push(
            "E-CGN-P1-INCOMPLETE-STUB: final emitted Rust-0 contains todo!/unimplemented!/panic!"
                .to_string(),
        );
    }
    if code_only.contains("#[allow(") {
        errs.push(
            "E-CGN-P1-SUPPRESSED-WARNING: final emitted Rust-0 contains #[allow(...)]".to_string(),
        );
    }
    if has_word(&code_only, "HashMap") || has_word(&code_only, "HashSet") {
        errs.push(
            "E-CGN-P1-NONDET-HASH: final emitted Rust-0 uses non-deterministic hash collections"
                .to_string(),
        );
    }
    if code_only.contains(".unwrap(") || code_only.contains(".expect(") {
        errs.push(
            "E-CGN-P1-UNWRAP-PANIC: final emitted Rust-0 contains panic-prone .unwrap()/.expect()"
                .to_string(),
        );
    }
    if has_word(&code_only, "transmute") {
        errs.push("E-CGN-P1-TRANSMUTE: final emitted Rust-0 contains transmute".to_string());
    }
    if code_only.contains(".iter().find(") {
        errs.push(
            "E-CGN-P1-LINEAR-SCAN: final emitted Rust-0 contains .iter().find() linear scan"
                .to_string(),
        );
    }
    if has_word(&code_only, "async") || has_word(&code_only, "await") {
        errs.push(
            "E-W2-ASYNC: final emitted Rust-0 contains forbidden `async`/`await` syntax"
                .to_string(),
        );
    }
    if has_explicit_non_static_lifetime(&code_only) {
        errs.push(
            "E-W2-LIFETIME: final emitted Rust-0 contains forbidden explicit lifetime annotation"
                .to_string(),
        );
    }

    let mut stack: Vec<char> = Vec::new();
    let mut balanced = true;
    for ch in code_only.chars() {
        match ch {
            '(' | '[' | '{' => stack.push(ch),
            ')' => {
                if stack.pop() != Some('(') {
                    balanced = false;
                    break;
                }
            }
            ']' => {
                if stack.pop() != Some('[') {
                    balanced = false;
                    break;
                }
            }
            '}' if stack.pop() != Some('{') => {
                balanced = false;
                break;
            }
            _ => {}
        }
    }
    if !balanced || !stack.is_empty() {
        errs.push(
            "E-CGN-P1-UNBALANCED-RUST: final emitted Rust-0 has unbalanced delimiters".to_string(),
        );
    }

    let mut invariants_total = 11usize;
    if limits.forbid_blind_cacheline_align {
        invariants_total += 1;
        let has_blind_align = code_only.lines().any(|line| {
            let compact: String = line.chars().filter(|c| *c != ' ' && *c != '	').collect();
            compact.contains("#[repr(align(64))]")
                || compact.contains("#[repr(align(128))]")
                || (compact.contains("#[repr(")
                    && (compact.contains("align(64)") || compact.contains("align(128)")))
        });
        if has_blind_align {
            errs.push(
                "E-CGN-P1-BLIND-ALIGN: final emitted Rust-0 contains forbidden blind cache-line alignment `#[repr(align(64/128))]`"
                    .to_string(),
            );
        }
    }

    let arch_errs =
        audit_rust0_architecture_compliance(rust_source, &Rust0ArchitectureLimits::default());
    invariants_total += 1;
    errs.extend(arch_errs);

    if !errs.is_empty() {
        return Err(errs);
    }
    Ok(Rust0QualityAudit {
        forbid_unsafe_present,
        invariants_passed: invariants_total,
        invariants_total,
    })
}

/// Audits emitted Zone A core Rust-0 source against `[limits.rust0_architecture]` guardrails.
///
/// When `limits.forbid_box_dyn_in_core` is enabled, rejects any `Box<dyn ...>` dynamic dispatch
/// token in emitted core code outside comments and string literals.
#[must_use]
pub fn audit_rust0_architecture_compliance(
    rust_source: &str,
    limits: &crate::workspace_manifest::Rust0ArchitectureLimits,
) -> Vec<String> {
    let mut errs = Vec::new();
    if limits.forbid_box_dyn_in_core {
        let code_only = crate::rust_lex::strip_rust_comments_and_strings(rust_source);
        let has_box_dyn = code_only.lines().any(|line| {
            let mut rest = line;
            while let Some(pos) = rest.find("Box") {
                let before_ok = pos == 0
                    || !(rest.as_bytes()[pos - 1].is_ascii_alphanumeric()
                        || rest.as_bytes()[pos - 1] == b'_');
                let after = rest[pos + 3..].trim_start();
                if before_ok
                    && let Some(after_lt) = after.strip_prefix('<')
                {
                    let inner = after_lt.trim_start();
                    if let Some(after_dyn) = inner.strip_prefix("dyn")
                        && after_dyn.starts_with(|c: char| c.is_ascii_whitespace())
                    {
                        return true;
                    }
                }
                rest = &rest[pos + 3..];
            }
            false
        });
        if has_box_dyn {
            errs.push(
                "E-CGN-P1-BOX-DYN-CORE: emitted Zone A core Rust-0 contains forbidden `Box<dyn ...>` dynamic dispatch"
                    .to_string(),
            );
        }
    }
    errs
}

/// Emits Stage 6A Rust-0 source while threading the Stage 5B proof-erasure and
/// zero-padding layout plan into both IR struct ordering and Rust-0 zero-overhead codegen.
pub(super) fn inject_system_spec_summary_header(rust_source: &str, summary: &SystemSpecIrSummary) -> String {
    let header_line = format!(
        "//! SystemSpecIR Summary: service=`{}`, zone_a_pure_core={}, zone_b_ports={}, schema_epoch={}, gates={}/{}, build_isolation={}, digest=`{}`",
        summary.service_name,
        summary.zone_a_pure_core,
        summary.zone_b_port_count,
        summary.schema_epoch,
        summary.gates_passed,
        summary.gates_evaluated,
        summary.build_isolation_compliant,
        summary.report_digest_sha256,
    );
    let mut out = String::with_capacity(rust_source.len().saturating_add(header_line.len() + 2));
    let mut inserted = false;
    for line in rust_source.lines() {
        let _ = writeln!(out, "{line}");
        if !inserted
            && (line.starts_with("//! Wall 2 Proof Erasure & Layout Plan:")
                || line.trim() == "#![forbid(unsafe_code)]")
            && line.starts_with("//! Wall 2 Proof Erasure & Layout Plan:")
        {
            let _ = writeln!(out, "{header_line}");
            inserted = true;
        }
    }
    if !inserted {
        let mut fallback =
            String::with_capacity(rust_source.len().saturating_add(header_line.len() + 2));
        let mut done = false;
        for line in rust_source.lines() {
            let _ = writeln!(fallback, "{line}");
            if !done && line.trim() == "#![forbid(unsafe_code)]" {
                let _ = writeln!(fallback, "{header_line}");
                done = true;
            }
        }
        if !done {
            let _ = writeln!(fallback, "{header_line}");
        }
        return fallback;
    }
    out
}
