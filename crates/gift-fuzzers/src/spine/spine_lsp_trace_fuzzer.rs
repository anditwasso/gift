// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Deterministic `SplitMix64`-Driven LSP Traceability, Bidirectional Source Map
//! (`TraceabilityIndex`), Diagnostic Span, Zero-Jargon Policy, and `GFTSPAN1`
//! Binary Wire Span Table Fuzzer.
//!
//! Stress-tests:
//!
//!   **LSP Document Sync / Traceability & Bidirectional Lookups**:
//!    Runs [`gift_v1_frontend::source_map_traceability::TraceabilityIndex::build_from_sources`]
//!    and [`gift_v1_frontend::spine_driver::spine_check_source`] on every generated valid and
//!    invalid `.gift` source, verifying zero panics, zero banned academic jargon
//!    leaks ([`gift_v1_frontend::diagnostics_constitution::contains_banned_jargon`]), valid
//!    1-based line/column coordinates strictly within `1..=max_line`, byte bounds
//!    `start_byte <= end_byte <= source.len()`, bidirectional node/symbol/proof
//!    lookups, `impact_radius` coverage, and deterministic JSON serialization.
//!
//!   **`GFTSPAN1` Binary Span Table Fidelity (Valid Cases)**:
//!    Packages every valid `.gift` case through
//!    [`gift_v1_frontend::spine_wire_bundle_emitter::build_and_package_wire_bundle`], decodes
//!    the `GFTSPAN1` binary table via [`gift_v1_frontend::wire_contracts::decode_gftspan1`],
//!    verifies byte-exact re-encode roundtrip equality, checks every `SpanRecord`
//!    invariant (`start_byte <= end_byte`, `end_byte <= source.len()`, `line >= 1`,
//!    `line <= max_line`, `col >= 1`), and asserts full anchor parity with
//!    `TraceabilityIndex`.
//!
//!   **Diagnostic Span Accuracy (Invalid Cases)**:
//!    Verifies that every [`gift_v1_frontend::spine_driver::UnifiedDiagnostic`] emitted by
//!    `spine_check_source` for invalid `.gift` programs satisfies
//!    `1 <= d.line && d.line <= max_line`, `d.col >= 1`, `!d.code.is_empty()`,
//!    `!d.derivation.is_empty()`, `!d.fix_hint.is_empty()`, and zero banned
//!    academic jargon leaks.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules only
//!
//!   Strictly deterministic `SplitMix64` PRNG and `BTreeMap` / `BTreeSet`
//!
//!   Rust 2024 edition compliant

use crate::combinatorial_fuzzer::{GeneratedGiftCase, SplitMix64, generate_combinatorial_corpus};
use gift_v1_frontend::diagnostics_constitution::contains_banned_jargon;
use gift_v1_frontend::source_map_traceability::{GFC1_FORMAT_TAG, GFTSPAN1_FORMAT_TAG, TraceabilityIndex};
use gift_v1_frontend::spine_driver::{UnifiedDiagnostic, spine_check_source};
use gift_v1_frontend::spine_wire_bundle_emitter::build_and_package_wire_bundle;
use gift_v1_frontend::wire_contracts::{GFTSPAN1_MAGIC, GFTSPAN1_VERSION, SpanRecord, decode_gftspan1};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

// ============================================================================
// Public Fuzzer Report & Entry Point
// ============================================================================

/// Aggregate verification report produced by [`run_lsp_and_gftspan1_trace_fuzzer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspTraceFuzzReport {
    pub total_cases: usize,
    pub valid_trace_bundles_verified: usize,
    pub invalid_diagnostic_spans_verified: usize,
    pub total_gftspan1_records_checked: usize,
    pub zero_out_of_bounds_spans: bool,
    pub panics_caught: usize,
    pub failures: Vec<String>,
}

/// Stress-tests bidirectional source-map traceability (`TraceabilityIndex`),
/// single-spine diagnostics (`spine_check_source`), zero-jargon enforcement,
/// and `GFTSPAN1` wire span table fidelity across `count` deterministically
/// generated valid and invalid `.gift` programs.
pub fn run_lsp_and_gftspan1_trace_fuzzer(base_seed: u64, count: usize) -> LspTraceFuzzReport {
    let mut report = LspTraceFuzzReport {
        total_cases: count,
        valid_trace_bundles_verified: 0,
        invalid_diagnostic_spans_verified: 0,
        total_gftspan1_records_checked: 0,
        zero_out_of_bounds_spans: true,
        panics_caught: 0,
        failures: Vec::new(),
    };

    if count == 0 {
        return report;
    }

    let cases = build_lsp_trace_corpus(base_seed, count);

    for (idx, case) in cases.iter().enumerate() {
        let file_name = format!("lsp_trace_case_{idx}.gift");
        let crate_name = format!("lsp_trace_case_{idx}");
        let source = &case.source;
        let max_line = source_line_count(source);

        let outcome = catch_unwind(AssertUnwindSafe(|| {
            verify_single_case(idx, &crate_name, &file_name, case, max_line)
        }));

        match outcome {
            Ok(case_result) => {
                if !case_result.all_spans_in_bounds {
                    report.zero_out_of_bounds_spans = false;
                }
                report.total_gftspan1_records_checked += case_result.gftspan1_records_checked;

                if case_result.failures.is_empty() {
                    if case.expect_valid {
                        report.valid_trace_bundles_verified += 1;
                    } else {
                        report.invalid_diagnostic_spans_verified += 1;
                    }
                } else {
                    report.failures.extend(case_result.failures);
                }
            }
            Err(payload) => {
                report.panics_caught += 1;
                let panic_msg = extract_panic_message(payload);
                report.failures.push(format!(
                    "case {idx} (seed={}, label={}) panicked: {panic_msg}",
                    case.seed, case.label
                ));
            }
        }
    }

    report
}

// ============================================================================
// Internal Corpus & Per-Case Verification Engine
// ============================================================================

#[derive(Debug, Clone)]
struct TraceFuzzCase {
    seed: u64,
    label: &'static str,
    expect_valid: bool,
    source: String,
}

#[derive(Debug, Default)]
struct SingleCaseOutcome {
    all_spans_in_bounds: bool,
    gftspan1_records_checked: usize,
    failures: Vec<String>,
}

const TRACE_LOWER_STEMS: [&str; 10] = [
    "alpha", "beta", "gamma", "delta", "epoch", "vault", "ledger", "quota", "nonce", "flux",
];

const TRACE_UPPER_STEMS: [&str; 8] = [
    "Vault", "Escrow", "Clearing", "Custody", "Relay", "Ledger", "Pocket", "Journal",
];

fn fresh_trace_lower(rng: &mut SplitMix64, used: &mut BTreeSet<String>, prefix: &str) -> String {
    loop {
        let stem = *rng.choose(&TRACE_LOWER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}_{stem}_{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

fn fresh_trace_upper(rng: &mut SplitMix64, used: &mut BTreeSet<String>, prefix: &str) -> String {
    loop {
        let stem = *rng.choose(&TRACE_UPPER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}{stem}{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

/// Generates a valid multi-declaration `.gift` program exercising all 6
/// `TraceabilityIndex` declaration kinds (`module`, `design`, `state`, `on`,
/// `spec`, `fn`) plus line and nested block comments containing decoy keywords.
fn generate_valid_multi_decl_trace_case(seed: u64, rng: &mut SplitMix64) -> TraceFuzzCase {
    let mut used = BTreeSet::new();
    let mod_leaf = fresh_trace_lower(rng, &mut used, "mod");
    let spec_name = fresh_trace_lower(rng, &mut used, "law");
    let design_name = fresh_trace_upper(rng, &mut used, "Vault");
    let s1 = fresh_trace_lower(rng, &mut used, "hot");
    let s2 = fresh_trace_lower(rng, &mut used, "cold");
    let cmd_name = fresh_trace_upper(rng, &mut used, "Move");
    let amt_param = fresh_trace_lower(rng, &mut used, "amt");
    let helper_fn = fresh_trace_lower(rng, &mut used, "settle");
    let p_a = fresh_trace_lower(rng, &mut used, "src");
    let p_b = fresh_trace_lower(rng, &mut used, "dst");

    let init1 = rng.range_i128(120, 950);
    let init2 = rng.range_i128(80, 950);

    let source = format!(
        "module trace.{mod_leaf};\n\
         // fn decoy_in_line_comment(x: Int) -> Int {{ x }}\n\
         /* design DecoyBlock {{ /* nested comment */ state decoy: Int = 0; }} */\n\
         spec conserves {spec_name}(a: Int, b: Int, amt: Int);\n\n\
         design {design_name} {{\n\
         \x20   state {s1}: Int = {init1};\n\
         \x20   state {s2}: Int = {init2};\n\
         \x20   on {cmd_name}({amt_param}: Int) when {s1} >= {amt_param} {{\n\
         \x20       {s1} = {s1} -? {amt_param};\n\
         \x20       {s2} = {s2} +? {amt_param};\n\
         \x20   }}\n\
         \x20   spec conserves {s1} + {s2};\n\
         }}\n\n\
         fn {helper_fn}({p_a}: Int, {p_b}: Int) -> Int {{\n\
         \x20   {p_a} +? {p_b}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {helper_fn}({init1}, {init2})\n\
         }}\n"
    );

    TraceFuzzCase {
        seed,
        label: "ValidMultiDeclTrace",
        expect_valid: true,
        source,
    }
}

/// Generates an invalid `.gift` design with a missing non-negativity guard so
/// Stage 5 Wall 2 verification emits `E-VER-NONNEG-VIOLATED` with a concrete witness.
fn generate_invalid_leaking_vault_case(seed: u64, rng: &mut SplitMix64) -> TraceFuzzCase {
    let mut used = BTreeSet::new();
    let design_name = fresh_trace_upper(rng, &mut used, "WeakVault");
    let s1 = fresh_trace_lower(rng, &mut used, "from_bal");
    let s2 = fresh_trace_lower(rng, &mut used, "to_bal");
    let cmd_name = fresh_trace_upper(rng, &mut used, "Transfer");
    let amt_param = fresh_trace_lower(rng, &mut used, "amt");
    let init1 = rng.range_i128(50, 500);
    let init2 = rng.range_i128(0, 100);

    let source = format!(
        "design {design_name} {{\n\
         \x20   state {s1}: Int = {init1};\n\
         \x20   state {s2}: Int = {init2};\n\
         \x20   on {cmd_name}({amt_param}: Int) when {amt_param} >= 0 {{\n\
         \x20       {s1} = {s1} -? {amt_param};\n\
         \x20       {s2} = {s2} +? {amt_param};\n\
         \x20   }}\n\
         \x20   spec conserves {s1} + {s2};\n\
         }}\n\n\
         fn main() -> Int {{ {init1} }}\n"
    );

    TraceFuzzCase {
        seed,
        label: "InvalidLeakingVaultDesign",
        expect_valid: false,
        source,
    }
}

/// Builds a deterministic corpus combining all 10 categories from
/// [`generate_combinatorial_corpus`] with dedicated traceability-rich valid
/// multi-declaration programs and Stage 5 Wall 2 invalid designs.
fn build_lsp_trace_corpus(base_seed: u64, count: usize) -> Vec<TraceFuzzCase> {
    let base_corpus: Vec<GeneratedGiftCase> = generate_combinatorial_corpus(base_seed, count);
    let mut aux_rng = SplitMix64::new(base_seed ^ 0x517C_C1B7_2722_0A95);
    let mut cases = Vec::with_capacity(count);

    for (idx, base) in base_corpus.into_iter().enumerate() {
        // Interleave dedicated traceability-rich valid and Stage-5 invalid cases
        // every 12th slot while preserving all 10 combinatorial categories.
        match idx % 12 {
            10 => {
                let seed = aux_rng.next_u64();
                let mut case_rng = SplitMix64::new(seed);
                cases.push(generate_valid_multi_decl_trace_case(seed, &mut case_rng));
            }
            11 => {
                let seed = aux_rng.next_u64();
                let mut case_rng = SplitMix64::new(seed);
                cases.push(generate_invalid_leaking_vault_case(seed, &mut case_rng));
            }
            _ => {
                cases.push(TraceFuzzCase {
                    seed: base.seed,
                    label: if base.expect_valid {
                        "CombinatorialValid"
                    } else {
                        "CombinatorialInvalid"
                    },
                    expect_valid: base.expect_valid,
                    source: base.source,
                });
            }
        }
    }

    cases
}

fn source_line_count(source: &str) -> usize {
    source.lines().count().max(1)
}

fn verify_single_case(
    idx: usize,
    crate_name: &str,
    file_name: &str,
    case: &TraceFuzzCase,
    max_line: usize,
) -> SingleCaseOutcome {
    let mut outcome = SingleCaseOutcome {
        all_spans_in_bounds: true,
        gftspan1_records_checked: 0,
        failures: Vec::new(),
    };

    // ------------------------------------------------------------------------
    // 1. Bidirectional Source Map Traceability (LSP Symbol / Hover / Impact)
    // ------------------------------------------------------------------------
    let mut files = BTreeMap::new();
    files.insert(file_name.to_string(), case.source.clone());
    let trace_index = TraceabilityIndex::build_from_sources(&files);

    verify_traceability_index(idx, file_name, case, max_line, &trace_index, &mut outcome);

    // ------------------------------------------------------------------------
    // 2. Unified Spine Diagnostic Sync (`spine_check_source`)
    // ------------------------------------------------------------------------
    let check_res = spine_check_source(file_name, &case.source);

    if case.expect_valid {
        match check_res {
            Ok(_) => {}
            Err(diags) => {
                // Still audit any unexpectedly emitted diagnostics for span/jargon compliance.
                verify_diagnostics(idx, case, max_line, &diags, &mut outcome);
                outcome.failures.push(format!(
                    "case {idx} (seed={}, label={}) expected valid program to pass spine_check_source, got {} diagnostic(s): {}",
                    case.seed,
                    case.label,
                    diags.len(),
                    diags
                        .first()
                        .map(|d| format!("{}: {}", d.code, d.message))
                        .unwrap_or_default()
                ));
                return outcome;
            }
        }

        // --------------------------------------------------------------------
        // 3. GFTSPAN1 Binary Span Table Packaging & Byte-Exact Roundtrip
        // --------------------------------------------------------------------
        match build_and_package_wire_bundle(crate_name, file_name, &case.source) {
            Ok(bundle) => {
                if !bundle.roundtrip_verified || !bundle.verify_roundtrip() {
                    outcome.failures.push(format!(
                        "case {idx} (seed={}) wire bundle failed verify_roundtrip()",
                        case.seed
                    ));
                }

                if !bundle.gftspan1_bytes.starts_with(GFTSPAN1_MAGIC) {
                    outcome.failures.push(format!(
                        "case {idx} (seed={}) GFTSPAN1 payload missing magic header",
                        case.seed
                    ));
                }

                match decode_gftspan1(&bundle.gftspan1_bytes) {
                    Ok(span_table) => {
                        if span_table.version != GFTSPAN1_VERSION {
                            outcome.failures.push(format!(
                                "case {idx} (seed={}) unexpected GFTSPAN1 version {}",
                                case.seed, span_table.version
                            ));
                        }

                        match span_table.encode_gftspan1() {
                            Ok(reencoded) if reencoded == bundle.gftspan1_bytes => {}
                            Ok(_) => {
                                outcome.failures.push(format!(
                                    "case {idx} (seed={}) GFTSPAN1 re-encoded bytes did not match original payload",
                                    case.seed
                                ));
                            }
                            Err(err) => {
                                outcome.failures.push(format!(
                                    "case {idx} (seed={}) GFTSPAN1 re-encode failed: {err}",
                                    case.seed
                                ));
                            }
                        }

                        if span_table.entries.is_empty() {
                            outcome.failures.push(format!(
                                "case {idx} (seed={}) valid program produced an empty GFTSPAN1 span table",
                                case.seed
                            ));
                        }

                        let mut decoded_set: BTreeSet<SpanRecord> = BTreeSet::new();
                        for rec in &span_table.entries {
                            outcome.gftspan1_records_checked += 1;
                            decoded_set.insert(*rec);

                            let start = rec.start_byte as usize;
                            let end = rec.end_byte as usize;
                            let line = rec.line as usize;
                            let col = rec.col as usize;

                            if start > end
                                || end > case.source.len()
                                || line < 1
                                || line > max_line
                                || col < 1
                            {
                                outcome.all_spans_in_bounds = false;
                                outcome.failures.push(format!(
                                    "case {idx} (seed={}) out-of-bounds GFTSPAN1 record: start={start}, end={end}, source_len={}, line={line}, max_line={max_line}, col={col}",
                                    case.seed,
                                    case.source.len()
                                ));
                            }
                        }

                        // Cross-verify every TraceabilityIndex anchor is present in GFTSPAN1.
                        for entry in &trace_index.entries {
                            let expected = SpanRecord {
                                file_id: 0,
                                start_byte: u32::try_from(entry.anchor.start_byte)
                                    .unwrap_or(u32::MAX),
                                end_byte: u32::try_from(entry.anchor.end_byte).unwrap_or(u32::MAX),
                                line: u32::try_from(entry.anchor.line).unwrap_or(u32::MAX),
                                col: u32::try_from(entry.anchor.col).unwrap_or(u32::MAX),
                            };
                            if !decoded_set.contains(&expected) {
                                outcome.failures.push(format!(
                                    "case {idx} (seed={}) TraceabilityIndex anchor for symbol `{}` missing from decoded GFTSPAN1 table",
                                    case.seed, entry.symbol
                                ));
                            }
                        }
                    }
                    Err(err) => {
                        outcome.failures.push(format!(
                            "case {idx} (seed={}) decode_gftspan1 failed: {err}",
                            case.seed
                        ));
                    }
                }
            }
            Err(diags) => {
                verify_diagnostics(idx, case, max_line, &diags, &mut outcome);
                outcome.failures.push(format!(
                    "case {idx} (seed={}, label={}) expected valid wire bundle, got {} error(s)",
                    case.seed,
                    case.label,
                    diags.len()
                ));
            }
        }
    } else {
        // --------------------------------------------------------------------
        // 4. Invalid Case Diagnostic Span & Proof-Grade Field Verification
        // --------------------------------------------------------------------
        match check_res {
            Ok(_) => {
                outcome.failures.push(format!(
                    "case {idx} (seed={}, label={}) expected invalid program to fail spine_check_source, but it succeeded",
                    case.seed, case.label
                ));
            }
            Err(diags) => {
                if diags.is_empty() {
                    outcome.failures.push(format!(
                        "case {idx} (seed={}, label={}) returned Err with zero diagnostics",
                        case.seed, case.label
                    ));
                } else {
                    verify_diagnostics(idx, case, max_line, &diags, &mut outcome);
                }
            }
        }
    }

    outcome
}

fn verify_traceability_index(
    idx: usize,
    file_name: &str,
    case: &TraceFuzzCase,
    max_line: usize,
    trace_index: &TraceabilityIndex,
    outcome: &mut SingleCaseOutcome,
) {
    for entry in &trace_index.entries {
        if entry.anchor.file != file_name {
            outcome.failures.push(format!(
                "case {idx} (seed={}) trace entry file mismatch: got `{}`, expected `{file_name}`",
                case.seed, entry.anchor.file
            ));
        }

        let a = &entry.anchor;
        if a.line < 1
            || a.line > max_line
            || a.col < 1
            || a.start_byte > a.end_byte
            || a.end_byte > case.source.len()
        {
            outcome.all_spans_in_bounds = false;
            outcome.failures.push(format!(
                "case {idx} (seed={}) out-of-bounds TraceabilityIndex anchor for `{}`: line={}/{max_line}, col={}, bytes={}..{}/{}",
                case.seed,
                entry.symbol,
                a.line,
                a.col,
                a.start_byte,
                a.end_byte,
                case.source.len()
            ));
        }

        // Bidirectional node lookup
        match trace_index.lookup_by_node(&entry.diagram_id, &entry.node_id) {
            Some(found) if found == entry => {}
            _ => {
                outcome.failures.push(format!(
                    "case {idx} (seed={}) lookup_by_node(`{}`, `{}`) failed to roundtrip",
                    case.seed, entry.diagram_id, entry.node_id
                ));
            }
        }

        // Symbol lookup
        let by_sym = trace_index.lookup_by_symbol(&entry.symbol);
        if !by_sym.contains(&entry) {
            outcome.failures.push(format!(
                "case {idx} (seed={}) lookup_by_symbol(`{}`) missing entry",
                case.seed, entry.symbol
            ));
        }

        // Proof step lookup (when present)
        if let Some(proof_id) = entry.proof_step_id.as_deref() {
            let by_proof = trace_index.lookup_by_proof_step(proof_id);
            if !by_proof.contains(&entry) {
                outcome.failures.push(format!(
                    "case {idx} (seed={}) lookup_by_proof_step(`{proof_id}`) missing entry",
                    case.seed
                ));
            }
        }

        // Impact radius at declaration start line must include this entry's diagram and proof ID
        let impacted = trace_index.impact_radius(file_name, a.line);
        if !impacted.contains(&entry.diagram_id) {
            outcome.failures.push(format!(
                "case {idx} (seed={}) impact_radius({file_name}, {}) missing diagram `{}`",
                case.seed, a.line, entry.diagram_id
            ));
        }
        if let Some(proof_id) = entry.proof_step_id.as_deref()
            && !impacted.contains(proof_id)
        {
            outcome.failures.push(format!(
                    "case {idx} (seed={}) impact_radius({file_name}, {}) missing proof step `{proof_id}`",
                    case.seed, a.line
                ));
        }
    }

    // Verify deterministic JSON serialization contract
    let json = trace_index.to_json();
    if !json.starts_with('{')
        || !json.ends_with('}')
        || !json.contains(GFTSPAN1_FORMAT_TAG)
        || !json.contains(GFC1_FORMAT_TAG)
    {
        outcome.failures.push(format!(
            "case {idx} (seed={}) TraceabilityIndex::to_json() failed structural validation",
            case.seed
        ));
    }
}

fn verify_diagnostics(
    idx: usize,
    case: &TraceFuzzCase,
    max_line: usize,
    diags: &[UnifiedDiagnostic],
    outcome: &mut SingleCaseOutcome,
) {
    for (d_idx, d) in diags.iter().enumerate() {
        if d.line < 1 || d.line > max_line || d.col < 1 {
            outcome.all_spans_in_bounds = false;
            outcome.failures.push(format!(
                "case {idx} (seed={}) diag[{d_idx}] (`{}`) has out-of-bounds span line={}/{max_line}, col={}",
                case.seed, d.code, d.line, d.col
            ));
        }

        if d.code.is_empty() {
            outcome.failures.push(format!(
                "case {idx} (seed={}) diag[{d_idx}] has empty diagnostic code",
                case.seed
            ));
        }

        if d.derivation.is_empty() {
            outcome.failures.push(format!(
                "case {idx} (seed={}) diag[{d_idx}] (`{}`) has empty derivation chain",
                case.seed, d.code
            ));
        }

        if d.fix_hint.is_empty() {
            outcome.failures.push(format!(
                "case {idx} (seed={}) diag[{d_idx}] (`{}`) has empty fix_hint",
                case.seed, d.code
            ));
        }

        if let Some(term) = contains_banned_jargon(&d.message) {
            outcome.failures.push(format!(
                "case {idx} (seed={}) diag[{d_idx}] (`{}`) leaked banned jargon `{term}` in message",
                case.seed, d.code
            ));
        }

        if let Some(term) = contains_banned_jargon(&d.fix_hint) {
            outcome.failures.push(format!(
                "case {idx} (seed={}) diag[{d_idx}] (`{}`) leaked banned jargon `{term}` in fix_hint",
                case.seed, d.code
            ));
        }

        for (step_idx, step) in d.derivation.iter().enumerate() {
            if let Some(term) = contains_banned_jargon(step) {
                outcome.failures.push(format!(
                    "case {idx} (seed={}) diag[{d_idx}] (`{}`) leaked banned jargon `{term}` in derivation[{step_idx}]",
                    case.seed, d.code
                ));
            }
        }

        if let Some(witness) = d.witness.as_deref()
            && let Some(term) = contains_banned_jargon(witness)
        {
            outcome.failures.push(format!(
                    "case {idx} (seed={}) diag[{d_idx}] (`{}`) leaked banned jargon `{term}` in witness",
                    case.seed, d.code
                ));
        }

        let rendered = d.render_human();
        if rendered.is_empty() || !rendered.contains(&d.code) {
            outcome.failures.push(format!(
                "case {idx} (seed={}) diag[{d_idx}] (`{}`) failed render_human() check",
                case.seed, d.code
            ));
        }
    }
}

fn extract_panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzz_smoke_8_cases_zero_panics_and_zero_out_of_bounds_spans() {
        let report = run_lsp_and_gftspan1_trace_fuzzer(0x61F7_15B0_2026_0250, 8);

        assert_eq!(report.total_cases, 8);
        assert!(
            report.zero_out_of_bounds_spans,
            "expected zero out-of-bounds spans, failures: {:?}",
            report.failures
        );
        assert_eq!(
            report.panics_caught, 0,
            "expected zero panics, failures: {:?}",
            report.failures
        );
        assert!(
            report.failures.is_empty(),
            "expected zero failures across 8 smoke cases, got: {:?}",
            report.failures
        );
        assert!(report.valid_trace_bundles_verified > 0);
        assert!(report.invalid_diagnostic_spans_verified > 0);
        assert_eq!(
            report.valid_trace_bundles_verified + report.invalid_diagnostic_spans_verified,
            8
        );
        assert!(
            report.total_gftspan1_records_checked >= report.valid_trace_bundles_verified,
            "expected at least one GFTSPAN1 record per valid bundle"
        );
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn fuzz_250_cases_zero_panics_and_zero_out_of_bounds_spans() {
        let report = run_lsp_and_gftspan1_trace_fuzzer(0x61F7_15B0_2026_0250, 250);

        assert_eq!(report.total_cases, 250);
        assert!(
            report.zero_out_of_bounds_spans,
            "expected zero out-of-bounds spans, failures: {:?}",
            report.failures
        );
        assert_eq!(
            report.panics_caught, 0,
            "expected zero panics, failures: {:?}",
            report.failures
        );
        assert!(
            report.failures.is_empty(),
            "expected zero failures across 250 cases, got: {:?}",
            report.failures
        );
        assert!(report.valid_trace_bundles_verified > 0);
        assert!(report.invalid_diagnostic_spans_verified > 0);
        assert_eq!(
            report.valid_trace_bundles_verified + report.invalid_diagnostic_spans_verified,
            250
        );
        assert!(
            report.total_gftspan1_records_checked >= report.valid_trace_bundles_verified,
            "expected at least one GFTSPAN1 record per valid bundle"
        );
    }

    #[test]
    fn fuzz_report_is_strictly_deterministic_for_identical_seeds() {
        let first = run_lsp_and_gftspan1_trace_fuzzer(0xDEAD_BEEF_CAFE_0042, 8);
        let second = run_lsp_and_gftspan1_trace_fuzzer(0xDEAD_BEEF_CAFE_0042, 8);

        assert_eq!(first, second);
        assert_eq!(first.total_cases, 8);
        assert!(first.zero_out_of_bounds_spans);
        assert_eq!(first.panics_caught, 0);
        assert!(first.failures.is_empty());
    }

    #[test]
    fn gftspan1_roundtrip_and_bidirectional_traceability_on_multi_decl_vault() {
        let mut rng = SplitMix64::new(0x00A1_B2C3_D4E5_F607);
        let case = generate_valid_multi_decl_trace_case(0x00A1_B2C3_D4E5_F607, &mut rng);
        let max_line = source_line_count(&case.source);

        let outcome =
            verify_single_case(0, "vault_trace_unit", "vault_trace.gift", &case, max_line);
        assert!(outcome.all_spans_in_bounds);
        assert!(
            outcome.failures.is_empty(),
            "unexpected failures: {:?}",
            outcome.failures
        );
        assert!(
            outcome.gftspan1_records_checked >= 6,
            "expected module + spec + design + 2 states + on + fn spans, got {}",
            outcome.gftspan1_records_checked
        );

        // Verify comment decoys are not indexed as declarations.
        let mut files = BTreeMap::new();
        files.insert("vault_trace.gift".to_string(), case.source);
        let index = TraceabilityIndex::build_from_sources(&files);
        assert!(
            index
                .entries
                .iter()
                .all(|e| !e.symbol.contains("decoy") && !e.symbol.contains("DecoyBlock")),
            "comment decoys must not appear in TraceabilityIndex"
        );
    }

    #[test]
    fn invalid_cases_emit_proof_grade_jargon_free_in_bounds_diagnostics() {
        let mut rng = SplitMix64::new(0xBAD0_C0DE_1337_9999);
        let leaking_vault = generate_invalid_leaking_vault_case(0xBAD0_C0DE_1337_9999, &mut rng);
        let max_line = source_line_count(&leaking_vault.source);

        let outcome = verify_single_case(
            0,
            "leaking_vault_unit",
            "leaking_vault.gift",
            &leaking_vault,
            max_line,
        );
        assert!(outcome.all_spans_in_bounds);
        assert!(
            outcome.failures.is_empty(),
            "unexpected diagnostic validation failures: {:?}",
            outcome.failures
        );

        let diags = spine_check_source("leaking_vault.gift", &leaking_vault.source)
            .expect_err("leaking vault must fail Stage 5 verification");
        const ERR_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";
        assert!(
            diags
                .iter()
                .any(|d| d.code == ERR_VER_NONNEG_VIOLATED && d.witness.is_some()),
            "expected E-VER-NONNEG-VIOLATED with counterexample witness"
        );
    }

    #[test]
    fn zero_count_fuzz_run_returns_clean_empty_report() {
        let report = run_lsp_and_gftspan1_trace_fuzzer(0x1234_5678, 0);

        assert_eq!(report.total_cases, 0);
        assert_eq!(report.valid_trace_bundles_verified, 0);
        assert_eq!(report.invalid_diagnostic_spans_verified, 0);
        assert_eq!(report.total_gftspan1_records_checked, 0);
        assert!(report.zero_out_of_bounds_spans);
        assert_eq!(report.panics_caught, 0);
        assert!(report.failures.is_empty());
    }
}
