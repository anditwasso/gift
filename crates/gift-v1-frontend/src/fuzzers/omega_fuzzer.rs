#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! 200-Case Gift Ω Combinatorial Fuzzer & Live `rustc -O3 -D warnings` vs
//! `gift-vm` 3-Way Oracle.
//!
//! Generates strictly valid **Gift Ω** programs (using ONLY Gift Ω's 12 frozen
//! keywords, zero `+?`/`-?`/`*?`/`/?`/`%?`, zero `let`/`var`, zero `: Int` /
//! `: String` annotations, zero `return`, zero `;`, zero `fn`/`design`/`spec`,
//! zero `perform`/`with`, zero `@`) across 4 orthogonal families:
//!
//! 1. **Family A (`PureArithChainedWhen`)**: Pure arithmetic (`+`, `-`, `*`, `/`, `%`),
//!    boolean logic (`&&`, `||`, `!`), chained inequalities (`lo < x <= hi`), and
//!    `when ... else when ... else:` rules checked against an exact independent Rust `i128` oracle.
//! 2. **Family B (`StringTierInference`)**: `String` tier classification
//!    (`tier == "vip"`, `tier != "blocked"`) with automatic `String` parameter inference
//!    and bit-exact `gift-vm` (`VmVal::Str`) vs Rust-0 parity.
//! 3. **Family C (`StatefulVaultLedgerDst`)**: Stateful `Vault` / `Ledger` entities
//!    (`always`, `keep`, `never`, guarded `pay(amt)` transitions) elaborated to canonical
//!    Gift v1.0 core and verified through Wall 2 + real multi-seed DST simulation via
//!    [`crate::spine_design_dst_verifier::verify_and_simulate_design_spine`].
//! 4. **Family D (`PortBindBoundary`)**: `port` + `bind` world-boundary programs
//!    (`Audit.tag(x)`) verified end-to-end with zero `perform` / `with` noise.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Strictly deterministic `SplitMix64` PRNG and `BTreeMap`/`BTreeSet` collections
//! - Zero `gen` keyword usage (Rust 2024 compliant)
//! - Zero compiler warnings under `rustc --edition 2024 -C opt-level=3 -D warnings`

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::combinatorial_fuzzer::SplitMix64;
use crate::omega_elaborator::{compile_and_run_omega, elaborate_omega_to_core};
use crate::spine_design_dst_verifier::verify_and_simulate_design_spine;
use crate::vm_full_compiler::VmVal;

/// Process-local monotonic counter guaranteeing collision-free temp directories
/// when multiple live `rustc` differential batches run concurrently.
static OMEGA_LIVE_RUSTC_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Default number of DST seeds per stateful Family C entity.
const FAMILY_C_DST_SEEDS: usize = 4;

/// Default number of DST steps per seed for stateful Family C entities.
const FAMILY_C_DST_STEPS: usize = 25;

/// Banned legacy tokens that must NEVER appear in generated Gift Ω programs.
const BANNED_LEGACY_WORDS: [&str; 24] = [
    "let", "var", "mut", "fn", "type", "class", "trait", "design", "spec", "effect", "handle",
    "impl", "module", "use", "return", "async", "await", "while", "loop", "unsafe", "null", "nil",
    "perform", "with",
];

/// Banned legacy symbol sequences that must NEVER appear in generated Gift Ω programs.
const BANNED_LEGACY_SYMBOLS: [&str; 9] = [
    "+?", "-?", "*?", "/?", "%?", ";", "@", ": Int", ": String",
];

// ============================================================================
// Public Types
// ============================================================================

/// The 4 orthogonal Gift Ω program families exercised by the combinatorial fuzzer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OmegaFamily {
    /// Family A: Pure arithmetic + chained inequalities + `when ... else:` rules.
    PureArithChainedWhen,
    /// Family B: `String` tier classification with automatic `String` parameter inference.
    StringTierInference,
    /// Family C: Stateful `Vault` / `Ledger` entities verified via Wall 2 + DST.
    StatefulVaultLedgerDst,
    /// Family D: `port` + `bind` world-boundary programs (`Audit.tag(x)`).
    PortBindBoundary,
}

impl OmegaFamily {
    /// Returns a concise human-readable label for diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::PureArithChainedWhen => "FamilyA_PureArith",
            Self::StringTierInference => "FamilyB_StringTier",
            Self::StatefulVaultLedgerDst => "FamilyC_StatefulVaultDst",
            Self::PortBindBoundary => "FamilyD_PortBind",
        }
    }
}

/// Expected oracle result for a generated Gift Ω program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OmegaExpectedVal {
    Int(i128),
    Str(String),
}

impl OmegaExpectedVal {
    /// Formats the expected value to match both `VmVal::Display` and native Rust-0 stdout.
    pub fn to_stdout_string(&self) -> String {
        match self {
            Self::Int(n) => n.to_string(),
            Self::Str(s) => s.clone(),
        }
    }

    /// Checks bit-exact equality against a `gift-vm` runtime value.
    pub fn matches_vm(&self, actual: &VmVal) -> bool {
        match (self, actual) {
            (Self::Int(expected), VmVal::Int(got)) => expected == got,
            (Self::Str(expected), VmVal::Str(got)) => expected == got,
            _ => false,
        }
    }
}

/// Metadata for a stateful Family C entity used to verify Wall 2 + DST and
/// exercise `step_in_place` without dead-code warnings during live `rustc` runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmegaEntityMeta {
    pub entity_name: String,
    pub init_buyer: i128,
    pub init_seller: i128,
    pub step_amt: i128,
    pub has_refund: bool,
}

/// A single deterministically generated Gift Ω fuzz test case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmegaFuzzCase {
    pub index: usize,
    pub seed: u64,
    pub family: OmegaFamily,
    pub source: String,
    pub expected: OmegaExpectedVal,
    pub entity_meta: Option<OmegaEntityMeta>,
}

/// Aggregated report returned by [`run_omega_combinatorial_fuzzer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmegaFuzzReport {
    pub total_cases: usize,
    pub passed_cases: usize,
    pub failed_cases: usize,
    pub live_rustc_verified: usize,
    pub dst_verified: usize,
    pub failures: Vec<String>,
}

// ============================================================================
// Gift Ω Hygiene Guard
// ============================================================================

/// Validates that a generated Gift Ω program contains ZERO banned legacy
/// keywords, symbols, or type annotations outside string literals.
pub fn verify_omega_surface_hygiene(source: &str) -> Result<(), String> {
    let stripped = strip_string_literals(source);
    for sym in BANNED_LEGACY_SYMBOLS {
        if stripped.contains(sym) {
            return Err(format!(
                "generated Gift Omega source contains forbidden symbol `{sym}`"
            ));
        }
    }

    let banned_set: BTreeSet<&str> = BANNED_LEGACY_WORDS.into_iter().collect();
    for word in stripped.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if !word.is_empty() && banned_set.contains(word) {
            return Err(format!(
                "generated Gift Omega source contains forbidden legacy keyword `{word}`"
            ));
        }
    }

    Ok(())
}

/// Replaces string literal contents with empty quotes so hygiene checks inspect code only.
fn strip_string_literals(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut in_str = false;
    let mut escaped = false;

    for ch in source.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
                out.push('"');
            }
        } else if ch == '"' {
            in_str = true;
            out.push('"');
        } else {
            out.push(ch);
        }
    }

    out
}

// ============================================================================
// Deterministic 4-Family Gift Ω Program Generators
// ============================================================================

/// Generates a deterministic corpus of `count` valid Gift Ω programs evenly
/// distributed across Families A, B, C, and D.
pub fn generate_omega_corpus(seed: u64, count: usize) -> Vec<OmegaFuzzCase> {
    let mut cases = Vec::with_capacity(count);
    for idx in 0..count {
        let case_seed = seed
            ^ ((idx as u64).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut rng = SplitMix64::new(case_seed);
        let case = match idx % 4 {
            0 => generate_family_a_pure_arith(idx, case_seed, &mut rng),
            1 => generate_family_b_string_tier(idx, case_seed, &mut rng),
            2 => generate_family_c_stateful_vault(idx, case_seed, &mut rng),
            _ => generate_family_d_port_bind(idx, case_seed, &mut rng),
        };
        cases.push(case);
    }
    cases
}

/// Family A: Pure arithmetic (`+`, `-`, `*`, `/`, `%`), boolean logic (`&&`, `||`, `!`),
/// chained inequalities (`lo < x <= hi` and variants), and `when ... else when ... else:`
/// rules paired with an exact independent Rust `i128` oracle.
fn generate_family_a_pure_arith(
    index: usize,
    seed: u64,
    rng: &mut SplitMix64,
) -> OmegaFuzzCase {
    let x = rng.range_i128(-80, 180);
    let lo = rng.range_i128(-40, 60);
    let hi = lo + rng.range_i128(10, 90);

    let add_k = rng.range_i128(1, 35);
    let sub_k = rng.range_i128(1, 25);
    let mul_k = rng.range_i128(2, 9);
    let div_k = rng.range_i128(2, 11);
    let mod_k = rng.range_i128(2, 13);
    let bonus = rng.range_i128(5, 50);
    let alt_thresh = rng.range_i128(-20, 80);

    // Choose one of 4 chained-inequality variants.
    let chain_variant = rng.next_usize(4);
    let (op_left, op_right, in_range_val) = match chain_variant {
        0 => ("<", "<=", lo < x && x <= hi),
        1 => ("<=", "<", lo <= x && x < hi),
        2 => ("<", "<", lo < x && x < hi),
        _ => ("<=", "<=", lo <= x && x <= hi),
    };

    // Exact independent Rust oracle evaluation.
    let sum_v = x + add_k;
    let diff_v = sum_v - sub_k;
    let prod_v = diff_v * mul_k;
    let quot_v = prod_v / div_k;
    let rem_v = prod_v % mod_k;

    let cond_outer = in_range_val && !(x == 0);
    let cond_inner = !in_range_val || (quot_v > alt_thresh && rem_v != 0);

    let expected_int = if cond_outer {
        quot_v + rem_v + bonus
    } else if cond_inner {
        prod_v - diff_v + add_k
    } else {
        sum_v + quot_v - rem_v
    };

    let rule_name = format!("eval_arith_{index}");
    let mut src = String::new();
    let _ = writeln!(src, "{rule_name}(x, lo, hi) =");
    let _ = writeln!(src, "  sum_v = x + {add_k}");
    let _ = writeln!(src, "  diff_v = sum_v - {sub_k}");
    let _ = writeln!(src, "  prod_v = diff_v * {mul_k}");
    let _ = writeln!(src, "  quot_v = prod_v / {div_k}");
    let _ = writeln!(src, "  rem_v = prod_v % {mod_k}");
    let _ = writeln!(src, "  in_range = lo {op_left} x {op_right} hi");
    let _ = writeln!(
        src,
        "  when lo {op_left} x {op_right} hi && !(x == 0): quot_v + rem_v + {bonus}"
    );
    let _ = writeln!(
        src,
        "  else when !in_range || (quot_v > {alt_thresh} && rem_v != 0): prod_v - diff_v + {add_k}"
    );
    let _ = writeln!(src, "  else: sum_v + quot_v - rem_v");
    let _ = writeln!(src);
    let _ = writeln!(src, "main() = {rule_name}({x}, {lo}, {hi})");

    OmegaFuzzCase {
        index,
        seed,
        family: OmegaFamily::PureArithChainedWhen,
        source: src,
        expected: OmegaExpectedVal::Int(expected_int),
        entity_meta: None,
    }
}

/// Family B: `String` tier classification (`tier == "vip"`, `tier != "blocked"`)
/// with automatic `String` parameter inference and bit-exact `VmVal::Str` vs Rust-0 check.
fn generate_family_b_string_tier(
    index: usize,
    seed: u64,
    rng: &mut SplitMix64,
) -> OmegaFuzzCase {
    const INPUT_TIERS: [&str; 6] = [
        "vip",
        "blocked",
        "standard",
        "partner",
        "trial",
        "platinum",
    ];
    const VIP_OUTPUTS: [&str; 4] = ["priority_gold", "fast_lane", "tier_vip", "express"];
    const ALLOWED_OUTPUTS: [&str; 4] = ["standard_ok", "regular_lane", "tier_active", "approved"];
    const BLOCKED_OUTPUTS: [&str; 4] = ["access_denied", "hold_review", "tier_blocked", "rejected"];
    const PARTNER_OUTPUTS: [&str; 3] = ["partner_plus", "alliance_ok", "tier_partner"];

    let input_tier = *rng.choose(&INPUT_TIERS);
    let out_vip = *rng.choose(&VIP_OUTPUTS);
    let out_partner = *rng.choose(&PARTNER_OUTPUTS);
    let out_allowed = *rng.choose(&ALLOWED_OUTPUTS);
    let out_blocked = *rng.choose(&BLOCKED_OUTPUTS);

    let include_partner_branch = rng.next_usize(2) == 0;
    let expected_str = if input_tier == "vip" {
        out_vip.to_string()
    } else if include_partner_branch && input_tier == "partner" {
        out_partner.to_string()
    } else if input_tier != "blocked" {
        out_allowed.to_string()
    } else {
        out_blocked.to_string()
    };

    let rule_name = format!("classify_tier_{index}");
    let mut src = String::new();
    let _ = writeln!(src, "{rule_name}(tier) =");
    let _ = writeln!(src, "  when tier == \"vip\": \"{out_vip}\"");
    if include_partner_branch {
        let _ = writeln!(src, "  else when tier == \"partner\": \"{out_partner}\"");
    }
    let _ = writeln!(src, "  else when tier != \"blocked\": \"{out_allowed}\"");
    let _ = writeln!(src, "  else: \"{out_blocked}\"");
    let _ = writeln!(src);
    let _ = writeln!(src, "main() = {rule_name}(\"{input_tier}\")");

    OmegaFuzzCase {
        index,
        seed,
        family: OmegaFamily::StringTierInference,
        source: src,
        expected: OmegaExpectedVal::Str(expected_str),
        entity_meta: None,
    }
}

/// Family C: Stateful `Vault` / `Ledger` entities (`always`, `keep`, `never`,
/// guarded `pay(amt)` transitions) verified through Wall 2 + real DST simulation.
fn generate_family_c_stateful_vault(
    index: usize,
    seed: u64,
    rng: &mut SplitMix64,
) -> OmegaFuzzCase {
    let use_ledger = rng.next_usize(2) == 0;
    let entity_name = if use_ledger {
        format!("Ledger{index}")
    } else {
        format!("Vault{index}")
    };

    let init_buyer = rng.range_i128(100, 4_000);
    let init_seller = rng.range_i128(0, 2_000);
    let step_amt = rng.range_i128(1, (init_buyer / 2).max(1));
    let has_refund = rng.next_usize(2) == 0;
    let total_conserved = init_buyer + init_seller;

    let mut src = String::new();
    let _ = writeln!(src, "{entity_name}:");
    let _ = writeln!(src, "  buyer = {init_buyer}, seller = {init_seller}");
    let _ = writeln!(src, "  always buyer >= 0");
    let _ = writeln!(src, "  always seller >= 0");
    let _ = writeln!(src, "  keep buyer + seller");
    let _ = writeln!(src, "  never buyer < 0");
    let _ = writeln!(src);
    let _ = writeln!(src, "  pay(amt) when 0 < amt <= buyer:");
    let _ = writeln!(src, "    buyer -= amt");
    let _ = writeln!(src, "    seller += amt");
    if has_refund {
        let _ = writeln!(src);
        let _ = writeln!(src, "  refund(amt) when 0 < amt <= seller:");
        let _ = writeln!(src, "    seller -= amt");
        let _ = writeln!(src, "    buyer += amt");
    }
    let _ = writeln!(src);
    let _ = writeln!(src, "main() = {init_buyer} + {init_seller}");

    OmegaFuzzCase {
        index,
        seed,
        family: OmegaFamily::StatefulVaultLedgerDst,
        source: src,
        expected: OmegaExpectedVal::Int(total_conserved),
        entity_meta: Some(OmegaEntityMeta {
            entity_name,
            init_buyer,
            init_seller,
            step_amt,
            has_refund,
        }),
    }
}

/// Family D: `port` + `bind` world-boundary programs (`Audit.tag(x)`) verified
/// end-to-end with zero `perform` / `with` noise.
fn generate_family_d_port_bind(
    index: usize,
    seed: u64,
    rng: &mut SplitMix64,
) -> OmegaFuzzCase {
    let input_val = rng.range_i128(1, 150);
    let tag_offset = rng.range_i128(10, 200);
    let threshold = rng.range_i128(30, 260);
    let hi_bonus = rng.range_i128(1, 45);
    let lo_delta = rng.range_i128(1, 25);

    let tagged = input_val + tag_offset;
    let expected_int = if tagged > threshold {
        tagged + hi_bonus
    } else {
        tagged - lo_delta
    };

    let rule_name = format!("audit_step_{index}");
    let mut src = String::new();
    let _ = writeln!(src, "port Audit:");
    let _ = writeln!(src, "  tag(x)");
    let _ = writeln!(src);
    let _ = writeln!(src, "bind Audit:");
    let _ = writeln!(src, "  tag(x) = x + {tag_offset}");
    let _ = writeln!(src);
    let _ = writeln!(src, "{rule_name}(x) =");
    let _ = writeln!(src, "  tagged = Audit.tag(x)");
    let _ = writeln!(src, "  when tagged > {threshold}: tagged + {hi_bonus}");
    let _ = writeln!(src, "  else: tagged - {lo_delta}");
    let _ = writeln!(src);
    let _ = writeln!(src, "main() = {rule_name}({input_val})");

    OmegaFuzzCase {
        index,
        seed,
        family: OmegaFamily::PortBindBoundary,
        source: src,
        expected: OmegaExpectedVal::Int(expected_int),
        entity_meta: None,
    }
}

// ============================================================================
// Live `rustc --edition 2024 -C opt-level=3 -D warnings` Differential Harness
// ============================================================================

/// Candidate case staged for live `rustc -O3 -D warnings` vs `gift-vm` parity verification.
struct LiveRustcSampleCase {
    index: usize,
    seed: u64,
    family: OmegaFamily,
    lib_rs: String,
    vm_stdout: String,
    expected_stdout: String,
    entity_meta: Option<OmegaEntityMeta>,
}

/// Strips crate-level `#![...]` attributes so emitted `lib_rs` can be embedded
/// cleanly inside a `pub mod case_N { ... }` module in the differential driver.
fn strip_crate_header_for_module(lib_rs: &str) -> String {
    let mut out = String::with_capacity(lib_rs.len());
    for line in lib_rs.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("#![") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Detects the emitted Rust entry-point symbol (`gift_main` or `main`) inside `lib_rs`.
fn detect_rust_entry_symbol(lib_rs: &str) -> &'static str {
    if lib_rs.contains("pub fn gift_main(") {
        "gift_main"
    } else {
        "main"
    }
}

/// Compiles all staged `live_rustc_sample` modules in a single live
/// `rustc --edition 2024 -C opt-level=3 -D warnings` invocation, executes the
/// compiled native binary, and asserts 100% bit-exact stdout parity against `gift-vm`.
fn run_live_rustc_differential_batch(
    seed: u64,
    samples: &[LiveRustcSampleCase],
    failures: &mut Vec<String>,
) -> usize {
    if samples.is_empty() {
        return 0;
    }

    let mut bundled_rs = String::with_capacity(samples.len() * 2048);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    for sample in samples {
        let idx = sample.index;
        let mod_body = strip_crate_header_for_module(&sample.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod case_{idx} {{");
        bundled_rs.push_str(&mod_body);
        let _ = writeln!(bundled_rs, "}}\n");
    }

    bundled_rs.push_str("fn main() {\n");
    for sample in samples {
        let idx = sample.index;
        if let Some(ref emeta) = sample.entity_meta {
            let ename = &emeta.entity_name;
            let ib = emeta.init_buyer;
            let is = emeta.init_seller;
            let amt = emeta.step_amt;
            let total = ib + is;
            let state_struct = format!("{ename}State");
            let event_enum = format!("{ename}Event");
            if sample.lib_rs.contains(&state_struct) && sample.lib_rs.contains(&event_enum) {
                let _ = writeln!(bundled_rs, "    {{");
                let _ = writeln!(
                    bundled_rs,
                    "        let mut st = case_{idx}::{state_struct}::default();"
                );
                let _ = writeln!(bundled_rs, "        st.buyer = {ib};");
                let _ = writeln!(bundled_rs, "        st.seller = {is};");
                let _ = writeln!(
                    bundled_rs,
                    "        let mut scratch = case_{idx}::StepScratch::default();"
                );
                let _ = writeln!(
                    bundled_rs,
                    "        st.step_in_place(case_{idx}::{event_enum}::Pay({amt}), &mut scratch);"
                );
                if emeta.has_refund {
                    let _ = writeln!(
                        bundled_rs,
                        "        st.step_in_place(case_{idx}::{event_enum}::Refund({amt}), &mut scratch);"
                    );
                }
                let _ = writeln!(
                    bundled_rs,
                    "        assert_eq!(st.buyer + st.seller, {total});"
                );
                let _ = writeln!(
                    bundled_rs,
                    "        assert!(st.buyer >= 0 && st.seller >= 0);"
                );
                let _ = writeln!(
                    bundled_rs,
                    "        let _ = (scratch.transitions, scratch.last_event_tag, scratch.status_code);"
                );
                let _ = writeln!(bundled_rs, "    }}");
            }
        }
        let entry_sym = detect_rust_entry_symbol(&sample.lib_rs);
        let _ = writeln!(
            bundled_rs,
            "    println!(\"CASE:{idx}:{{}}\", case_{idx}::{entry_sym}());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = OMEGA_LIVE_RUSTC_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_omega_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        seed,
        samples.len(),
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        failures.push(format!(
            "live rustc batch: failed to create temp dir {}: {err}",
            tmp_dir.display()
        ));
        return 0;
    }

    let rs_path = tmp_dir.join("omega_diff_driver.rs");
    let bin_path = tmp_dir.join("omega_diff_driver_bin");
    if let Err(err) = fs::write(&rs_path, &bundled_rs) {
        failures.push(format!(
            "live rustc batch: failed to write bundled driver: {err}"
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        return 0;
    }

    let compile_out = match Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&rs_path)
        .output()
    {
        Ok(out) => out,
        Err(err) => {
            failures.push(format!("live rustc batch: failed to invoke rustc: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return 0;
        }
    };

    let stderr_text = String::from_utf8_lossy(&compile_out.stderr)
        .trim()
        .to_string();
    if !compile_out.status.success() {
        failures.push(if stderr_text.is_empty() {
            format!(
                "live rustc -O3 -D warnings failed with status {}",
                compile_out.status
            )
        } else {
            format!("live rustc -O3 -D warnings failed: {stderr_text}")
        });
        let _ = fs::remove_dir_all(&tmp_dir);
        return 0;
    }
    if !stderr_text.is_empty() {
        failures.push(format!(
            "live rustc -O3 -D warnings emitted unexpected stderr: {stderr_text}"
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        return 0;
    }

    let run_out = match Command::new(&bin_path).output() {
        Ok(out) => out,
        Err(err) => {
            failures.push(format!(
                "live rustc batch: failed to execute compiled binary: {err}"
            ));
            let _ = fs::remove_dir_all(&tmp_dir);
            return 0;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        failures.push(format!(
            "live rustc batch binary exited with {}: {run_err}",
            run_out.status
        ));
        return 0;
    }

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, String> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("CASE:") {
            if let Some((idx_str, val_str)) = rest.split_once(':') {
                if let Ok(idx) = idx_str.parse::<usize>() {
                    native_results.insert(idx, val_str.to_string());
                }
            }
        }
    }

    let mut verified = 0usize;
    for sample in samples {
        match native_results.get(&sample.index) {
            Some(native_val)
                if native_val == &sample.vm_stdout && native_val == &sample.expected_stdout =>
            {
                verified += 1;
            }
            Some(native_val) => {
                failures.push(format!(
                    "live rustc parity mismatch on case #{} ({}, seed=0x{:016x}): rustc={native_val:?}, gift-vm={:?}, oracle={:?}",
                    sample.index,
                    sample.family.label(),
                    sample.seed,
                    sample.vm_stdout,
                    sample.expected_stdout
                ));
            }
            None => {
                failures.push(format!(
                    "live rustc missing output line for case #{} ({}, seed=0x{:016x})",
                    sample.index,
                    sample.family.label(),
                    sample.seed
                ));
            }
        }
    }

    verified
}

// ============================================================================
// Public Combinatorial Fuzzer & 3-Way Oracle Entry Point
// ============================================================================

/// Runs the deterministic Gift Ω combinatorial fuzzer over `count` generated
/// programs spanning Families A, B, C, and D, verifying:
/// 1. Strict Gift Ω surface hygiene (12 keywords only, zero legacy noise).
/// 2. Full elaboration via [`elaborate_omega_to_core`] and end-to-end compilation +
///    `gift-vm` execution via [`compile_and_run_omega`] against exact independent oracles.
/// 3. Wall 2 + real multi-seed DST verification via [`verify_and_simulate_design_spine`]
///    for every Family C stateful entity.
/// 4. Live `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` 3-way
///    stdout parity over `live_rustc_sample` sampled cases.
pub fn run_omega_combinatorial_fuzzer(
    seed: u64,
    count: usize,
    live_rustc_sample: usize,
) -> OmegaFuzzReport {
    let corpus = generate_omega_corpus(seed, count);
    let mut report = OmegaFuzzReport {
        total_cases: corpus.len(),
        passed_cases: 0,
        failed_cases: 0,
        live_rustc_verified: 0,
        dst_verified: 0,
        failures: Vec::new(),
    };

    let mut rustc_samples: Vec<LiveRustcSampleCase> = Vec::with_capacity(live_rustc_sample);

    for case in &corpus {
        let case_tag = format!(
            "case #{} ({}, seed=0x{:016x})",
            case.index,
            case.family.label(),
            case.seed
        );

        // 1. Verify strict Gift Ω zero-noise surface hygiene.
        if let Err(err) = verify_omega_surface_hygiene(&case.source) {
            report.failed_cases += 1;
            report.failures.push(format!("{case_tag}: {err}"));
            continue;
        }

        // 2. Elaborate Gift Ω -> canonical Gift v1.0 core source.
        let elab_attempt = catch_unwind(AssertUnwindSafe(|| elaborate_omega_to_core(&case.source)));
        let core_source = match elab_attempt {
            Ok(Ok(elab)) => elab.canonical_core_source,
            Ok(Err(err)) => {
                report.failed_cases += 1;
                report
                    .failures
                    .push(format!("{case_tag}: elaborate_omega_to_core failed: {err}"));
                continue;
            }
            Err(_) => {
                report.failed_cases += 1;
                report
                    .failures
                    .push(format!("{case_tag}: elaborate_omega_to_core panicked"));
                continue;
            }
        };

        // 3. Family C: Wall 2 + real multi-seed DST simulation on elaborated core design.
        if case.family == OmegaFamily::StatefulVaultLedgerDst {
            let file_name = format!("omega_fuzz_case_{}.gift", case.index);
            let dst_attempt = catch_unwind(AssertUnwindSafe(|| {
                verify_and_simulate_design_spine(
                    &file_name,
                    &core_source,
                    FAMILY_C_DST_SEEDS,
                    FAMILY_C_DST_STEPS,
                )
            }));
            match dst_attempt {
                Ok(Ok(dst_report)) => {
                    if dst_report.check_report.wall2_designs_verified == 0
                        || dst_report.designs_simulated == 0
                        || !dst_report.all_invariants_held
                    {
                        report.failed_cases += 1;
                        report.failures.push(format!(
                            "{case_tag}: Wall 2 + DST verification failed (wall2={}, simulated={}, held={}): {}",
                            dst_report.check_report.wall2_designs_verified,
                            dst_report.designs_simulated,
                            dst_report.all_invariants_held,
                            dst_report.dst_summary
                        ));
                        continue;
                    }
                    report.dst_verified += 1;
                }
                Ok(Err(diags)) => {
                    let msg: Vec<String> = diags
                        .iter()
                        .map(|d| format!("[{}] {}", d.code, d.message))
                        .collect();
                    report.failed_cases += 1;
                    report.failures.push(format!(
                        "{case_tag}: verify_and_simulate_design_spine failed: {}",
                        msg.join("; ")
                    ));
                    continue;
                }
                Err(_) => {
                    report.failed_cases += 1;
                    report.failures.push(format!(
                        "{case_tag}: verify_and_simulate_design_spine panicked"
                    ));
                    continue;
                }
            }
        }

        // 4. End-to-end compile (Rust-0) + `gift-vm` execution via `compile_and_run_omega`.
        let run_attempt =
            catch_unwind(AssertUnwindSafe(|| compile_and_run_omega(&case.source, "main")));
        let (_elab_report, build_output, vm_run) = match run_attempt {
            Ok(Ok(res)) => res,
            Ok(Err(err)) => {
                report.failed_cases += 1;
                report
                    .failures
                    .push(format!("{case_tag}: compile_and_run_omega failed: {err}"));
                continue;
            }
            Err(_) => {
                report.failed_cases += 1;
                report
                    .failures
                    .push(format!("{case_tag}: compile_and_run_omega panicked"));
                continue;
            }
        };

        // 5. Verify exact oracle parity against `gift-vm` and static `wcf_upper` fuel bound.
        if vm_run.fuel_used > vm_run.wcf_upper {
            report.failed_cases += 1;
            report.failures.push(format!(
                "{case_tag}: gift-vm fuel {} exceeded wcf_upper {}",
                vm_run.fuel_used, vm_run.wcf_upper
            ));
            continue;
        }
        if !case.expected.matches_vm(&vm_run.value) {
            report.failed_cases += 1;
            report.failures.push(format!(
                "{case_tag}: gift-vm mismatch: expected {:?}, got {:?}",
                case.expected, vm_run.value
            ));
            continue;
        }

        report.passed_cases += 1;

        // 6. Stage up to `live_rustc_sample` cases for live `rustc -O3 -D warnings` diff.
        let lib_rs = build_output.rust_artifact.lib_rs;
        if rustc_samples.len() < live_rustc_sample && !lib_rs.contains("eff: &mut") {
            rustc_samples.push(LiveRustcSampleCase {
                index: case.index,
                seed: case.seed,
                family: case.family,
                lib_rs,
                vm_stdout: vm_run.value.to_string(),
                expected_stdout: case.expected.to_stdout_string(),
                entity_meta: case.entity_meta.clone(),
            });
        }
    }

    // 7. Execute live `rustc --edition 2024 -C opt-level=3 -D warnings` batch differential oracle.
    let pre_diff_failures = report.failures.len();
    report.live_rustc_verified =
        run_live_rustc_differential_batch(seed, &rustc_samples, &mut report.failures);
    let diff_failures = report.failures.len().saturating_sub(pre_diff_failures);
    if diff_failures > 0 || report.live_rustc_verified != rustc_samples.len() {
        let missed = rustc_samples
            .len()
            .saturating_sub(report.live_rustc_verified);
        report.failed_cases += missed.max(diff_failures);
        report.passed_cases = report.passed_cases.saturating_sub(missed);
    }

    report
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omega_fuzzer_corpus_is_deterministic_and_zero_noise_hygienic() {
        let c1 = generate_omega_corpus(0x0E6A_F022, 40);
        let c2 = generate_omega_corpus(0x0E6A_F022, 40);
        assert_eq!(c1, c2, "SplitMix64 Gift Omega corpus must be deterministic");
        assert_eq!(c1.len(), 40);

        let mut family_counts: BTreeMap<OmegaFamily, usize> = BTreeMap::new();
        for case in &c1 {
            verify_omega_surface_hygiene(&case.source).unwrap_or_else(|e| {
                panic!(
                    "case #{} ({}) failed Gift Omega hygiene: {e}\n{}",
                    case.index,
                    case.family.label(),
                    case.source
                )
            });
            *family_counts.entry(case.family).or_insert(0) += 1;
        }

        assert_eq!(
            family_counts.get(&OmegaFamily::PureArithChainedWhen),
            Some(&10)
        );
        assert_eq!(
            family_counts.get(&OmegaFamily::StringTierInference),
            Some(&10)
        );
        assert_eq!(
            family_counts.get(&OmegaFamily::StatefulVaultLedgerDst),
            Some(&10)
        );
        assert_eq!(
            family_counts.get(&OmegaFamily::PortBindBoundary),
            Some(&10)
        );
    }

    #[test]
    fn omega_fuzzer_200_cases_and_15_live_rustc_o3_differential_pass() {
        let report = run_omega_combinatorial_fuzzer(0x2026_0E6A_0001, 200, 15);
        assert_eq!(report.total_cases, 200);
        assert_eq!(
            report.failed_cases, 0,
            "expected 0 failures across 200 Gift Omega cases, got {}: {:?}",
            report.failed_cases, report.failures
        );
        assert_eq!(report.passed_cases, 200);
        assert_eq!(
            report.live_rustc_verified, 15,
            "expected 15 live rustc -O3 -D warnings differential cases verified, got {}: {:?}",
            report.live_rustc_verified, report.failures
        );
        assert_eq!(
            report.dst_verified, 50,
            "expected all 50 Family C stateful Vault/Ledger entities verified via Wall 2 + DST"
        );
    }
}
