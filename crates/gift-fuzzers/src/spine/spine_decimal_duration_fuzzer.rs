// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Deterministic `SplitMix64`-driven Fixed-Point `Decimal` & Civil-Safe SI `Duration`
//! Combinatorial Fuzzer, 3-Way Single-Spine Oracle, and Live
//! `rustc --edition 2024 -C opt-level=3 -D warnings` Differential Batch Harness.
//!
//! Exercises how `.gift` programs using fixed-point `Decimal` literals (`12.34d`,
//! lowered to exact scaled mantissa `i128`) and civil-safe SI `Duration` literals
//! (`250ms`, `15s`, `3m`, `1h`, lowered to exact milliseconds `i128`) interact with
//! nominal records, exhaustive enum `match`, bounded `for` loops, surface `|>` pipes,
//! and Wall 2 `design` state machines across all 6 stages of the unified single spine:
//!
//!   Stage 1-5: `gift_v1_frontend::spine_driver::spine_check_source`
//!
//!   Stage 6A:  `gift_v1_frontend::spine_driver::spine_build_source` (`#![forbid(unsafe_code)]` Rust 2024)
//!
//!   Stage 6B:  `gift_v1_frontend::spine_driver::spine_run_source` (full-feature `gift-vm` vs exact `i128` oracle)
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Zero IEEE-754 floating-point types or operations
//!
//!   Strictly deterministic `SplitMix64` PRNG and `BTreeMap`/`BTreeSet` collections
//!
//!   Rust 2024 edition compliant (zero `gen` identifier usage, `-D warnings` clean)

const BUF_CAP_2K: usize = 2_048;
use crate::combinatorial_fuzzer::{FuzzOracleReport, LiveRustcDiffReport, SplitMix64};
use gift_v1_frontend::diagnostic_catalog_ssot::ERR_E_LIT_DURATION_NO_DAYS;
use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::vm_full_compiler::VmVal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const ERR_E_LIT_DECIMAL_SCALE_MISMATCH: &str = "E-LIT-DECIMAL-SCALE-MISMATCH";
const ERR_E_LIT_UNIT_MISMATCH: &str = "E-LIT-UNIT-MISMATCH";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_NO_FLOAT: &str = "E-TYP-NO-FLOAT";
const ERR_E_TYP_UNKNOWN_TYPE: &str = "E-TYP-UNKNOWN-TYPE";

/// Process-local monotonic counter for collision-free temp directories during
/// concurrent live `rustc` differential batch executions.
static DECIMAL_DURATION_BATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Corpus Struct
// ============================================================================

/// A single deterministically generated fixed-point `Decimal` / SI `Duration`
/// `.gift` test case together with its analytical `i128` or diagnostic oracle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecimalDurationFuzzCase {
    pub seed: u64,
    pub expect_valid: bool,
    pub source: String,
    pub expected_int_result: Option<i128>,
    pub expected_diag_code: Option<String>,
}

// ============================================================================
// Deterministic Identifier & Literal Helpers (Keyword-Free & Rust-2024 Safe)
// ============================================================================

const LOWER_STEMS: [&str; 12] = [
    "fee", "rate", "escrow", "coupon", "margin", "settle", "window", "jitter", "budget", "lease",
    "payout", "slice",
];

const UPPER_STEMS: [&str; 10] = [
    "Ledger", "Escrow", "Invoice", "Tariff", "Sla", "Ticket", "Payout", "Clear", "Vault", "Window",
];

const TIER_VARIANTS: [&str; 6] = ["Standard", "Priority", "Express", "Prime", "Core", "Direct"];

const DAY_SUFFIX_SAMPLES: [&str; 4] = ["1d", "7d", "30d", "2days"];

const BANNED_FLOAT_TYPES: [&str; 3] = ["f32", "f64", "Float"];

fn fresh_lower(rng: &mut SplitMix64, used: &mut BTreeSet<String>, prefix: &str) -> String {
    loop {
        let stem = *rng.choose(&LOWER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}_{stem}_{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

fn fresh_upper(rng: &mut SplitMix64, used: &mut BTreeSet<String>, prefix: &str) -> String {
    loop {
        let stem = *rng.choose(&UPPER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}{stem}{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

/// Formats a fixed-point `Decimal` literal (`whole.fracd`) and returns `(raw, mantissa_i128)`,
/// matching `gift_v1_frontend::decimal_units_lowering::parse_decimal_literal` bit-for-bit.
fn make_decimal_lit(whole: i128, frac: i128, scale: u8) -> (String, i128) {
    let pow10 = 10_i128.pow(u32::from(scale));
    let clamped_frac = frac.rem_euclid(pow10);
    let mantissa = whole * pow10 + clamped_frac;
    let width = usize::from(scale);
    let raw = format!("{whole}.{clamped_frac:0width$}d");
    (raw, mantissa)
}

/// Formats a civil-safe SI `Duration` literal (`ms`, `s`, `m`, `h`) and returns
/// `(raw, millis_i128)`, matching `gift_v1_frontend::decimal_units_lowering::parse_duration_literal`.
fn make_duration_lit(magnitude: i128, unit_idx: usize) -> (String, i128) {
    match unit_idx % 4 {
        0 => (format!("{magnitude}ms"), magnitude),
        1 => (format!("{magnitude}s"), magnitude * 1_000),
        2 => (format!("{magnitude}m"), magnitude * 60_000),
        _ => (format!("{magnitude}h"), magnitude * 3_600_000),
    }
}

fn random_decimal_lit(rng: &mut SplitMix64, max_whole: i128, scale: u8) -> (String, i128) {
    let pow10 = 10_i128.pow(u32::from(scale));
    let whole = rng.range_i128(1, max_whole);
    let frac = rng.range_i128(0, pow10 - 1);
    make_decimal_lit(whole, frac, scale)
}

fn random_duration_lit(rng: &mut SplitMix64, unit_idx: usize) -> (String, i128) {
    let mag = match unit_idx % 4 {
        0 => rng.range_i128(10, 950), // ms
        1 => rng.range_i128(1, 59),   // s
        2 => rng.range_i128(1, 15),   // m
        _ => rng.range_i128(1, 4),    // h
    };
    make_duration_lit(mag, unit_idx)
}

// ============================================================================
// Valid Program Generators (~65% of corpus)
// ============================================================================

/// Valid Generator 1: Financial fee/interest program using same-scale `DecimalLit`,
/// nominal record, exhaustive 3-variant enum `match`, and bounded `for` loop.
fn generate_valid_decimal_fee_record_loop(
    seed: u64,
    rng: &mut SplitMix64,
) -> DecimalDurationFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Tier");
    let rec_name = fresh_upper(rng, &mut used, "FeeRec");
    let f_principal = fresh_lower(rng, &mut used, "prin");
    let f_fee = fresh_lower(rng, &mut used, "fee");
    let f_tier = fresh_lower(rng, &mut used, "tier");

    let classify_fn = fresh_lower(rng, &mut used, "pick_tier");
    let charge_fn = fresh_lower(rng, &mut used, "calc_charge");
    let settle_fn = fresh_lower(rng, &mut used, "settle_batch");

    let offset = rng.next_usize(TIER_VARIANTS.len());
    let v0 = format!("{}0", TIER_VARIANTS[offset % TIER_VARIANTS.len()]);
    let v1 = format!("{}1", TIER_VARIANTS[(offset + 1) % TIER_VARIANTS.len()]);
    let v2 = format!("{}2", TIER_VARIANTS[(offset + 2) % TIER_VARIANTS.len()]);

    // Use a single consistent scale (2 or 3) across all direct DecimalLit operations.
    let scale: u8 = if rng.next_usize(2) == 0 { 2 } else { 3 };
    let (init_raw, init_m) = random_decimal_lit(rng, 40, scale);
    let (base_p_raw, base_p_m) = random_decimal_lit(rng, 250, scale);
    let (base_f_raw, base_f_m) = random_decimal_lit(rng, 15, scale);
    let (step_p_raw, step_p_m) = random_decimal_lit(rng, 25, scale);
    let (surcharge_raw, surcharge_m) = random_decimal_lit(rng, 8, scale);
    let (rebate_raw, rebate_m) = random_decimal_lit(rng, 4, scale);
    let (bonus_raw, bonus_m) = random_decimal_lit(rng, 12, scale);
    let rounds = rng.range_i128(3, 6);

    // Exact analytical i128 oracle mirroring Stage 6A Rust-0 and Stage 6B gift-vm.
    let mut total = init_m;
    for i in 0..rounds {
        let prin = base_p_m + i * step_p_m;
        let fee = base_f_m + i * surcharge_m;
        let tier_adj = if i == 0 {
            prin + fee + surcharge_m
        } else if i == 1 {
            prin + fee - rebate_m
        } else {
            (prin + fee) * 2
        };
        total += tier_adj;
    }
    let final_pair = base_f_m + surcharge_m;
    let expected = total + final_pair + bonus_m;

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f_principal}: Int, {f_fee}: Int, {f_tier}: {enum_name} }};\n\n\
         fn {classify_fn}(idx: Int) -> {enum_name} {{\n\
         \x20   if idx == 0 {{\n\
         \x20       {enum_name}.{v0}\n\
         \x20   }} else if idx == 1 {{\n\
         \x20       {enum_name}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {enum_name}.{v2}\n\
         \x20   }}\n\
         }}\n\n\
         fn {charge_fn}(item: {rec_name}) -> Int {{\n\
         \x20   let gross = item.{f_principal} +? item.{f_fee};\n\
         \x20   match item.{f_tier} {{\n\
         \x20       {enum_name}.{v0} => gross +? {surcharge_raw},\n\
         \x20       {enum_name}.{v1} => gross -? {rebate_raw},\n\
         \x20       {enum_name}.{v2} => gross *? 2,\n\
         \x20   }}\n\
         }}\n\n\
         fn {settle_fn}(rounds: Int) -> Int {{\n\
         \x20   var acc: Int = {init_raw};\n\
         \x20   for i in 0..rounds {{\n\
         \x20       let p_step = i *? {step_p_raw};\n\
         \x20       let f_step = i *? {surcharge_raw};\n\
         \x20       let rec = {rec_name} {{\n\
         \x20           {f_principal}: {base_p_raw} +? p_step,\n\
         \x20           {f_fee}: {base_f_raw} +? f_step,\n\
         \x20           {f_tier}: {classify_fn}(i),\n\
         \x20       }};\n\
         \x20       acc = acc +? {charge_fn}(rec);\n\
         \x20   }}\n\
         \x20   return acc;\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let batch = {settle_fn}({rounds});\n\
         \x20   let closing_fee = {base_f_raw} +? {surcharge_raw};\n\
         \x20   batch +? closing_fee +? {bonus_raw}\n\
         }}\n"
    );

    DecimalDurationFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
        expected_diag_code: None,
    }
}

/// Valid Generator 2: Civil-safe SI `DurationLit` (`ms`, `s`, `m`, `h`) scheduler
/// with nominal record, exhaustive enum `match`, and bounded `for` loop.
fn generate_valid_duration_sla_loop(seed: u64, rng: &mut SplitMix64) -> DecimalDurationFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "SlaMode");
    let rec_name = fresh_upper(rng, &mut used, "SlaWindow");
    let f_base = fresh_lower(rng, &mut used, "base_ms");
    let f_pad = fresh_lower(rng, &mut used, "pad_ms");
    let f_mode = fresh_lower(rng, &mut used, "mode");

    let mode_fn = fresh_lower(rng, &mut used, "mode_for");
    let eval_fn = fresh_lower(rng, &mut used, "eval_sla");

    let offset = rng.next_usize(TIER_VARIANTS.len());
    let v0 = format!("{}0", TIER_VARIANTS[offset % TIER_VARIANTS.len()]);
    let v1 = format!("{}1", TIER_VARIANTS[(offset + 1) % TIER_VARIANTS.len()]);
    let v2 = format!("{}2", TIER_VARIANTS[(offset + 2) % TIER_VARIANTS.len()]);

    let (ms_raw, ms_val) = random_duration_lit(rng, 0);
    let (s_raw, s_val) = random_duration_lit(rng, 1);
    let (m_raw, m_val) = random_duration_lit(rng, 2);
    let (h_raw, h_val) = random_duration_lit(rng, 3);
    let rounds = rng.range_i128(3, 5);

    let mut total = h_val;
    for i in 0..rounds {
        let base_ms = s_val + i * ms_val;
        let pad_ms = ms_val + i * 100;
        let span = if i == 0 {
            base_ms + pad_ms + ms_val
        } else if i == 1 {
            base_ms + pad_ms + s_val
        } else {
            base_ms + pad_ms + m_val
        };
        total += span;
    }
    let tail_window = s_val + ms_val;
    let expected = total + tail_window;

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f_base}: Int, {f_pad}: Int, {f_mode}: {enum_name} }};\n\n\
         fn {mode_fn}(step: Int) -> {enum_name} {{\n\
         \x20   if step == 0 {{\n\
         \x20       {enum_name}.{v0}\n\
         \x20   }} else if step == 1 {{\n\
         \x20       {enum_name}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {enum_name}.{v2}\n\
         \x20   }}\n\
         }}\n\n\
         fn {eval_fn}(w: {rec_name}) -> Int {{\n\
         \x20   let core = w.{f_base} +? w.{f_pad};\n\
         \x20   match w.{f_mode} {{\n\
         \x20       {enum_name}.{v0} => core +? {ms_raw},\n\
         \x20       {enum_name}.{v1} => core +? {s_raw},\n\
         \x20       {enum_name}.{v2} => core +? {m_raw},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   var budget: Int = {h_raw};\n\
         \x20   for step in 0..{rounds} {{\n\
         \x20       let w = {rec_name} {{\n\
         \x20           {f_base}: {s_raw} +? (step *? {ms_raw}),\n\
         \x20           {f_pad}: {ms_raw} +? (step *? 100),\n\
         \x20           {f_mode}: {mode_fn}(step),\n\
         \x20       }};\n\
         \x20       budget = budget +? {eval_fn}(w);\n\
         \x20   }}\n\
         \x20   let tail_win = {s_raw} +? {ms_raw};\n\
         \x20   budget +? tail_win\n\
         }}\n"
    );

    DecimalDurationFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
        expected_diag_code: None,
    }
}

/// Valid Generator 3: Surface `|>` pipe pipeline chaining `DecimalLit` fee/rebate
/// helpers and `DurationLit` timeout/backoff helpers.
fn generate_valid_pipe_decimal_duration(
    seed: u64,
    rng: &mut SplitMix64,
) -> DecimalDurationFuzzCase {
    let mut used = BTreeSet::new();
    let add_fee_fn = fresh_lower(rng, &mut used, "add_fee");
    let sub_rebate_fn = fresh_lower(rng, &mut used, "sub_rebate");
    let extend_fn = fresh_lower(rng, &mut used, "extend_sla");
    let scale_fn = fresh_lower(rng, &mut used, "scale_val");

    let scale: u8 = 2;
    let (amt_raw, amt_m) = random_decimal_lit(rng, 300, scale);
    let (fee_raw, fee_m) = random_decimal_lit(rng, 25, scale);
    let (reb_raw, reb_m) = random_decimal_lit(rng, 10, scale);

    let u1 = rng.next_usize(4);
    let u2 = (u1 + 1) % 4;
    let (d1_raw, d1_ms) = random_duration_lit(rng, u1);
    let (d2_raw, d2_ms) = random_duration_lit(rng, u2);
    let factor = rng.range_i128(2, 4);

    let net_dec = (amt_m + fee_m - reb_m) * factor;
    let net_dur = (d1_ms + d2_ms) * factor;
    let expected = net_dec + net_dur;

    let source = format!(
        "fn {add_fee_fn}(base: Int, fee: Int) -> Int {{\n\
         \x20   base +? fee\n\
         }}\n\n\
         fn {sub_rebate_fn}(base: Int, rebate: Int) -> Int {{\n\
         \x20   base -? rebate\n\
         }}\n\n\
         fn {extend_fn}(window: Int, extra: Int) -> Int {{\n\
         \x20   window +? extra\n\
         }}\n\n\
         fn {scale_fn}(val: Int, mult: Int) -> Int {{\n\
         \x20   val *? mult\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let settled = {amt_raw} |> {add_fee_fn}({fee_raw}) |> {sub_rebate_fn}({reb_raw}) |> {scale_fn}({factor});\n\
         \x20   let deadline = {d1_raw} |> {extend_fn}({d2_raw}) |> {scale_fn}({factor});\n\
         \x20   settled +? deadline\n\
         }}\n"
    );

    DecimalDurationFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
        expected_diag_code: None,
    }
}

/// Valid Generator 4: Escrow `design` state machine initialized with fixed-point
/// `DecimalLit` balances and Wall 2 conservation + non-negativity invariants,
/// paired with a `DurationLit` + `DecimalLit` executable `main() -> Int`.
fn generate_valid_escrow_design(seed: u64, rng: &mut SplitMix64) -> DecimalDurationFuzzCase {
    let mut used = BTreeSet::new();
    let mod_leaf = fresh_lower(rng, &mut used, "escrow_mod");
    let design_name = fresh_upper(rng, &mut used, "Escrow");
    let buyer_st = fresh_lower(rng, &mut used, "buyer");
    let seller_st = fresh_lower(rng, &mut used, "seller");
    let cmd_name = fresh_upper(rng, &mut used, "Release");
    let amt_param = fresh_lower(rng, &mut used, "amt");
    let helper_fn = fresh_lower(rng, &mut used, "quote");

    let scale: u8 = 2;
    let (buyer_raw, buyer_m) = random_decimal_lit(rng, 400, scale);
    let (seller_raw, seller_m) = random_decimal_lit(rng, 200, scale);
    let (fee_raw, fee_m) = random_decimal_lit(rng, 15, scale);
    let sla_unit = rng.next_usize(3);
    let (sla_raw, sla_ms) = random_duration_lit(rng, sla_unit);

    let expected = (buyer_m + seller_m + fee_m) + sla_ms;

    let source = format!(
        "module app.{mod_leaf};\n\n\
         design {design_name} {{\n\
         \x20   state {buyer_st}: Int = {buyer_raw};\n\
         \x20   state {seller_st}: Int = {seller_raw};\n\
         \x20   on {cmd_name}({amt_param}: Int) when if {amt_param} <= {buyer_st} {{ {amt_param} > 0 }} else {{ false }} {{\n\
         \x20       {buyer_st} = {buyer_st} -? {amt_param};\n\
         \x20       {seller_st} = {seller_st} +? {amt_param};\n\
         \x20   }}\n\
         \x20   spec must {buyer_st} >= 0;\n\
         \x20   spec must {seller_st} >= 0;\n\
         \x20   spec conserves {buyer_st} + {seller_st};\n\
         }}\n\n\
         fn {helper_fn}(a: Int, b: Int, fee: Int) -> Int {{\n\
         \x20   a +? b +? fee\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let escrow_sum = {helper_fn}({buyer_raw}, {seller_raw}, {fee_raw});\n\
         \x20   let hold_ms = {sla_raw};\n\
         \x20   escrow_sum +? hold_ms\n\
         }}\n"
    );

    DecimalDurationFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
        expected_diag_code: None,
    }
}

/// Valid Generator 5: Combined multi-feature financial + SLA program combining
/// `DecimalLit`, `DurationLit`, `|>` pipes, records, exhaustive enum `match`,
/// conditional branches, and bounded `for` loops in a single `.gift` file.
fn generate_valid_combined_decimal_duration_multifeature(
    seed: u64,
    rng: &mut SplitMix64,
) -> DecimalDurationFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Route");
    let rec_name = fresh_upper(rng, &mut used, "Quote");
    let f_amt = fresh_lower(rng, &mut used, "amt");
    let f_sla = fresh_lower(rng, &mut used, "sla");
    let f_route = fresh_lower(rng, &mut used, "route");

    let route_fn = fresh_lower(rng, &mut used, "choose_route");
    let bump_fn = fresh_lower(rng, &mut used, "bump");
    let score_fn = fresh_lower(rng, &mut used, "score_quote");

    let offset = rng.next_usize(TIER_VARIANTS.len());
    let v0 = format!("{}0", TIER_VARIANTS[offset % TIER_VARIANTS.len()]);
    let v1 = format!("{}1", TIER_VARIANTS[(offset + 1) % TIER_VARIANTS.len()]);
    let v2 = format!("{}2", TIER_VARIANTS[(offset + 2) % TIER_VARIANTS.len()]);

    let scale: u8 = 2;
    let (p_raw, p_m) = random_decimal_lit(rng, 180, scale);
    let (fee_raw, fee_m) = random_decimal_lit(rng, 12, scale);
    let (disc_raw, disc_m) = random_decimal_lit(rng, 5, scale);
    let (d_ms_raw, d_ms_val) = random_duration_lit(rng, 0);
    let (d_s_raw, d_s_val) = random_duration_lit(rng, 1);
    let (d_m_raw, d_m_val) = random_duration_lit(rng, 2);
    let rounds = rng.range_i128(3, 5);

    let mut total: i128 = 0;
    for i in 0..rounds {
        let amt = p_m + fee_m + i * fee_m;
        let sla = d_s_val + d_ms_val + i * d_ms_val;
        let route_val = if i == 0 {
            amt + fee_m + sla
        } else if i == 1 {
            amt - disc_m + sla + d_ms_val
        } else {
            amt + sla + d_m_val
        };
        total += route_val;
    }
    let expected = total;

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f_amt}: Int, {f_sla}: Int, {f_route}: {enum_name} }};\n\n\
         fn {route_fn}(k: Int) -> {enum_name} {{\n\
         \x20   if k == 0 {{\n\
         \x20       {enum_name}.{v0}\n\
         \x20   }} else if k == 1 {{\n\
         \x20       {enum_name}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {enum_name}.{v2}\n\
         \x20   }}\n\
         }}\n\n\
         fn {bump_fn}(x: Int, delta: Int) -> Int {{\n\
         \x20   x +? delta\n\
         }}\n\n\
         fn {score_fn}(q: {rec_name}) -> Int {{\n\
         \x20   match q.{f_route} {{\n\
         \x20       {enum_name}.{v0} => (q.{f_amt} +? {fee_raw}) +? q.{f_sla},\n\
         \x20       {enum_name}.{v1} => (q.{f_amt} -? {disc_raw}) +? q.{f_sla} +? {d_ms_raw},\n\
         \x20       {enum_name}.{v2} => q.{f_amt} +? q.{f_sla} +? {d_m_raw},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   var total: Int = 0;\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let amt_val = {p_raw} |> {bump_fn}({fee_raw}) |> {bump_fn}(i *? {fee_raw});\n\
         \x20       let sla_val = {d_s_raw} |> {bump_fn}({d_ms_raw}) |> {bump_fn}(i *? {d_ms_raw});\n\
         \x20       let q = {rec_name} {{\n\
         \x20           {f_amt}: amt_val,\n\
         \x20           {f_sla}: sla_val,\n\
         \x20           {f_route}: {route_fn}(i),\n\
         \x20       }};\n\
         \x20       total = total +? {score_fn}(q);\n\
         \x20   }}\n\
         \x20   total\n\
         }}\n"
    );

    DecimalDurationFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
        expected_diag_code: None,
    }
}

// ============================================================================
// Invalid Program Generators (~35% of corpus)
// ============================================================================

/// Invalid Generator 1: Forbidden calendar-day duration literals (`1d`, `7d`, `30d`, `2days`)
/// rejected by the lexer with `E-LIT-DURATION-NO-DAYS` because calendar days are non-uniform
/// across DST transitions and leap seconds.
fn generate_invalid_day_duration(seed: u64, rng: &mut SplitMix64) -> DecimalDurationFuzzCase {
    let mut used = BTreeSet::new();
    let fn_name = fresh_lower(rng, &mut used, "bad_days");
    let bad_lit = *rng.choose(&DAY_SUFFIX_SAMPLES);
    let (ok_dur, _) = random_duration_lit(rng, 1);

    let source = format!(
        "fn {fn_name}() -> Int {{\n\
         \x20   let timeout = {bad_lit};\n\
         \x20   timeout +? {ok_dur}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {fn_name}()\n\
         }}\n"
    );

    DecimalDurationFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
        expected_diag_code: Some(ERR_E_LIT_DURATION_NO_DAYS.to_string()),
    }
}

/// Invalid Generator 2: Forbidden IEEE-754 floating-point types (`f32`, `f64`, `Float`)
/// in function annotations or nominal record fields, rejected with `E-TYP-NO-FLOAT`.
fn generate_invalid_float_type(seed: u64, rng: &mut SplitMix64) -> DecimalDurationFuzzCase {
    let mut used = BTreeSet::new();
    let float_ty = *rng.choose(&BANNED_FLOAT_TYPES);
    let rec_name = fresh_upper(rng, &mut used, "BadFloatRec");
    let field_name = fresh_lower(rng, &mut used, "price");
    let fn_name = fresh_lower(rng, &mut used, "bad_float");
    let (dec_raw, _) = random_decimal_lit(rng, 50, 2);

    let source = if rng.next_usize(2) == 0 {
        format!(
            "type {rec_name} = {{ {field_name}: {float_ty}, count: Int }};\n\n\
             fn {fn_name}(x: {float_ty}) -> Int {{\n\
             \x20   let _ = x;\n\
             \x20   {dec_raw}\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {dec_raw}\n\
             }}\n"
        )
    } else {
        format!(
            "fn {fn_name}(rate: {float_ty}) -> Int {{\n\
             \x20   let _ = rate;\n\
             \x20   {dec_raw}\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {dec_raw}\n\
             }}\n"
        )
    };

    DecimalDurationFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
        expected_diag_code: Some(ERR_E_TYP_NO_FLOAT.to_string()),
    }
}

/// Invalid Generator 3: Type mismatch between `DecimalLit` or `DurationLit` arithmetic
/// and `Bool` (`10.50d +? true`, `30s -? false`), rejected with `E-TYP-MISMATCH`.
fn generate_invalid_bool_arith_mismatch(
    seed: u64,
    rng: &mut SplitMix64,
) -> DecimalDurationFuzzCase {
    let mut used = BTreeSet::new();
    let fn_name = fresh_lower(rng, &mut used, "bad_arith");
    let bool_lit = if rng.next_usize(2) == 0 {
        "true"
    } else {
        "false"
    };
    let op = match rng.next_usize(3) {
        0 => "+?",
        1 => "-?",
        _ => "*?",
    };
    let lhs_lit = if rng.next_usize(2) == 0 {
        random_decimal_lit(rng, 90, 2).0
    } else {
        {
            let u = rng.next_usize(4);
            random_duration_lit(rng, u).0
        }
    };

    let source = format!(
        "fn {fn_name}() -> Int {{\n\
         \x20   {lhs_lit} {op} {bool_lit}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {fn_name}()\n\
         }}\n"
    );

    DecimalDurationFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
        expected_diag_code: Some(ERR_E_TYP_MISMATCH.to_string()),
    }
}

/// Invalid Generator 4: Fixed-point decimal scale mismatch in direct additive/comparison
/// operation (`10.50d +? 2.125d`), rejected with `E-LIT-DECIMAL-SCALE-MISMATCH`.
fn generate_invalid_decimal_scale_mismatch(
    seed: u64,
    rng: &mut SplitMix64,
) -> DecimalDurationFuzzCase {
    let mut used = BTreeSet::new();
    let fn_name = fresh_lower(rng, &mut used, "bad_scale");
    let (d2_raw, _) = random_decimal_lit(rng, 100, 2);
    let (d3_raw, _) = random_decimal_lit(rng, 100, 3);
    let op = if rng.next_usize(2) == 0 { "+?" } else { "-?" };

    let source = format!(
        "fn {fn_name}() -> Int {{\n\
         \x20   {d2_raw} {op} {d3_raw}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {fn_name}()\n\
         }}\n"
    );

    DecimalDurationFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
        expected_diag_code: Some(ERR_E_LIT_DECIMAL_SCALE_MISMATCH.to_string()),
    }
}

/// Invalid Generator 5: Direct unit dimension mismatch combining a `DecimalLit` with
/// an SI `DurationLit` (`10.50d +? 30s`), rejected with `E-LIT-UNIT-MISMATCH`.
fn generate_invalid_decimal_duration_unit_mismatch(
    seed: u64,
    rng: &mut SplitMix64,
) -> DecimalDurationFuzzCase {
    let mut used = BTreeSet::new();
    let fn_name = fresh_lower(rng, &mut used, "bad_unit");
    let (dec_raw, _) = random_decimal_lit(rng, 100, 2);
    let dur_unit = rng.next_usize(4);
    let (dur_raw, _) = random_duration_lit(rng, dur_unit);
    let op = if rng.next_usize(2) == 0 { "+?" } else { "-?" };

    let source = format!(
        "fn {fn_name}() -> Int {{\n\
         \x20   {dec_raw} {op} {dur_raw}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {fn_name}()\n\
         }}\n"
    );

    DecimalDurationFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
        expected_diag_code: Some(ERR_E_LIT_UNIT_MISMATCH.to_string()),
    }
}

// ============================================================================
// Public Corpus Generator
// ============================================================================

/// Generates `count` deterministic `.gift` test cases seeded from `base_seed`
/// with a ~65% valid / ~35% invalid distribution (13 valid + 7 invalid per 20-case cycle).
pub fn generate_decimal_duration_corpus(
    base_seed: u64,
    count: usize,
) -> Vec<DecimalDurationFuzzCase> {
    let mut master_rng = SplitMix64::new(base_seed);
    let mut cases = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let slot = idx % 20;

        let case = if slot < 13 {
            // 13 / 20 = 65% valid cases across all 5 valid templates.
            match slot % 5 {
                0 => generate_valid_decimal_fee_record_loop(case_seed, &mut case_rng),
                1 => generate_valid_duration_sla_loop(case_seed, &mut case_rng),
                2 => generate_valid_pipe_decimal_duration(case_seed, &mut case_rng),
                3 => generate_valid_escrow_design(case_seed, &mut case_rng),
                _ => {
                    generate_valid_combined_decimal_duration_multifeature(case_seed, &mut case_rng)
                }
            }
        } else {
            // 7 / 20 = 35% invalid cases prioritizing day-duration, float, and Bool-mismatch guards
            // alongside scale and unit dimension mismatches.
            match slot - 13 {
                0 | 3 => generate_invalid_day_duration(case_seed, &mut case_rng),
                1 | 4 => generate_invalid_float_type(case_seed, &mut case_rng),
                2 => generate_invalid_bool_arith_mismatch(case_seed, &mut case_rng),
                5 => generate_invalid_decimal_scale_mismatch(case_seed, &mut case_rng),
                _ => generate_invalid_decimal_duration_unit_mismatch(case_seed, &mut case_rng),
            }
        };

        cases.push(case);
    }

    cases
}

// ============================================================================
// Public 3-Way Single-Spine Oracle Harness
// ============================================================================

enum CaseVerdict {
    ValidPassed,
    InvalidRejected,
    Failed(String),
}

fn diag_code_matches(expected: &str, actual: &str) -> bool {
    if actual == expected {
        return true;
    }
    expected == ERR_E_TYP_NO_FLOAT && actual == ERR_E_TYP_UNKNOWN_TYPE
}

fn evaluate_single_case(case: &DecimalDurationFuzzCase) -> CaseVerdict {
    let file_name = format!("dec_dur_{:016x}.gift", case.seed);
    let crate_name = format!("dec_dur_{:016x}", case.seed);
    let has_design = case.source.contains("design ");

    // Oracle Leg 1: Stages 1-5 (`spine_check_source`).
    match spine_check_source(&file_name, &case.source) {
        Err(diags) => {
            if case.expect_valid {
                let summary: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                return CaseVerdict::Failed(format!(
                    "expected valid case to pass spine_check_source, got: {}",
                    summary.join("; ")
                ));
            }
            if diags.is_empty() {
                return CaseVerdict::Failed(
                    "invalid case rejected with empty diagnostics list".to_string(),
                );
            }
            if let Some(ref expected_code) = case.expected_diag_code
                && !diags
                    .iter()
                    .any(|d| diag_code_matches(expected_code, &d.code))
            {
                let got: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                return CaseVerdict::Failed(format!(
                    "expected diagnostic code `{expected_code}`, got [{}]",
                    got.join(", ")
                ));
            }
            return CaseVerdict::InvalidRejected;
        }
        Ok(check_report) => {
            if !case.expect_valid {
                return CaseVerdict::Failed(format!(
                    "expected invalid case (code {:?}) to be rejected, but spine_check_source passed",
                    case.expected_diag_code
                ));
            }
            if check_report.stages_passed.len() < 4 {
                return CaseVerdict::Failed(format!(
                    "valid case passed fewer than 4 stages: {:?}",
                    check_report.stages_passed
                ));
            }
            if has_design && check_report.wall2_designs_verified == 0 {
                return CaseVerdict::Failed(
                    "valid design case reported wall2_designs_verified == 0".to_string(),
                );
            }
        }
    }

    // Oracle Leg 2: Stage 6A Rust-0 emission (`spine_build_source`).
    let built = match spine_build_source(&crate_name, &file_name, &case.source) {
        Ok(b) => b,
        Err(diags) => {
            let summary: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return CaseVerdict::Failed(format!(
                "valid case failed spine_build_source: {}",
                summary.join("; ")
            ));
        }
    };

    if !built
        .rust_artifact
        .lib_rs
        .contains("#![forbid(unsafe_code)]")
    {
        return CaseVerdict::Failed(
            "Stage 6A Rust-0 output missing `#![forbid(unsafe_code)]`".to_string(),
        );
    }
    if !built
        .rust_artifact
        .cargo_toml
        .contains("edition = \"2024\"")
    {
        return CaseVerdict::Failed("Stage 6A Cargo.toml missing `edition = \"2024\"`".to_string());
    }
    if has_design
        && (!built.rust_artifact.lib_rs.contains("#[repr(C)]")
            || !built.rust_artifact.lib_rs.contains("step_in_place"))
    {
        return CaseVerdict::Failed(
            "Stage 6A Rust-0 design output missing `#[repr(C)]` / `step_in_place`".to_string(),
        );
    }
    if has_design && built.rust_artifact.lib_rs.contains("#[repr(align(64))]") {
        return CaseVerdict::Failed(
            "Stage 6A Rust-0 design output must not emit blind `#[repr(align(64))]`".to_string(),
        );
    }

    // Oracle Leg 3: Stage 6B `gift-vm` execution vs exact analytical `i128` oracle.
    let expected = match case.expected_int_result {
        Some(v) => v,
        None => {
            return CaseVerdict::Failed(
                "valid case missing expected_int_result oracle value".to_string(),
            );
        }
    };

    let vm_run = match spine_run_source(&file_name, &case.source, "main") {
        Ok(run) => run,
        Err(diags) => {
            let summary: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return CaseVerdict::Failed(format!(
                "valid case failed spine_run_source: {}",
                summary.join("; ")
            ));
        }
    };

    if vm_run.fuel_used > vm_run.wcf_upper {
        return CaseVerdict::Failed(format!(
            "VM fuel_used {} exceeded static wcf_upper {}",
            vm_run.fuel_used, vm_run.wcf_upper
        ));
    }

    match vm_run.value {
        VmVal::Int(actual) if actual == expected => CaseVerdict::ValidPassed,
        VmVal::Int(actual) => CaseVerdict::Failed(format!(
            "analytical oracle mismatch: gift-vm produced {actual}, expected {expected}"
        )),
        other => CaseVerdict::Failed(format!("expected VmVal::Int({expected}), got {other:?}")),
    }
}

/// Runs the end-to-end 3-way single-spine oracle over `count` deterministically
/// generated fixed-point `Decimal` and SI `Duration` `.gift` programs.
pub fn run_decimal_duration_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_decimal_duration_corpus(base_seed, count);
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_case(case)));
        match outcome {
            Ok(CaseVerdict::ValidPassed) => report.valid_passed += 1,
            Ok(CaseVerdict::InvalidRejected) => report.invalid_rejected_with_diag += 1,
            Ok(CaseVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

// ============================================================================
// Public Live `rustc --edition 2024 -C opt-level=3 -D warnings` Diff Batch
// ============================================================================

fn strip_crate_header_for_module(lib_rs: &str) -> String {
    let mut body = String::with_capacity(lib_rs.len());
    for line in lib_rs.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("#![") || trimmed.starts_with("//!") {
            continue;
        }
        body.push_str(line);
        body.push('\n');
    }
    body.replace("pub fn main(", "pub fn gift_main(")
}

/// Generates `valid_count` executable fixed-point `Decimal` & SI `Duration` `.gift`
/// programs (covering fee/interest loops, SLA duration schedules, `|>` pipes,
/// records, and exhaustive enum `match`), executes each on `gift-vm`, emits Rust-0,
/// compiles all modules in ONE `rustc --edition 2024 -C opt-level=3 -D warnings`
/// invocation, runs the native binary, and verifies 100% bit-exact 3-way parity
/// (`native rustc -O3 == gift-vm == analytical i128 oracle`).
pub fn run_decimal_duration_live_rustc_batch(
    base_seed: u64,
    valid_count: usize,
) -> LiveRustcDiffReport {
    let mut report = LiveRustcDiffReport {
        cases_compiled: 0,
        bit_exact_matches: 0,
        rustc_warnings_or_errors: Vec::new(),
        parity_mismatches: Vec::new(),
    };

    if valid_count == 0 {
        return report;
    }

    let mut master_rng = SplitMix64::new(base_seed);
    let mut bundled_rs = String::with_capacity(valid_count * BUF_CAP_2K + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    // (case_index, case_seed, vm_value, expected_oracle_value)
    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        // Cycle across the 4 fully-executable templates whose items are all transitively
        // reachable from `main()` (guaranteeing zero `dead_code` warnings under `-D warnings`).
        let case = match idx % 4 {
            0 => generate_valid_decimal_fee_record_loop(case_seed, &mut case_rng),
            1 => generate_valid_duration_sla_loop(case_seed, &mut case_rng),
            2 => generate_valid_pipe_decimal_duration(case_seed, &mut case_rng),
            _ => generate_valid_combined_decimal_duration_multifeature(case_seed, &mut case_rng),
        };

        let file_name = format!("dec_dur_live_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("dec_dur_live_{idx}_{:016x}", case.seed);

        let expected_oracle = match case.expected_int_result {
            Some(v) => v,
            None => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{:016x}): missing expected_int_result",
                    case.seed
                ));
                continue;
            }
        };

        let vm_val = match spine_run_source(&file_name, &case.source, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "case #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "case #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
                            case.seed
                        ));
                        continue;
                    }
                }
            }
            Err(diags) => {
                let summary: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_run_source failed: {}",
                    case.seed,
                    summary.join("; ")
                ));
                continue;
            }
        };

        let built = match spine_build_source(&crate_name, &file_name, &case.source) {
            Ok(b) => b,
            Err(diags) => {
                let summary: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                    case.seed,
                    summary.join("; ")
                ));
                continue;
            }
        };

        if !built
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
        {
            report.rustc_warnings_or_errors.push(format!(
                "case #{idx} (seed=0x{:016x}): generated Rust-0 missing `#![forbid(unsafe_code)]`",
                case.seed
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_module(&built.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "mod case_{idx} {{");
        bundled_rs.push_str(&mod_body);
        let _ = writeln!(bundled_rs, "}}\n");

        expected_cases.push((idx, case.seed, vm_val, expected_oracle));
    }

    if expected_cases.is_empty() {
        return report;
    }

    bundled_rs.push_str("fn main() {\n");
    for &(idx, _, _, _) in &expected_cases {
        let _ = writeln!(
            bundled_rs,
            "    println!(\"CASE:{idx}:{{}}\", case_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = DECIMAL_DURATION_BATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_dec_dur_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        base_seed,
        valid_count,
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        report.rustc_warnings_or_errors.push(format!(
            "failed to create temp dir {}: {err}",
            tmp_dir.display()
        ));
        return report;
    }

    let rs_path = tmp_dir.join("batch_driver.rs");
    let bin_path = tmp_dir.join("batch_driver_bin");
    if let Err(err) = fs::write(&rs_path, &bundled_rs) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to write bundled Rust source: {err}"));
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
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
            report
                .rustc_warnings_or_errors
                .push(format!("failed to invoke rustc: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let stderr_text = String::from_utf8_lossy(&compile_out.stderr)
        .trim()
        .to_string();
    if !compile_out.status.success() {
        report
            .rustc_warnings_or_errors
            .push(if stderr_text.is_empty() {
                format!("rustc exited with status {}", compile_out.status)
            } else {
                stderr_text
            });
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }
    if !stderr_text.is_empty() {
        report.rustc_warnings_or_errors.push(stderr_text);
    }

    report.cases_compiled = expected_cases.len();

    let run_out = match Command::new(&bin_path).output() {
        Ok(out) => out,
        Err(err) => {
            report
                .parity_mismatches
                .push(format!("failed to execute compiled batch binary: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        report.parity_mismatches.push(format!(
            "compiled batch binary exited with {}: {}",
            run_out.status, run_err
        ));
        return report;
    }

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("CASE:") {
            let mut parts = rest.splitn(2, ':');
            if let (Some(idx_str), Some(val_str)) = (parts.next(), parts.next())
                && let (Ok(idx), Ok(val)) = (idx_str.parse::<usize>(), val_str.parse::<i128>())
            {
                native_results.insert(idx, val);
            }
        }
    }

    for &(idx, seed, vm_val, expected_oracle) in &expected_cases {
        match native_results.get(&idx).copied() {
            Some(native_val) if native_val == vm_val && native_val == expected_oracle => {
                report.bit_exact_matches += 1;
            }
            Some(native_val) => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{seed:016x}): missing native output line for CASE:{idx}"
                ));
            }
        }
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
    fn decimal_duration_corpus_is_deterministic_and_balanced() {
        let c1 = generate_decimal_duration_corpus(0xDEC1_D0AA_0001, 100);
        let c2 = generate_decimal_duration_corpus(0xDEC1_D0AA_0001, 100);
        assert_eq!(
            c1, c2,
            "SplitMix64 corpus generation must be strictly deterministic"
        );
        assert_eq!(c1.len(), 100);

        let valid_count = c1.iter().filter(|c| c.expect_valid).count();
        let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
        assert_eq!(
            valid_count, 65,
            "expected exact 65% valid ratio on 100 cases"
        );
        assert_eq!(
            invalid_count, 35,
            "expected exact 35% invalid ratio on 100 cases"
        );

        assert!(c1.iter().any(|c| c.expect_valid && c.source.contains("|>")));
        assert!(
            c1.iter()
                .any(|c| c.expect_valid && c.source.contains("design "))
        );
        assert!(
            c1.iter()
                .any(|c| c.expect_valid && c.source.contains("match "))
        );
        assert!(
            c1.iter()
                .any(|c| c.expect_valid && c.source.contains("for "))
        );

        let codes: BTreeSet<&str> = c1
            .iter()
            .filter_map(|c| c.expected_diag_code.as_deref())
            .collect();
        assert!(codes.contains(ERR_E_LIT_DURATION_NO_DAYS));
        assert!(codes.contains(ERR_E_TYP_NO_FLOAT));
        assert!(codes.contains(ERR_E_TYP_MISMATCH));
        assert!(codes.contains(ERR_E_LIT_DECIMAL_SCALE_MISMATCH));
        assert!(codes.contains(ERR_E_LIT_UNIT_MISMATCH));
    }

    #[test]
    fn decimal_duration_oracle_smoke_8_cases_zero_panics_zero_failures() {
        let report = run_decimal_duration_oracle(0xDEC1_D0AA_2026_0250, 8);
        assert_eq!(report.total_cases, 8);
        assert_eq!(
            report.panics_caught, 0,
            "zero compiler panics allowed across 8 smoke cases; failures: {:?}",
            report.failures
        );
        assert!(
            report.failures.is_empty(),
            "expected zero oracle failures across 8 smoke cases, got: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 8);
        assert_eq!(report.invalid_rejected_with_diag, 0);
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn decimal_duration_oracle_250_cases_zero_panics_zero_failures() {
        let report = run_decimal_duration_oracle(0xDEC1_D0AA_2026_0250, 250);
        assert_eq!(report.total_cases, 250);
        assert_eq!(
            report.panics_caught, 0,
            "zero compiler panics allowed across 250 cases; failures: {:?}",
            report.failures
        );
        assert!(
            report.failures.is_empty(),
            "expected zero oracle failures across 250 cases, got: {:?}",
            report.failures
        );
        assert!(report.valid_passed >= 160);
        assert!(report.invalid_rejected_with_diag >= 75);
    }

    #[test]
    fn decimal_duration_invalid_guards_emit_exact_diagnostic_codes() {
        let day_src = r#"
            fn bad_days() -> Int {
                let x = 7d;
                x
            }
        "#;
        let day_diags = spine_check_source("bad_days.gift", day_src)
            .expect_err("calendar-day duration literal must be rejected");
        assert!(
            day_diags
                .iter()
                .any(|d| d.code == ERR_E_LIT_DURATION_NO_DAYS),
            "expected {}, got: {day_diags:?}",
            ERR_E_LIT_DURATION_NO_DAYS
        );

        let float_src = r#"
            type BadQuote = { amount: f64, qty: Int };
            fn bad_float(x: Float) -> Int {
                let _ = x;
                10.50d
            }
        "#;
        let float_diags = spine_check_source("bad_float.gift", float_src)
            .expect_err("IEEE-754 float types must be rejected");
        assert!(
            float_diags
                .iter()
                .any(|d| d.code == ERR_E_TYP_NO_FLOAT || d.code == ERR_E_TYP_UNKNOWN_TYPE),
            "expected {} / {}, got: {float_diags:?}",
            ERR_E_TYP_NO_FLOAT,
            ERR_E_TYP_UNKNOWN_TYPE
        );

        let bool_src = r#"
            fn bad_bool_arith() -> Int {
                10.50d +? true
            }
        "#;
        let bool_diags = spine_check_source("bad_bool.gift", bool_src)
            .expect_err("Decimal + Bool arithmetic must be rejected");
        assert!(
            bool_diags.iter().any(|d| d.code == ERR_E_TYP_MISMATCH),
            "expected {}, got: {bool_diags:?}",
            ERR_E_TYP_MISMATCH
        );
    }

    #[test]
    fn decimal_duration_escrow_design_verifies_wall2_and_vm_parity() {
        let mut rng = SplitMix64::new(0xE5C0_0001_2026);
        let case = generate_valid_escrow_design(0xE5C0_0001_2026, &mut rng);

        let check = spine_check_source("escrow_dec.gift", &case.source)
            .expect("valid decimal escrow design must pass Stages 1-5");
        assert!(check.wall2_designs_verified >= 1);

        let built = spine_build_source("escrow_dec", "escrow_dec.gift", &case.source)
            .expect("valid decimal escrow design must build to Rust-0");
        assert!(
            built
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
        );
        assert!(built.rust_artifact.lib_rs.contains("#[repr(C)]"));
        assert!(!built.rust_artifact.lib_rs.contains("#[repr(align(64))]"));
        assert!(built.rust_artifact.lib_rs.contains("step_in_place"));

        let vm_run = spine_run_source("escrow_dec.gift", &case.source, "main")
            .expect("escrow main must execute on gift-vm");
        assert_eq!(vm_run.value, VmVal::Int(case.expected_int_result.unwrap()));
        assert!(vm_run.fuel_used <= vm_run.wcf_upper);
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn decimal_duration_live_rustc_25_case_differential_batch() {
        let report = run_decimal_duration_live_rustc_batch(0xDEC1_D0AA_2026_CAFE, 25);
        assert_eq!(
            report.cases_compiled, 25,
            "all 25 Decimal/Duration cases must compile under rustc --edition 2024 -C opt-level=3 -D warnings; errors: {:?}",
            report.rustc_warnings_or_errors
        );
        assert!(
            report.rustc_warnings_or_errors.is_empty(),
            "expected zero rustc warnings or errors, got: {:?}",
            report.rustc_warnings_or_errors
        );
        assert!(
            report.parity_mismatches.is_empty(),
            "expected zero parity mismatches, got: {:?}",
            report.parity_mismatches
        );
        assert_eq!(report.bit_exact_matches, 25);
    }
}
